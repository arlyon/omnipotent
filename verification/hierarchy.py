"""Host-only experiment: fit capacity-constrained spherical IVF trees on real vectors.

Integer exhaustive search is the quality oracle. Routing and passage encoding
are trained without queries. This does not implement a production format.
"""

import argparse
import json
from pathlib import Path

import numpy as np
from centroids import fit, project
from frontier import digest, mixtures, normalized, require, top

FAN = 8
SHORTLISTS = (128, 192, 256)


def unit(x):
    lengths = np.linalg.norm(x, axis=1, keepdims=True)
    require(np.all(lengths > 0), "unexpected zero direction")
    return x / lengths


def assign(scores, capacity):
    """Give the least ambiguous rows first choice, not the first rows on disk."""
    left = capacity.copy()
    require(len(scores) == left.sum() and np.all(left > 0), "invalid capacities")
    best = np.partition(scores, -2, axis=1)[:, -2:]
    priority = np.argsort(best[:, 0] - best[:, 1], kind="stable")
    favorite = scores.argmax(axis=1)
    ids = np.empty(len(scores), dtype=np.int32)
    for row in priority:
        j = favorite[row]
        if not left[j]:
            j = np.argmax(np.where(left, scores[row], -np.inf))
        ids[row] = j
        left[j] -= 1
    require(not left.any(), "unfilled clusters")
    return ids


def means(x, ids, k):
    sizes = np.bincount(ids, minlength=k)
    require(np.all(sizes > 0), "empty cluster")
    order = np.argsort(ids, kind="stable")
    sums = np.add.reduceat(
        x[order], np.r_[0, sizes.cumsum()[:-1]], axis=0, dtype=np.float64
    )
    return (sums / sizes[:, None]).astype(np.float32)


