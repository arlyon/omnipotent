"""Compare resident centroid codecs and explicit INT8 refinement against a frontier run.

This is a host-only model, not a wire format. Keep the passage index, row IDs,
queries, truth, scan cap and shortlist fixed. Never silently use an original
centroid for a compressed leaf's passage bias.
"""

import argparse
import json
from pathlib import Path

import numpy as np
from frontier import (
    PAGE,
    PROFILES,
    Corpus,
    coalesce,
    digest,
    normalized,
    parents,
    pq_scores,
    replay,
    requests,
    require,
    select,
    top,
)

LEAVES = 48
SHORTLIST = 192


def lloyd(x, words, rounds):
    """Batched independent K-means. Empty cells retain their previous word."""
    groups, k, width = words.shape
    for i in range(rounds + 1):
        dist = (words**2).sum(2)[:, None, :] - 2 * (x @ words.swapaxes(1, 2))
        ids = dist.argmin(2)
        if i == rounds:
            return words, ids
        cell = (ids + np.arange(groups)[:, None] * k).ravel()
        count = np.bincount(cell, minlength=groups * k)
        for d in range(width):
            sums = np.bincount(cell, weights=x[:, :, d].ravel(), minlength=groups * k)
            words[:, :, d] = np.where(
                count > 0, sums / count.clip(min=1), words[:, :, d].ravel()
            ).reshape(groups, k)
    raise ValueError("negative iteration count")


def fit(centers, seed, rotate):
    # 64 four-dimensional subspaces, 256 or 16 words each. No queries used.
    x = centers.astype(np.float64)
    rng = np.random.default_rng(seed)
    k = 16 if rotate else 256
    rot = np.eye(256)
    indices = np.stack([rng.choice(len(x), k, replace=False) for _ in range(64)])
    groups = np.arange(64)[:, None]
    words = x.reshape(-1, 64, 4).transpose(1, 0, 2)[groups, indices]
    updates = 12 if rotate else 0
    for i in range(updates):
        z = (x @ rot).reshape(-1, 64, 4).transpose(1, 0, 2)
        words, ids = lloyd(z, words, 10 if i == 0 else 3)
        recon = words[groups, ids].transpose(1, 0, 2).reshape(x.shape)
        u, _, vt = np.linalg.svd(x.T @ recon)
        rot = u @ vt
    words, ids = lloyd((x @ rot).reshape(-1, 64, 4).transpose(1, 0, 2), words, 10)
    require(np.max(abs(rot.T @ rot - np.eye(256))) < 1e-8, "nonorthogonal transform")
    book, scale = quantize(words)
    if rotate:
        matrix, factor = quantize(rot)
        codes = (ids[::2] | (ids[1::2] << 4)).T.astype(np.uint8)
    else:
        matrix, factor = np.empty((0, 0), dtype=np.int8), 1.0
        codes = ids.T.astype(np.uint8)
    return {
        "book": book,
        "scale": scale,
        "matrix": matrix,
        "factor": factor,
        "codes": codes,
    }


def quantize(values):
    scale = float(abs(values).max()) / 127
    require(scale > 0, "zero model")
    return np.rint(values / scale).astype(np.int8), scale


def int4(centers):
    peak = abs(centers).max(1).clip(min=1)
    values = np.rint(centers * 7 / peak[:, None]).astype(np.int8)
    packed = ((values[:, ::2] & 15) | ((values[:, 1::2] & 15) << 4)).astype(np.uint8)
    return {"peak": peak.astype(np.uint8), "codes": packed}


def project(q, codes, **model):
    """Return unnormalized projections in original units, and inverse lengths.

    Use the decoded vector only for modeling precomputed norms and checking
    the table lookup identity, never to substitute the original center.
    """
    if "peak" in model:
        terms = (
            np.stack((codes & 15, codes >> 4), axis=-1)
            .reshape(len(codes), 256)
            .astype(np.int32)
        )
        terms[terms >= 8] -= 16
        decoded = terms * (model["peak"].astype(float) / 7)[:, None]
        proj = (q @ terms.T) * (model["peak"].astype(float) / 7)
    else:
        book = model["book"].astype(np.int32)
        scale = model["scale"]
        ids = codes
        rotated = q
        if codes.shape[1] == 32:
            ids = np.stack((codes & 15, codes >> 4), axis=-1).reshape(len(codes), 64)
            rotated = q @ model["matrix"].astype(np.int32)
            scale *= model["factor"]
        decoded = book[np.arange(64), ids].reshape(len(ids), 256) * model["scale"]
        if codes.shape[1] == 32:
            decoded = decoded @ (model["matrix"].T * model["factor"])
        table = np.einsum(
            "qmd,mkd->qmk", rotated.reshape(len(q), 64, 4).astype(np.int64), book
        )
        sums = np.zeros((len(q), len(codes)), dtype=np.int64)
        for m in range(64):
            sums += table[:, m, ids[:, m]]
        proj = sums * scale
    require(
        np.allclose(proj, q @ decoded.T, atol=1e-6, rtol=0),
        "lookup and reconstruction disagree",
    )
    length = np.linalg.norm(decoded, axis=1)
    require(np.all(length > 0), "zero reconstruction")
    return np.rint(proj).astype(np.int64), np.floor((1 << 30) / length).astype(np.int64)


