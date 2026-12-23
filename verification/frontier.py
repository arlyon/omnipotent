"""Offline routing/traffic experiment for trusted, shared-book OMNITEN v2 fixtures.

The original layout is read only. Alternative routers and codes are simulations,
not additional production formats. Requires NumPy; no network or board access.
"""

import argparse
import heapq
import json
import math
import struct
from pathlib import Path

import numpy as np
from lab import digest, host, require

SECTOR = 512
PAGE = 8192
WORK = 224 * 1024
PROFILES = {
    "conservative": (10, 2000),
    "moderate": (20, 500),
    "fast": (40, 200),
    "ideal": (80, 50),
}


def words(raw, offset, count):
    return np.frombuffer(raw, "<u4", count, offset).astype(np.int64)


class Corpus:
    def __init__(self, path):
        raw = path.read_bytes()
        require(raw[:8] == b"OMNITEN\x02", "expected an OMNITEN v2 workload")
        self.ram, self.roots, self.lists, block, self.cap = struct.unpack_from(
            "<IIIIQ", raw, 8
        )
        self.k = int(words(raw, 80, 1)[0])
        require(
            block == SECTOR and self.k == 128, "expected 512-byte sectors and K=128"
        )
        cases = np.frombuffer(raw, np.int8, 32 * 416, 84).reshape(32, 416)
        self.queries = cases[:, :256].copy()
        self.expected = [
            [struct.unpack_from("<IIq", case, 256 + 16 * j) for j in range(10)]
            for case in cases
        ]
        p = 84 + 32 * 416
        centers, norms, sizes, codes = [], [], [], []
        vectors, lengths, offsets = [], [], []
        books, tags, leaf_slots = [], [], []
        for slot, length in enumerate(words(raw, 40, 10)):
            b = memoryview(raw)[p : p + length]
            p += length
            require(
                b[:8] == b"OMNIBIN\x02"
                and b[24:28] == b"PQ8I"
                and b[28:32] == bytes([8, 9, 8, 0]),
                "unsupported model or scale",
            )
            tags.append(bytes(b[16:24]))
            m = int(words(b, 8, 1)[0])
            ends = words(b, 32, m + 1)
            n = int(ends[-1])
            require(
                0 < m <= 256 and ends[0] == 0 and np.all(np.diff(ends) >= 0),
                "invalid directory",
            )
            at = ((36 + 8 * m + 15) // 16) * 16
            centers.append(np.frombuffer(b, np.int8, 256 * m, at).reshape(m, 256))
            at += 256 * m
            books.append(np.frombuffer(b, np.int8, 65536, at).reshape(32, 256, 8))
            at += 65536
            offsets.append(at)
            lengths.append(n)
            leaf_slots.extend([slot] * m)
            sizes.extend(np.diff(ends))
            require(at + 292 * n == len(b), "invalid search extent")
            codes.append(np.frombuffer(b, np.uint8, n * 32, at).reshape(n, 32))
            at += 32 * n
            vectors.append(np.frombuffer(b, np.int8, n * 256, at).reshape(n, 256))
            at += 256 * n
            norms.append(words(b, at, n))
        require(
            p == len(raw)
            and len(set(tags)) == 1
            and all(np.array_equal(b, books[0]) for b in books),
            "expected one shared book and model",
        )
        self.centers = np.vstack(centers).astype(np.int32)
        self.book = books[0]
        self.codes = np.vstack(codes)
        self.vectors = np.vstack(vectors)
        self.norms = np.concatenate(norms)
        self.sizes = np.array(sizes)
        self.bases = np.array(offsets)
        self.lengths = np.array(lengths)
        self.slots = np.array(leaf_slots)
        self.starts = np.r_[0, np.cumsum(self.lengths)]
        self.bounds = np.r_[0, np.cumsum(self.sizes)]
        self.owner = np.repeat(np.arange(len(sizes)), self.sizes)
        self.rows = np.arange(len(self.vectors))
        self.slot = self.slots[self.owner]
        self.row = self.rows - self.starts[self.slot]
        self.groups = [
            g[i : i + 8]
            for s in range(10)
            for g in [np.flatnonzero(self.slots == s)]
            for i in range(0, len(g), 8)
        ]


def mixtures(vectors, count, seed):
    rng = np.random.default_rng(seed)
    pairs = rng.integers(len(vectors), size=(count, 2))
    pairs[:, 1] = (pairs[:, 0] + 1 + rng.integers(len(vectors) - 1, size=count)) % len(
        vectors
    )
    v = vectors[pairs].sum(axis=1).astype(np.float32)
    peak = np.abs(v).max(axis=1, keepdims=True)
    require(np.all(peak > 0), "zero query")
    return np.trunc(v / peak * 127 + np.copysign(0.5, v)).astype(np.int8)


def normalized(centers):
    return np.array(
        [math.isqrt((1 << 60) // int(v @ v)) if v.any() else 0 for v in centers],
        dtype=np.int64,
    )


def parents(centers, groups):
    total = np.array([centers[g].sum(0) for g in groups])
    peak = np.maximum(1, abs(total).max(1, keepdims=True))
    return (np.sign(total) * ((abs(total) * 127) // peak)).astype(np.int32)


def top(scores, ids, n):
    # Stable global row IDs are slot-major, then local row-major.
    return ids[np.lexsort((ids, -scores[ids]))[:n]]


def balanced_groups(centers, sizes):
    # New parents, not new leaves: keep each code and its centroid together.
    # Seed each parent with a large leaf, then fill with similar leaves subject
    # to a target row mass. Keep eight children per parent for equal fanout.
    remaining = set(np.flatnonzero(sizes))
    groups = []
    sim = centers @ centers.T
    norms = np.linalg.norm(centers, axis=1).clip(min=1)
    while remaining:
        target = sum(int(sizes[j]) for j in remaining) / math.ceil(len(remaining) / 8)
        seed = min(remaining, key=lambda i: (-sizes[i], i))
        group = [seed]
        remaining.remove(seed)
        load = int(sizes[seed])
        order = sorted(remaining, key=lambda i: (-sim[seed, i] / norms[i], i))
        while len(group) < 8 and order:
            budget = (target - load) / (8 - len(group))
            j = next((x for x in order if sizes[x] <= 1.5 * budget), None)
            if j is None:
                j = min(order, key=lambda i: sizes[i])
            load += int(sizes[j])
            group.append(j)
            remaining.remove(j)
            order.remove(j)
        groups.append(np.array(group))
    return groups


def graph_order(scores, edges, seeds, expansions):
    seen = set()
    queue = []

    def visit(ids):
        for j in ids:
            if j not in seen:
                seen.add(j)
                heapq.heappush(queue, (-int(scores[j]), j))

    visit(seeds)
    for _ in range(expansions):
        if not queue:
            break
        visit(edges[heapq.heappop(queue)[1]])
    return np.array(sorted(seen))


def routes(c, q, proj):
    norms = normalized(c.centers)
    scores = proj * norms
    valid = np.flatnonzero(c.sizes)
    groups = c.groups
    roots = parents(c.centers, groups)
    root_scores = (q @ roots.T) * normalized(roots)
    balanced = balanced_groups(c.centers, c.sizes)
    br = parents(c.centers, balanced)
    bs = (q @ br.T) * normalized(br)
    upper = [np.arange(i, min(i + 8, len(groups))) for i in range(0, len(groups), 8)]
    high = parents(roots, upper)
    hs = (q @ high.T) * normalized(high)
    edges = np.full((len(c.sizes), min(12, len(valid) - 1)), 0, dtype=int)
    for j in valid:
        edges[j] = top(
            (c.centers @ c.centers[j]) * norms,
            valid[valid != j],
            edges.shape[1],
        )
    for i, s in enumerate(scores):

        def select(groups, rs, budget, allowed=None):
            pool = np.arange(len(groups)) if allowed is None else allowed
            ids = top(rs, pool, budget)
            return np.concatenate([groups[g] for g in ids])

        def ranked(ids, s=s):
            return top(s, ids[c.sizes[ids] > 0], len(ids))

        flat = ranked(valid)
        normal = select(groups, root_scores[i], c.roots)
        mid = select(upper, hs[i], max(1, len(upper) // 2))
        third = select(groups, root_scores[i], c.roots, mid)
        bal = select(balanced, bs[i], c.roots)
        graph = graph_order(s, edges, select(groups, root_scores[i], 1), 48)
        # Confidence heuristic: widen when the fourth root is close to the first.
        best = top(root_scores[i], np.arange(len(groups)), 4)
        wide = int(root_scores[i, best[-1]]) * 10 >= int(root_scores[i, best[0]]) * 9
        adaptive = select(
            groups, root_scores[i], min(len(groups), c.roots * 2) if wide else c.roots
        )
        yield {
            "flat": (flat, len(valid)),
            "grouped": (ranked(normal), len(roots) + len(normal)),
            "balanced": (ranked(bal), len(br) + len(bal)),
            "three": (ranked(third), len(high) + len(mid) + len(third)),
            "graph": (ranked(graph), len(roots) + len(graph)),
            "adaptive": (ranked(adaptive), len(roots) + len(adaptive)),
        }


def pq_scores(c, q, proj, model=None):
    book, codes, shift = c.book, c.codes, 9
    if model is not None:
        with np.load(model, allow_pickle=False) as z:
            book, codes, shift = z["book"], z["codes"], int(z["shift"])
            mat, frac = z["mat"], int(z["frac"])
        require(
            book.shape == (64, 16, 4)
            and book.dtype == np.int8
            and codes.shape == (len(c.rows), 64)
            and codes.dtype == np.uint8
            and codes.max() < 16
            and mat.shape == (256, 256)
            and mat.dtype == np.int8
            and 1 <= frac <= 14
            and 0 <= shift <= 14,
            "bad OPQ model",
        )
        q = (q @ mat.astype(np.int32) + (1 << (frac - 1))) >> frac
    m, k, w = book.shape
    raw = np.einsum("qmd,mkd->qmk", q.reshape(len(q), m, w).astype(np.int64), book)
    step = np.maximum(1, (abs(raw).max(axis=(1, 2)) + 126) // 127)
    table = ((raw + step[:, None, None] // 2) // step[:, None, None]).astype(np.int8)
    for i, t in enumerate(table):
        sums = t[np.arange(m), codes].sum(axis=1, dtype=np.int64)
        yield proj[i, c.owner].astype(np.int64) * 64 + sums * step[i] * (
            1 << (14 - shift)
        )


def requests(c, spans, shortlist, prefix=None):
    # Same direct, non-coalescing reads as Cursor with no ReadCost. Centers,
    # directories and shared book are resident. A page may split one span.
    for leaf, n in sorted(spans):
        s = int(c.slots[leaf])
        start = int(c.bases[s] + 32 * (c.bounds[leaf] - c.starts[s]))
        for off in range(0, n * 32, PAGE):
            size = min(PAGE, n * 32 - off)
            if prefix is None or start + off + size > prefix[s]:
                yield (0, s, start + off, size)
    for phase, width in [(1, 256), (2, 4)]:
        addresses = (
            c.bases[c.slot[shortlist]]
            + (32 if phase == 1 else 288) * c.lengths[c.slot[shortlist]]
            + width * c.row[shortlist]
        )
        for s, addr in zip(c.slot[shortlist].tolist(), addresses.tolist(), strict=True):
            if prefix is None or addr + width > prefix[s]:
                yield (phase, s, addr, width)


def coalesce(trace, gap):
    """Stream through cheap gaps, never across a phase or slot boundary.

    Keep requests page-sized or smaller. This is a modeled read-ahead policy,
    not a change to what gets scored or to the firmware's page planner.
    """
    previous = None
    end = 0
    for phase, slot, offset, size in trace:
        start = offset // SECTOR * SECTOR
        if previous == (phase, slot) and 0 < start - end <= gap:
            while end < start:
                take = min(PAGE, start - end)
                yield phase, slot, end, take
                end += take
        yield phase, slot, offset, size
        previous = phase, slot
        end = (offset + size + SECTOR - 1) // SECTOR * SECTOR


def replay(trace):
    # Retain one previous sector, just like Mounted::account. Adjacent reads
    # extend the prior transfer, even when they cross a phase boundary.
    traffic = [0, 0, 0]
    seeks = [0, 0, 0]
    last = -1
    end = 0
    for phase, slot, offset, size in trace:
        start = offset // SECTOR
        stop = (offset + size + SECTOR - 1) // SECTOR
        if slot == last and start <= end <= min(start + 1, stop):
            start = end
        else:
            seeks[phase] += 1
        traffic[phase] += (stop - start) * SECTOR
        last = slot
        end = stop
    return traffic + seeks


def select(c, order, limit, cap):
    spans = []
    ids = []
    remaining = cap // 32
    for j in order[:limit]:
        if remaining <= 0:
            break
        n = min(remaining, int(c.sizes[j]))
        remaining -= n
        spans.append((int(j), n))
        ids.append(c.rows[c.bounds[j] : c.bounds[j] + n])
    return spans, np.concatenate(ids) if ids else c.rows[:0]


def check_control(c, i, order, score, full, rust):
    spans, ids = select(c, order, c.lists, c.cap)
    short = top(score, ids, c.k)
    hits = top(full, short, 10)
    require(
        [(int(c.slot[r]), int(c.row[r]), int(full[r])) for r in hits] == c.expected[i],
        "control hit mismatch",
    )
    stride = ((c.ram - WORK) // len(c.bases)) & ~15
    prefix = stride - 8 - 260 * ((np.bincount(c.slots) + 7) // 8)
    require(np.all(prefix >= c.bases), "control must cache books and routing")
    cost = replay(requests(c, spans, np.sort(short), prefix))
    require(
        (len(ids) * 32, sum(cost[:3]), sum(cost[3:]))
        == (rust["pq_bytes"], rust["backing_bytes"], rust["seeks"]),
        "Rust control traffic mismatch",
    )


def summarize(rows):
    x = np.asarray(rows)
    traffic = x[:, 3:6].sum(1)
    seeks = x[:, 6:].sum(1)

    def stats(a):
        return [int(v) for v in np.percentile(a, [50, 95, 99], method="inverted_cdf")]

    return {
        "recall": float(x[:, 0].mean() / 10),
        "mean_bytes": float(traffic.mean()),
        "bytes": stats(traffic),
        "seeks": stats(seeks),
        "centroids": stats(x[:, 1]),
        "rows": stats(x[:, 2]),
        "mean_phase_bytes": x[:, 3:6].mean(0).tolist(),
        "mean_phase_seeks": x[:, 6:].mean(0).tolist(),
        "storage_us": {
            name: stats((traffic + mbps - 1) // mbps + seeks * us)
            for name, (mbps, us) in PROFILES.items()
        },
    }


def sweep(c, queries, model, controls, plans, output):
    q = queries.astype(np.int32)
    proj = q @ c.centers.T
    full = (q @ c.vectors.astype(np.int32).T) * c.norms
    truth = np.argsort(-full, axis=1, kind="stable")[:, :10]
    np.savez(
        output / "truth.npz",
        queries=queries,
        ids=truth,
        scores=np.take_along_axis(full, truth, axis=1),
    )
    engines = {"pq8": pq_scores(c, q, proj)}
    opq_control = None
    if model:
        engines["opq4"] = pq_scores(c, q, proj, model[0])
        with np.load(model[1], allow_pickle=False) as z:
            require(
                np.array_equal(z["queries"][:32], c.queries),
                "OPQ reference queries differ",
            )
            opq_control = z["shorts"][:32]
    results = {}
    traces = {}
    read_ahead = {}
    for i, routers in enumerate(routes(c, q, proj)):
        scores = {k: next(g) for k, g in engines.items()}
        if i < len(controls):
            order = routers["grouped"][0]
            check_control(c, i, order, scores["pq8"], full[i], controls[i])
            if opq_control is not None:
                _, ids = select(c, order, c.lists, c.cap)
                require(
                    np.array_equal(top(scores["opq4"], ids, 256), opq_control[i]),
                    "OPQ shortlist mismatch",
                )
            continue
        for router, (order, dots) in routers.items():
            for limit in (16, 32, 48, 64, 96, 128, 192, 256, 640):
                if plans is not None and (router, limit) not in plans:
                    continue
                spans, ids = select(c, order, limit, c.cap)
                for engine, score in scores.items():
                    ks = (
                        (64, 128, 192, 256)
                        if plans is None
                        else plans[router, limit].get(engine, [])
                    )
                    if not ks:
                        continue
                    rank = top(score, ids, max(ks))
                    for k in ks:
                        label = f"{engine}/{router}/{limit}/{k}"
                        short = np.sort(rank[:k])
                        hits = int(np.count_nonzero(np.isin(truth[i], short)))
                        io = list(requests(c, spans, short))
                        results.setdefault(label, []).append(
                            [hits, dots, len(ids), *replay(io)]
                        )
                        if plans is not None:
                            read_ahead.setdefault(label, []).append(
                                [hits, dots, len(ids), *replay(coalesce(io, 4096))]
                            )
                            batch = np.empty((len(io), 5), dtype=np.int64)
                            batch[:, 0] = i
                            batch[:, 1:] = io
                            traces.setdefault(label, []).append(batch)
    for key, rows in results.items():
        path = output / key
        path.mkdir(parents=True)
        np.save(path / "metrics.npy", np.asarray(rows))
        if key in traces:
            np.savez_compressed(
                path / "trace.npz", reads=np.concatenate(traces.pop(key))
            )
    stats = {label: summarize(rows) for label, rows in results.items()}
    for label, result in stats.items():
        engine, router, _, _ = label.split("/")
        result["resident_bytes"] = resident_bytes(c, engine, router)
        if label in read_ahead:
            result["read_ahead_4096"] = summarize(read_ahead[label])
            # Resample queries rather than treating ten correlated hits as independent.
            hits = np.asarray(results[label])[:, 0]
            boot = (
                np.random.default_rng(905).choice(hits, (2000, len(hits))).mean(axis=1)
                / 10
            )
            result["recall_ci95"] = np.percentile(boot, [2.5, 97.5]).tolist()
    (output / "frontier.json").write_text(json.dumps(frontier(stats), indent=2))
    (output / "summary.json").write_text(json.dumps(stats, indent=2, allow_nan=False))
    return stats


def resident_bytes(c, engine, router):
    # Existing per-slot prefix through the book. Include explicit u32 IDs for
    # regrouped children and graph neighbors. Excludes platform stack and I/O.
    memory = WORK + int(c.bases.sum()) + 8 * len(c.bases)
    if engine == "opq4":
        memory += 65536 + (4096 - 65536) * len(c.bases)
    if router != "flat":
        memory += len(c.groups) * 260
    if router == "balanced":
        memory += 4 * len(c.sizes)
    if router == "three":
        memory += math.ceil(len(c.groups) / 8) * 260
    if router == "graph":
        memory += 12 * 4 * len(c.sizes)
    return memory


def frontier(stats):
    labels = sorted(
        stats, key=lambda key: (stats[key]["mean_bytes"], -stats[key]["recall"], key)
    )
    best = -1.0
    points = []
    for label in labels:
        if stats[label]["recall"] > best:
            points.append(label)
            best = stats[label]["recall"]
    return points


def choose(stats):
    # Fix finalists before looking at validation. Include a half-point margin
    # and the incumbent, even when they are not on the development frontier.
    choices = {
        k
        for k in stats
        if k.endswith(("/grouped/64/128", "/flat/48/128", "/flat/48/192"))
    }
    for prefix in {label.rsplit("/", 2)[0] for label in stats}:
        group = [k for k in stats if k.startswith(prefix + "/")]
        for target in (0.95, 0.955):
            feasible = [k for k in group if stats[k]["recall"] >= target]
            if feasible:
                choices.add(
                    min(
                        feasible,
                        key=lambda k: (
                            stats[k]["mean_bytes"],
                            stats[k]["centroids"][0],
                            k,
                        ),
                    )
                )
            else:
                choices.add(
                    max(
                        group,
                        key=lambda k: (stats[k]["recall"], -stats[k]["mean_bytes"]),
                    )
                )
    plans = {}
    for label in sorted(choices):
        engine, router, limit, k = label.split("/")
        plans.setdefault((router, int(limit)), {}).setdefault(engine, []).append(int(k))
    return plans


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fixture", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument(
        "--opq",
        type=Path,
        nargs=2,
        metavar=("MODEL", "REFERENCE"),
        help="trusted INT8 OPQ model and control shortlist NPZs",
    )
    parser.add_argument("--dev", type=int, default=256)
    parser.add_argument("--validate", type=int, default=1024)
    a = parser.parse_args()
    require(a.dev > 0 and a.validate > 0, "query counts must be positive")
    c = Corpus(a.fixture)
    require(
        c.lists == 64 and c.roots == 32 and len(c.centers) == 640,
        "expected the 640-leaf routing control",
    )
    a.output.mkdir(parents=True, exist_ok=False)
    dev = a.output / "dev"
    val = a.output / "validation"
    dev.mkdir()
    val.mkdir()
    metadata = {
        "fixture": digest(a.fixture),
        "opq": [digest(p) for p in a.opq] if a.opq else None,
        "script": digest(Path(__file__)),
        "profiles": PROFILES,
        "dev": a.dev,
        "validate": a.validate,
        "numpy": np.__version__,
        "dev_seed": 6221,
        "validation_seed": 7331,
        "lab": digest(Path(__file__).with_name("lab.py")),
    }
    (a.output / "inputs.json").write_text(json.dumps(metadata, indent=2))
    controls = host(["fixture", a.fixture.resolve()], "fixture", 1)["measurements"]
    queries = np.vstack((c.queries, mixtures(c.vectors, a.dev, metadata["dev_seed"])))
    held = mixtures(c.vectors, a.validate, metadata["validation_seed"])
    require(
        not set(map(bytes, queries)) & set(map(bytes, held)),
        "overlap between development and validation",
    )
    stats = sweep(c, queries, a.opq, controls, None, dev)
    print("Rust controls passed; development cases:", len(stats), flush=True)
    plans = choose(stats)
    (dev / "finalists.json").write_text(
        json.dumps([[r, n, v] for (r, n), v in plans.items()], indent=2)
    )
    scores = sweep(c, held, a.opq, [], plans, val)
    print("config recall mean_KiB p95_KiB median_seeks moderate_ms(p50/p95)")
    for label, v in sorted(scores.items(), key=lambda item: item[1]["mean_bytes"]):
        times = v["storage_us"]["moderate"]
        print(
            f"{label} {v['recall']:.3%} {v['mean_bytes'] / 1024:.1f} {v['bytes'][1] / 1024:.1f} {v['seeks'][0]} {times[0] / 1000:.2f}/{times[1] / 1000:.2f}"
        )


if __name__ == "__main__":
    main()