def cluster(x, k, seed, balanced, iterations=10):
    require(2 <= k <= len(x), "invalid fanout")
    capacity = np.full(k, len(x) // k, dtype=int)
    capacity[: len(x) % k] += 1
    rng = np.random.default_rng(seed)
    centers = x[rng.choice(len(x), k, replace=False)]
    require(iterations > 0, "need at least one clustering iteration")
    ids = np.empty(len(x), dtype=np.int64)
    for _ in range(iterations):
        scores = x @ unit(centers).T
        if balanced:
            ids = assign(scores, capacity)
        else:
            ids = scores.argmax(1)
            counts = np.bincount(ids, minlength=k)
            # Repair empty cells by splitting off the worst represented row.
            if not counts.all():
                order = iter(np.argsort(scores.max(1), kind="stable"))
                for j in np.flatnonzero(counts == 0):
                    i = next(r for r in order if counts[ids[r]] > 1)
                    counts[ids[i]] -= 1
                    ids[i] = j
        centers = means(x, ids, k)
    return centers, ids


def angular(x):
    return np.rint(x * (127 / np.max(np.abs(x), axis=1, keepdims=True))).astype(
        np.int32
    )


def hierarchy(x, leaves, seed, balanced):
    """Fit leaves on passages, then group directions in fixed fanout eights."""
    centers, owner = cluster(x, leaves, seed, balanced)
    roots, parent = cluster(unit(centers), leaves // FAN, seed + 1, True)
    supers, grand = cluster(unit(roots), leaves // (FAN**2), seed + 2, True)
    return centers, owner, angular(roots), parent, angular(supers), grand


def exhaustive(q, vec):
    # Products of INT8 inputs and their 256-term sums are exactly representable
    # in binary64. Convert before multiplying by Q30 norms to keep integer ties.
    norms = normalized(vec.astype(np.int32))
    result = []
    data = vec.astype(np.float64)
    for offset in range(0, len(q), 64):
        scores = (q[offset : offset + 64].astype(np.float64) @ data.T).astype(
            np.int64
        ) * norms
        result.append(np.argsort(-scores, axis=1, kind="stable")[:, :10])
    return np.vstack(result)


def encode(x, seed):
    """Train one independent OPQ4 on a fixed residual sample, encode every row."""
    rng = np.random.default_rng(seed)
    sample = x[rng.choice(len(x), min(len(x), 8192), replace=False)]
    model = fit(sample, seed, True)
    words = model["book"].astype(np.float32) * model["scale"]
    rot = model["matrix"].astype(np.float32) * model["factor"]
    codes = np.empty((len(x), 64), np.uint8)
    for i in range(0, len(x), 1024):
        z = (x[i : i + 1024] @ rot).reshape(-1, 64, 4).transpose(1, 0, 2)
        dist = (words**2).sum(2)[:, None, :] - 2 * (z @ words.swapaxes(1, 2))
        codes[i : i + len(dist[0])] = dist.argmin(2).T
    model["codes"] = codes[:, ::2] | (codes[:, 1::2] << 4)
    return model


def passage_table(q, model):
    rotated = np.rint((q @ model["matrix"].astype(np.int32)) * model["factor"]).astype(
        np.int32
    )
    raw = np.einsum(
        "qmd,mkd->qmk", rotated.reshape(-1, 64, 4), model["book"].astype(np.int32)
    )
    step = np.maximum(1, (np.abs(raw).max((1, 2)) + 126) // 127)
    table = ((raw + step[:, None, None] // 2) // step[:, None, None]).astype(np.int8)
    return table, step.astype(float) * model["scale"]


def rank_lists(scores, eligible):
    return top(scores, eligible, len(eligible))


def router_orders(exact, approx, rs, ss, parent, grand, arbitrary):
    """Compare one set of leaves, varying only which centroid dots are needed."""
    all_ids = np.arange(len(parent))
    root_ids = np.arange(len(rs))
    yield "flat", rank_lists(exact, all_ids), len(parent)
    yield "flat-compressed", rank_lists(approx, all_ids), len(parent)
    for name, root_score, child in [
        ("adjacent", arbitrary, all_ids // FAN),
        ("trained", rs, parent),
    ]:
        for denominator in (4, 2):
            keep = top(root_score, root_ids, len(rs) // denominator)
            ids = all_ids[np.isin(child, keep)]
            dots = len(rs) + len(ids)
            yield f"{name}-{len(keep)}", rank_lists(exact, ids), dots
            if name == "trained":
                yield f"{name}-{len(keep)}-compressed", rank_lists(approx, ids), dots
    for width in (len(ss) // 2, 3 * len(ss) // 4):
        first = top(ss, np.arange(len(ss)), width)
        mid = root_ids[np.isin(grand, first)]
        keep = top(rs, mid, len(rs) // 4)
        ids = all_ids[np.isin(parent, keep)]
        dots = len(ss) + len(mid) + len(ids)
        yield f"three-{width}", rank_lists(exact, ids), dots
        yield f"three-{width}-compressed", rank_lists(approx, ids), dots


def scan_prefixes(lists, sizes, order, budgets):
    # The list-count comparison has variable traffic, unlike fixed row caps.
    used = sizes[order].cumsum()
    end = min(len(order), max(48, int(used.searchsorted(max(budgets))) + 1))
    selected = np.concatenate([lists[j] for j in order[:end]])
    if len(order) >= 48:
        yield "lists48", 48, selected[: used[47]]
    for budget in budgets:
        if len(selected) >= budget:
            yield str(budget), int(used.searchsorted(budget)) + 1, selected[:budget]


def evaluate(q, truth, tree, model, compressed, output):
    integer, owner, roots, parent, supers, grand = tree
    sizes = np.bincount(owner)
    rows = np.argsort(owner, kind="stable")
    bounds = np.r_[0, sizes.cumsum()]
    lists = [rows[a:b] for a, b in zip(bounds[:-1], bounds[1:], strict=True)]
    proj = q @ integer.T
    exact = proj * normalized(integer)
    reduced, norms = project(q, **compressed)
    approx = reduced * norms

    def score(v):
        return (q @ v.T) * normalized(v)

    rs = score(roots)
    ss = score(supers)
    adjacent = score(angular(unit(integer).reshape(-1, FAN, 256).mean(1)))
    table, scale = passage_table(q, model)
    packed = model["codes"]
    codes = np.stack([packed & 15, packed >> 4], axis=-1).reshape(-1, 64)
    results = {}
    budgets = (2048, 4096, 8192, 16384)
    for i in range(len(q)):
        # Precompute one score per row, not one per router. Only the prefix
        # requested by a given policy may enter its shortlist. The exact
        # projection is available from the 256-byte header of each read list.
        sums = np.zeros(len(owner), np.int32)
        for j in range(64):
            sums += table[i, j, codes[:, j]]
        scores = proj[i, owner] + sums * scale[i]
        for router, order, dots in router_orders(
            exact[i], approx[i], rs[i], ss[i], parent, grand, adjacent[i]
        ):
            if i == 0:
                for label in ("lists48", *budgets):
                    results[f"{router}/{label}"] = []
            for label, count, candidates in scan_prefixes(lists, sizes, order, budgets):
                key = f"{router}/{label}"
                # Partial final lists are allowed. Compare the actual IDs,
                # not just their parent leaves, when computing the ceiling.
                hits = np.isin(candidates, truth[i])
                # Stable tie order is corpus row ID, independent of tree layout.
                idx = np.lexsort((candidates, -scores[candidates]))[: max(SHORTLISTS)]
                got = hits[idx].cumsum()
                results[key].append(
                    [
                        dots,
                        count,
                        hits.sum(),
                        *[got[min(len(got), k) - 1] for k in SHORTLISTS],
                        len(candidates),
                    ]
                )
    # Only compare complete workloads. Never average a router over the subset
    # of queries for which it managed to supply the requested number of rows.
    missing = {k: len(q) - len(v) for k, v in results.items() if len(v) < len(q)}
    (output / "incomplete.json").write_text(json.dumps(missing, indent=2))
    return {k: np.asarray(v) for k, v in results.items() if len(v) == len(q)}


def report(results, output, nmix):
    summary = {}
    for label, rows in results.items():
        path = output / label
        path.parent.mkdir(exist_ok=True)
        np.save(path.with_suffix(".npy"), rows)
        for kind, sample in [("mixtures", rows[:nmix]), ("titles", rows[nmix:])]:
            if not len(sample):
                continue
            summary.setdefault(kind, {})[label] = {
                "queries": len(sample),
                "centroids": int(sample[0, 0]),
                "lists": np.percentile(
                    sample[:, 1], [50, 95, 99], method="inverted_cdf"
                ).tolist(),
                "coverage": float(sample[:, 2].mean() / 10),
                "recall": (sample[:, 3:-1].mean(axis=0) / 10).tolist(),
                "rows": np.percentile(
                    sample[:, -1], [50, 95, 99], method="inverted_cdf"
                ).tolist(),
                "list_payload_bytes": np.percentile(
                    32 * sample[:, -1] + 256 * sample[:, 1],
                    [50, 95, 99],
                    method="inverted_cdf",
                ).tolist(),
            }
    (output / "summary.json").write_text(json.dumps(summary, indent=2, allow_nan=False))
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "data", type=Path, help="NPZ with int8 vectors and optional title queries"
    )
    parser.add_argument("output", type=Path)
    parser.add_argument("--leaves", type=int, default=1024)
    parser.add_argument("--seed", type=int, default=121)
    parser.add_argument("--queries", type=int, default=1024, help="per query family")
    args = parser.parse_args()
    with np.load(args.data, allow_pickle=False) as data:
        vectors = data["vectors"]
        titles = data["titles"] if "titles" in data else np.empty((0, 256), np.int8)
    for rows in [vectors, titles]:
        require(
            rows.dtype == np.int8
            and rows.ndim == 2
            and rows.shape[1] == 256
            and rows.any(axis=1).all(),
            "expected nonzero int8 rows of width 256",
        )
    require(
        256 <= args.leaves <= len(vectors) and args.leaves % 64 == 0,
        "expected at least 256 leaves in complete groups of 64",
    )
    require(args.queries > 0 and len(vectors) >= 2048, "not enough rows or queries")
    out = args.output
    out.mkdir(parents=True, exist_ok=False)
    meta = {
        "input": digest(args.data),
        "numpy": np.__version__,
        "seed": args.seed,
        "leaves": args.leaves,
        "rows": len(vectors),
        "scripts": {
            p: digest(Path(__file__).with_name(p))
            for p in ["hierarchy.py", "centroids.py", "frontier.py"]
        },
    }
    (out / "inputs.json").write_text(json.dumps(meta, indent=2))
    mix = mixtures(vectors, args.queries, 39011)
    title_ids = np.random.default_rng(191).permutation(len(titles))[: args.queries]
    q = np.vstack((mix, titles[title_ids])).astype(np.int32)
    truth = exhaustive(q, vectors)
    np.savez(out / "truth.npz", queries=q, truth=truth, title_indices=title_ids)
    x = unit(vectors.astype(np.float32))
    print("exhaustive truth", truth.shape, flush=True)
    for balanced in [False, True]:
        name = "balanced" if balanced else "free"
        folder = out / name
        folder.mkdir()
        centers, owner, roots, parent, supers, grand = hierarchy(
            x, args.leaves, args.seed, balanced
        )
        scale = 2 ** min(14, int(np.floor(np.log2(127 / abs(centers).max()))))
        integer = np.rint(centers * scale).astype(np.int32)
        require(
            np.all(integer.any(axis=1)) and abs(integer).max() <= 127,
            "invalid centroid encoding",
        )
        tree = integer, owner, roots, parent, supers, grand
        np.savez(
            folder / "tree.npz",
            scale=scale,
            centers=integer,
            owner=owner,
            roots=roots,
            parent=parent,
            supers=supers,
            grand=grand,
        )
        print(
            name,
            "leaf sizes min/median/p95/max",
            np.percentile(np.bincount(owner), [0, 50, 95, 100]),
            flush=True,
        )
        compressed = fit(integer, args.seed + 3, True)
        passage = encode(x * scale - integer[owner], args.seed + 4)
        for label, model in [("routing", compressed), ("passages", passage)]:
            np.savez(folder / (label + ".npz"), **model)
        results = evaluate(q, truth, tree, passage, compressed, folder)
        summary = report(results, folder, len(mix))
        for family, points in summary.items():
            print(name, family, len(points), "complete cases", flush=True)
            for label, s in points.items():
                if label.endswith(("/8192", "/lists48")):
                    print(
                        label,
                        s["centroids"],
                        s["lists"][0],
                        round(s["coverage"] * 100, 2),
                        np.round(np.array(s["recall"]) * 100, 2),
                        flush=True,
                    )


if __name__ == "__main__":
    main()