def centroid_reads(c, ids):
    # Exact vectors reside immediately before the 64 KiB passage book in v2.
    for j in np.sort(ids):
        slot = int(c.slots[j])
        local = int(j) - slot * 64
        yield 0, slot, int(c.bases[slot]) - 65536 - 256 * (64 - local), 256


def inline_reads(c, spans, trace):
    # Hypothetical layout: move the entire contiguous centroid array into
    # the lists, one INT8 vector just before each list. No duplicate centers.
    # The end of the code arena and all reranking offsets remain unchanged.
    for j, count in sorted(spans):
        slot = int(c.slots[j])
        local = j - slot * 64
        first = int(c.bounds[j] - c.starts[slot])
        start = int(c.bases[slot]) - 256 * (64 - local) + 32 * first
        length = 256 + 32 * count
        for offset in range(0, length, PAGE):
            yield 0, slot, start + offset, min(PAGE, length - offset)
    yield from (r for r in trace if r[0] != 0)


def metric(c, leaf_ids, spans, rows, short, truth, reference, fetch, inline=False):
    recall = np.isin(truth, short).sum()
    overlap = np.isin(leaf_ids, reference).sum()
    ceiling = np.isin(c.owner[truth], leaf_ids).sum()
    trace = list(requests(c, spans, np.sort(short)))
    if inline:
        require(
            np.array_equal(np.sort(fetch), np.sort(leaf_ids)),
            "inline reads require exactly the selected leaves",
        )
        trace = list(inline_reads(c, spans, trace))
        fetch = []
    extra = replay(centroid_reads(c, fetch))
    physical = replay(trace)
    ahead = replay(coalesce(trace, 4096))
    prefetch = replay(coalesce(centroid_reads(c, fetch), 4096))
    return [
        overlap,
        ceiling,
        recall,
        len(rows),
        extra[0],
        extra[3],
        sum(physical[:3]) + extra[0],
        sum(physical[3:]) + extra[3],
        sum(ahead[:3]) + prefetch[0],
        sum(ahead[3:]) + prefetch[3],
    ]


def run(c, queries, truth, model, seed, output, reference):
    q = queries.astype(np.int32)
    original = q @ c.centers.T
    exact_scores = original * normalized(c.centers)
    root = parents(c.centers, c.groups)
    rs = (q @ root.T) * normalized(root)
    valid = np.flatnonzero(c.sizes)
    all_groups = np.arange(len(root))
    codecs = {
        "int4": int4(c.centers),
        "pq64": fit(c.centers, seed, False),
        "opq32": fit(c.centers, seed, True),
    }
    projections = {"int8": (original, exact_scores)}
    for name, codec in codecs.items():
        np.savez(output / f"{name}-{seed}.npz", **codec)
        proj, norms = project(q, **codec)
        projections[name] = (proj, proj * norms)
    results = {}
    # Compute passage residuals once with zero bias. Only refined candidates
    # and the resident INT8 control may add back the original projection.
    for i, residual in enumerate(pq_scores(c, q, np.zeros_like(original), model)):
        group_ids = top(rs[i], all_groups, c.roots)
        pool = np.concatenate([c.groups[g] for g in group_ids])
        for layout, ids in [("flat", valid), ("grouped", pool[c.sizes[pool] > 0])]:
            ref = top(exact_scores[i], ids, LEAVES)
            for name, (proj, rank) in projections.items():
                initial = top(rank[i], ids, 144)
                for depth in [0] if name == "int8" else [0, 48, 96, 144]:
                    fetch = initial[:depth]
                    leaves = (
                        top(exact_scores[i], fetch, LEAVES)
                        if depth
                        else initial[:LEAVES]
                    )
                    bias = original[i] if depth else proj[i]
                    spans, rows = select(c, leaves, LEAVES, c.cap)
                    approx = residual[rows] + bias[c.owner[rows]].astype(np.int64) * 64
                    short = rows[np.lexsort((rows, -approx))[:SHORTLIST]]
                    args = (c, leaves, spans, rows, short, truth[i], ref, fetch)
                    row = metric(*args)
                    if depth == LEAVES:
                        results.setdefault(f"{layout}/{name}/inline", []).append(
                            metric(*args, inline=True)
                        )
                    if layout == "flat" and name == "int8":
                        require(
                            row[2] == reference[i, 0]
                            and row[3] == reference[i, 2]
                            and row[6] == sum(reference[i, 3:6])
                            and row[7] == sum(reference[i, 6:]),
                            "frontier replay mismatch",
                        )
                    results.setdefault(f"{layout}/{name}/{depth}", []).append(row)
    for label, rows in results.items():
        path = output / label
        path.mkdir(exist_ok=True, parents=True)
        np.save(path / f"{seed}.npy", np.array(rows))
    return results


def summarize(runs):
    result = {}
    base = np.array(runs[0]["flat/int8/0"])[:, 2]
    sample = np.random.default_rng(351).integers(len(base), size=(3000, len(base)))
    for label in sorted(runs[0]):
        x = np.array([r[label] for r in runs])
        avg = x.mean(axis=0)
        delta = (avg[:, 2] - base) * 10
        recall = avg[:, 2] * 10

        def latency(col, data=x):
            mbps, seek = PROFILES["moderate"]
            us = (data[:, :, col] + mbps - 1) // mbps + data[:, :, col + 1] * seek
            return (np.percentile(us, [50, 95], method="inverted_cdf") / 1000).tolist()

        result[label] = {
            "leaf_overlap": float(avg[:, 0].mean() / LEAVES),
            "ceiling": float(avg[:, 1].mean() / 10),
            "recall": float(recall.mean() / 100),
            "recall_by_seed": (x[:, :, 2].mean(1) / 10).tolist(),
            "delta_pp": float(delta.mean()),
            "delta_ci95_pp": np.percentile(delta[sample].mean(1), [2.5, 97.5]).tolist(),
            "recall_ci95": (
                np.percentile(recall[sample].mean(1), [2.5, 97.5]) / 100
            ).tolist(),
            "mean_refine_bytes": float(avg[:, 4].mean()),
            "mean_refine_seeks": float(avg[:, 5].mean()),
            "mean_bytes": float(avg[:, 6].mean()),
            "moderate_ms": latency(6),
            "read_ahead_ms": latency(8),
        }
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("fixture", "model", "frontier", "output"):
        parser.add_argument(arg, type=Path)
    a = parser.parse_args()
    source = json.loads((a.frontier / "inputs.json").read_text())
    require(
        source["fixture"] == digest(a.fixture)
        and source["opq"]
        and source["opq"][0] == digest(a.model),
        "different fixture or passage model",
    )
    c = Corpus(a.fixture)
    require(
        np.all(np.bincount(c.slots) == 64)
        and c.roots == 32
        and c.cap >= len(c.rows) * 32,
        "expected untrimmed ten-by-64 control",
    )
    val = a.frontier / "validation"
    baseline = val / "opq4/flat/48/192/metrics.npy"
    reference = np.load(baseline, allow_pickle=False)
    with np.load(val / "truth.npz", allow_pickle=False) as data:
        queries = data["queries"]
        truth = data["ids"]
        require(
            len(queries) == len(reference) == source["validate"], "incomplete reference"
        )
        full = (queries.astype(np.int32) @ c.vectors.astype(np.int32).T) * c.norms
        require(
            np.array_equal(np.argsort(-full, axis=1, kind="stable")[:, :10], truth),
            "truth mismatch",
        )
    a.output.mkdir(parents=True, exist_ok=False)
    seeds = [1, 2, 3]
    (a.output / "inputs.json").write_text(
        json.dumps(
            {
                "source": source,
                "seeds": seeds,
                "script": digest(Path(__file__)),
                "frontier": digest(Path(__file__).with_name("frontier.py")),
                "truth": digest(val / "truth.npz"),
                "control": digest(baseline),
            },
            indent=2,
        )
    )
    runs = [run(c, queries, truth, a.model, s, a.output, reference) for s in seeds]
    result = summarize(runs)
    (a.output / "summary.json").write_text(
        json.dumps(result, indent=2, allow_nan=False)
    )
    print(
        "router/codec/refine  overlap ceiling recall delta_pp mean_KiB refine_seeks moderate_ms read_ahead_ms"
    )
    for name, r in result.items():
        print(
            f"{name:20} {r['leaf_overlap']:.2%} {r['ceiling']:.2%} {r['recall']:.2%} {r['delta_pp']:+.2f} {r['mean_bytes'] / 1024:.1f} {r['mean_refine_seeks']:.1f} {r['moderate_ms'][0]:.2f} {r['read_ahead_ms'][0]:.2f}"
        )


if __name__ == "__main__":
    main()
