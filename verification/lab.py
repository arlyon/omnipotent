#!/usr/bin/env python3
"""Record verified search runs and compare like-for-like latency samples."""

import argparse
import csv
import hashlib
import json
import math
import os
import platform
import re
import statistics
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# rows, slots, distribution, shortlist, scan bytes, queries, storage
MATRIX = [
    (10000, 1, "uniform", 10, 65567, 32, "mapped"),
    (10000, 2, "ties", 32, 32768, 32, "resident"),
    (10000, 4, "skew", 64, 131072, 32, "buffered"),
    (10000, 8, "sparse", 128, 262144, 32, "mapped"),
    (100000, 16, "shared", 256, 524288, 32, "resident"),
    (100000, 32, "uniform", 128, 1048576, 32, "buffered"),
]
LARGE = [(n, 32, "skew", 256, 8388608, 32, "mapped") for n in (1000000, 10000000)]


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def cmd(*args, **kw):
    return subprocess.check_output(args, cwd=ROOT, text=True, **kw).strip()


def percentile(values, p):
    return sorted(values)[math.ceil(len(values) * p / 100) - 1]


def summary(samples):
    require(
        samples and all(type(t) is int and t > 0 for t in samples), "invalid timing"
    )
    return {
        **{f"p{p}_ns": percentile(samples, p) for p in (50, 95, 99)},
        "max_ns": max(samples),
        "qps": 1e9 / statistics.mean(samples),
    }


def host(args, mode, rounds):
    raw = cmd(
        "cargo",
        "run",
        "--locked",
        "--quiet",
        "--release",
        "-p",
        "omnipotent-index",
        "--example",
        "lab",
        "--",
        *map(str, args),
        env=dict(os.environ, LAB_MODE=mode, LAB_ROUNDS=str(rounds)),
    )
    if mode == "export":
        return {}
    rows = [
        {k: int(v) for k, v in row.items()} for row in csv.DictReader(raw.splitlines())
    ]
    n = 32 if args[0] in ("fixture", "bundle") else args[-1]
    require(
        [(r["round"], r["query"]) for r in rows]
        == [(i + 1, j) for i in range(rounds) for j in range(n)],
        "incomplete host measurements",
    )
    require(
        all(
            sum(r[k + "_ns"] for k in ("route", "books", "scan", "rerank"))
            == r["elapsed_ns"]
            for r in rows
        ),
        "phase timing mismatch",
    )
    times = [r["elapsed_ns"] for r in rows]
    return {
        "samples_ns": times,
        "summary": summary(times),
        "measurements": rows,
        "recall": sum(r["recall_hits"] for r in rows) / sum(r["truth"] for r in rows),
        "rows": rows[0]["rows"],
        "ram": rows[0]["ram"],
        "rounds": rounds,
        "queries": n,
    }


def expected_sweep():
    cases = set()
    for size, k, gaps in [
        (128, 10, False),
        (128, 100, False),
        (128, 128, False),
        (128, 256, False),
        (1024, 100, True),
        (4096, 256, False),
        (8192, 128, True),
    ]:
        powers = (range(9, 18) if k == 128 else [11]) if size == 128 else [11, 13, 17]
        for power in powers:
            for mode in ("Mapped", "Direct", "Staged"):
                for dual in ("false", "true"):
                    cases.add(
                        f"{size * 1024} {1 << power} {k} {str(gaps).lower()} {mode} {dual}"
                    )
    return cases


def parse_json(text):
    try:
        return json.loads(text)
    except json.JSONDecodeError as exc:
        raise ValueError(f"invalid benchmark JSON: {exc}") from exc


def fields(line):
    return {
        k: parse_json(v)
        for k, v in re.findall(r"(\w+)=(\[[0-9, ]+\]|true|false|\d+)", line)
    }


def board(log, fixture, reference):
    raw = fixture.read_bytes()
    requested = struct.unpack_from("<I", raw, 8)[0]
    stamp = struct.unpack_from("<Q", raw, 32)[0]
    pq = sum(r["pq_bytes"] for r in reference["measurements"][:32])
    lines = log.read_text(errors="replace").splitlines()
    require(
        lines.count("S31 catalog PASS") == lines.count("S31 sweep PASS") == 1,
        "need exactly one complete catalog and sweep run",
    )
    configs, sweep, global_runs, mounts = {}, {}, {}, {}
    for line in lines:
        if line.startswith("ram="):
            m = re.fullmatch(
                r"ram=(\d+) mount_us=(\d+) readd_us=(\d+) digest=([a-f0-9]{16})", line
            )
            if m is None:
                raise ValueError("invalid mount record")
            ram, mount, add, key = m.groups()
            require(int(ram) not in mounts, "duplicate mount")
            mounts[int(ram)] = {
                "mount_us": int(mount),
                "readd_us": int(add),
                "digest": key,
            }
        elif line.startswith("lab_v1 "):
            row = fields(line)
            name = f"s31/{row['ram']}/{'dual' if row['dual'] else 'single'}"
            times = [t * 1000 for t in row.pop("elapsed_us")]
            require(
                name not in configs
                and set(row)
                == {
                    "ram",
                    "dual",
                    "pq_bytes",
                    "backing_bytes",
                    "phases_us",
                    "jobs",
                    "join_us",
                    "delegated_rows",
                    "books",
                }
                and type(row["dual"]) is bool
                and len(times) == 32
                and row["pq_bytes"] == pq
                and len(row["phases_us"]) == 4
                and sum(row["phases_us"]) * 1000 == sum(times),
                "invalid board timings or logical scan size",
            )
            configs[name] = {
                "samples_ns": times,
                "summary": summary(times),
                "counters": row,
                "recall": reference["recall"],
                "queries": 32,
                "rounds": 1,
                "rows": reference["rows"],
                "ram": row["ram"],
            }
        elif line.startswith("sweep "):
            case, counters = line[6:].split(" us=")
            require(case not in sweep, "duplicate sweep case")
            data = fields("us=" + counters)
            require(
                set(data)
                == {"us", "copies", "jobs", "join", "updates", "fill", "cycles_per_row"}
                and data["us"] > 0
                and data["cycles_per_row"] > 0,
                "invalid sweep record",
            )
            sweep[case] = data
        elif line.startswith("global "):
            key, counters = line[7:].split(" bytes=")
            require(key not in global_runs, "duplicate global case")
            data = fields("bytes=" + counters)
            require(
                data["bytes"] == 5242880 and data["total_us"] >= data["scan_us"] > 0,
                "invalid global record",
            )
            global_runs[key] = data
    require(
        len(mounts) == 3
        and 262144 in mounts
        and requested in mounts
        and mounts[requested]["digest"] == f"{stamp:016x}",
        "fixture or mount mismatch",
    )
    require(
        set(configs)
        == {f"s31/{ram}/{mode}" for ram in mounts for mode in ("dual", "single")},
        "missing board configuration",
    )
    require(
        set(global_runs)
        == {
            f"mapped={m} dual={d}" for m in ("true", "false") for d in ("true", "false")
        },
        "incomplete global runs",
    )
    require(set(sweep) == expected_sweep(), "incomplete sweep")
    return configs, {
        "log_sha256": digest(log),
        "mounts": mounts,
        "sweep": sweep,
        "global_runs": global_runs,
    }


def flash_board(log, bundle, workload):
    # Rebuild the expected hits, article checksums and query manifest from
    # the original input, not a file produced by the device under test.
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "manifest.bin"
        report = cmd(
            "cargo",
            "run",
            "--release",
            "--locked",
            "--quiet",
            "-p",
            "omnipotent-index",
            "--example",
            "lab",
            "--",
            "flash",
            bundle.resolve(),
            workload.resolve(),
            path,
        )
        manifest = path.read_bytes()
    ref = fields(report)
    length, checksum, docs = struct.unpack_from("<III", manifest, 8)
    stamp = 0x811C9DC5
    for byte in manifest:
        stamp = ((stamp ^ byte) * 16777619) & 0xFFFFFFFF
    lines = log.read_text(errors="replace").splitlines()
    require(
        lines.count("S31 flash PASS") == 1
        and f"flash manifest={stamp:08x}" in lines
        and any(
            s.startswith(f"flash bytes={length} hash={checksum:08x} ") for s in lines
        ),
        "incomplete run or wrong bundle/query manifest",
    )
    cases, mounts, io = {}, {}, {}
    articles = [fields(s) for s in lines if s.startswith("S31 articles PASS ")]
    require(
        len(articles) == 1
        and articles[0]["count"] == docs
        and articles[0]["above16MiB"] > 0
        and articles[0]["rows"] == ref["rows"],
        "article check missing",
    )
    budgets = [256, 512, 1024, 2048, 4096, 8192, 16384, 24576, 30720]
    for line in lines:
        if line.startswith("ram kib="):
            m = fields(line.split(" digest=")[0])
            require(m["kib"] not in mounts, "duplicate mount")
            mounts[m["kib"]] = m
        elif line.startswith("flash_io "):
            r = fields(line)
            key = (r["size"], r["random"], r["shift"])
            require(
                key not in io and r["us"] > 0 and r["cycles"] > 0 and r["count"] > 0,
                "duplicate or invalid flash timing",
            )
            r["MBps"] = r["size"] * r["count"] / r["us"]
            io[key] = r
        elif line.startswith("bench kib="):
            r = fields(line)
            name = f"flash/{r['kib']}/{'dual' if r['dual'] else 'single'}"
            ns = [t * 1000 for t in r.pop("elapsed_us")]
            require(
                name not in cases
                and len(ns) == 32
                and len(r["phases_us"]) == 4
                and sum(ns) == 1000 * sum(r["phases_us"])
                and r["pq_bytes"] == ref["scanned"] * 32
                and r["reads"] == r["misses"]
                and (r["delegated"] > 0) == r["dual"],
                "invalid search timing",
            )
            cases[name] = {
                "samples_ns": ns,
                "summary": summary(ns),
                "counters": r,
                "queries": 32,
                "rounds": 1,
                "recall": ref["recall"] / 320,
                "rows": ref["rows"],
                "ram": r["kib"] * 1024,
            }
    require(
        set(mounts) == set(budgets)
        and set(cases)
        == {f"flash/{k}/{mode}" for k in budgets for mode in ("single", "dual")},
        "incomplete RAM sweep",
    )
    require(
        set(io)
        == {
            (n, random, shift)
            for n in (32, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536, 131072)
            for random in (False, True)
            for shift in (0, 1)
        },
        "incomplete flash sweep",
    )
    return cases, {
        "log_sha256": digest(log),
        "mounts": mounts,
        "articles": articles[0],
        "manifest_sha256": hashlib.sha256(manifest).hexdigest(),
        "io": list(io.values()),
    }


def capture(port, path, marker="S31 sweep PASS"):
    # Explicit opt-in only; never flash or select a device automatically.
    import serial

    with path.open("x") as output, serial.Serial(port, 115200, timeout=3) as dev:
        dev.dtr = False
        dev.rts = True
        time.sleep(0.2)
        dev.reset_input_buffer()
        dev.rts = False
        deadline = time.monotonic() + 160
        while time.monotonic() < deadline:
            line = dev.readline().decode(errors="replace").strip()
            if line:
                print(line, file=output, flush=True)
                if line == marker:
                    return
    raise ValueError(f"incomplete board run; inspect {path}")


def record(a):
    require(a.rounds > 0, "rounds must be positive")
    # Pin only this process and its children, never change the system governor.
    cpu_id = min(os.sched_getaffinity(0)) if a.cpu is None else a.cpu
    require(cpu_id in os.sched_getaffinity(0), "CPU outside allowed affinity")
    os.sched_setaffinity(0, {cpu_id})
    require(
        not (a.log or a.port) or (a.fixture and a.image),
        "board requires --fixture and --image",
    )
    require(not a.image or a.log or a.port, "--image requires --log or --port")
    require(not a.output.exists(), "history files are immutable; choose a new path")
    a.output.parent.mkdir(parents=True, exist_ok=True)
    cpu = next(
        (
            line.split(":", 1)[1].strip()
            for line in Path("/proc/cpuinfo").read_text().splitlines()
            if line.startswith("model name")
        ),
        platform.machine(),
    )
    sources = sorted(
        p
        for folder in (
            "crates/omnipotent-index/src",
            "crates/micropq/src",
            "crates/microbm25/src",
            "crates/omnipotent-format/src",
            "firmware/esp32s31/examples",
        )
        for p in (ROOT / folder).rglob("*.rs")
    )
    sources += [ROOT / p for p in ("Cargo.lock", "firmware/esp32s31/Cargo.lock")]
    cases: dict[str, dict] = {}
    run: dict[str, object] = {
        "version": 1,
        "timestamp_ns": time.time_ns(),
        "git": cmd("git", "rev-parse", "HEAD"),
        "source": {str(p.relative_to(ROOT)): digest(p) for p in sources},
        "host": {
            "cpu": cpu,
            "affinity": cpu_id,
            "system": platform.platform(),
            "rust": cmd("rustc", "--version"),
            "flags": os.getenv("RUSTFLAGS", ""),
        },
        "contracts": digest(ROOT / "verification/contracts.sha256"),
        "harness": [
            digest(Path(__file__)),
            digest(ROOT / "crates/omnipotent-index/examples/lab.rs"),
            digest(ROOT / "firmware/esp32s31/examples/search/sweep.rs"),
        ],
        "fixture": digest(a.fixture) if a.fixture else None,
        "cases": cases,
    }
    if a.host_bundle:
        require(
            a.fixture and not (a.port or a.log),
            "--host-bundle requires --fixture and no board",
        )
        run["fixture"] = {"queries": digest(a.fixture), "bundle": digest(a.host_bundle)}
        for kib in (256, 512, 1024, 2048, 4096, 8192, 16384, 24576, 30720):
            cases[f"host/bundle/{kib}"] = host(
                ["bundle", a.host_bundle.resolve(), a.fixture.resolve(), kib],
                "bundle",
                a.rounds,
            )
    elif a.flash:
        require(
            a.fixture and a.image and (a.port or a.log),
            "flash runs require --fixture, --image and --port or --log",
        )
        log = a.log
        if a.port:
            log = a.output.with_suffix(".serial.log")
            capture(a.port, log, "S31 flash PASS")
        configs, details = flash_board(log, a.flash, a.fixture)
        cases.update(configs)
        run["fixture"] = details["manifest_sha256"]
        run["board"] = dict(
            image_sha256=digest(a.image), bundle_sha256=digest(a.flash), **details
        )
    elif a.fixture:
        ref = host(["fixture", a.fixture.resolve()], "fixture", a.rounds)
        cases["host/fixture"] = ref
        if a.port or a.log:
            image = digest(a.image)
            log = a.log
            if a.port:
                log = a.output.with_suffix(".serial.log")
                capture(a.port, log)
            configs, details = board(log, a.fixture, ref)
            cases.update(configs)
            run["board"] = dict(image_sha256=image, **details)
    if not (a.fixture_only or a.flash or a.host_bundle):
        for *args, mode in MATRIX + (LARGE if a.large else []):
            name = "host/" + "/".join(map(str, [*args, mode]))
            cases[name] = host(["synthetic", *args], mode, a.rounds)
    require(cases, "no cases selected")
    with a.output.open("x") as f:
        json.dump(run, f, sort_keys=True, allow_nan=False, separators=(",", ":"))
        f.write("\n")
    for name, case in cases.items():
        s = case["summary"]
        print(
            f"{name} p50={s['p50_ns'] / 1000:.2f}us p95={s['p95_ns'] / 1000:.2f}us "
            f"qps={s['qps']:.1f} recall@10={case['recall']:.3%}"
        )


def regression(before, after, threshold, alpha):
    # One-sided exact sign test of paired query medians against the allowed slowdown.
    require(len(before) == len(after) and len(before) > 0, "unequal sample sets")
    ratios = [y / x for x, y in zip(before, after, strict=True)]
    n = len(ratios)
    slow = sum(x > 1 + threshold for x in ratios)
    p = sum(math.comb(n, k) for k in range(slow, n + 1)) / 2**n
    return statistics.median(ratios) - 1, p, p < alpha


def compare(old, new, threshold):
    require(0 <= threshold < 1, "threshold must be a fraction in [0,1)")
    for key in ("version", "host", "fixture", "contracts", "harness"):
        require(old[key] == new[key], "incompatible " + key)
    require(
        old["version"] == 1
        and old["cases"]
        and old["cases"].keys() == new["cases"].keys(),
        "incompatible workload set",
    )
    failed = False
    board_run = any(name.startswith("s31/") for name in old["cases"])
    tests = len(old["cases"]) + (6 if board_run else 0)
    if board_run:
        for history in (old, new):
            require(
                set(history["board"]["sweep"]) == expected_sweep(),
                "changed sweep cases",
            )
        for mode in ("Mapped", "Staged", "Direct"):
            for dual in ("false", "true"):
                label = f"{mode} {dual}"
                keys = sorted(k for k in expected_sweep() if k.endswith(label))
                samples = [
                    [run["board"]["sweep"][k]["cycles_per_row"] for k in keys]
                    for run in (old, new)
                ]
                effect, p, bad = regression(
                    samples[0], samples[1], threshold, 0.05 / tests
                )
                failed |= bad
                print(
                    f"sweep/{label} cycles/row change={effect:+.2%} p={p:.5g} {'REGRESSION' if bad else 'not flagged'}"
                )
    for name, b in old["cases"].items():
        c = new["cases"][name]
        for key in ("queries", "rounds", "ram", "rows", "recall"):
            require(b[key] == c[key], f"{name}: changed {key}")

        def medians(sample, name=name):
            ns, n = sample["samples_ns"], sample["queries"]
            require(
                n >= 8
                and sample["rounds"] > 0
                and len(ns) == sample["rounds"] * n
                and all(type(t) is int and t > 0 for t in ns),
                f"{name}: need at least eight paired queries",
            )
            return [statistics.median(ns[i::n]) for i in range(n)]

        effect, p, bad = regression(medians(b), medians(c), threshold, 0.05 / tests)
        failed |= bad
        print(
            f"{name} median change={effect:+.2%} p={p:.5g} {'REGRESSION' if bad else 'not flagged'}"
        )
    return int(failed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    run = sub.add_parser("record")
    run.add_argument("output", type=Path)
    run.add_argument("--fixture", type=Path)
    run.add_argument("--image", type=Path)
    run.add_argument("--rounds", type=int, default=5)
    run.add_argument("--cpu", type=int, help="pin host run to this allowed logical CPU")
    size = run.add_mutually_exclusive_group()
    size.add_argument("--large", action="store_true")
    size.add_argument("--fixture-only", action="store_true")
    size.add_argument(
        "--host-bundle",
        type=Path,
        help="replay the single-bundle RAM sweep on CPU with buffered memory, no device",
    )
    size.add_argument(
        "--flash",
        type=Path,
        help="complete v2 bundle on the S31; --fixture supplies the queries",
    )
    board_args = run.add_mutually_exclusive_group()
    board_args.add_argument("--log", type=Path)
    board_args.add_argument(
        "--port", help="reset this already flashed S31 and capture its benchmark"
    )
    export = sub.add_parser("fixture")
    export.add_argument("output", type=Path)
    diff = sub.add_parser("compare")
    diff.add_argument("before", type=Path)
    diff.add_argument("after", type=Path)
    diff.add_argument("--threshold", type=float, default=0.05)
    a = parser.parse_args()
    if a.action == "fixture":
        host(["export", a.output.resolve()], "export", 1)
        return 0
    if a.action == "record":
        return record(a)
    try:
        return compare(
            parse_json(a.before.read_text()),
            parse_json(a.after.read_text()),
            a.threshold,
        )
    except OSError as exc:
        raise ValueError(f"could not read history: {exc}") from exc


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError) as exc:
        print(f"lab: {exc}", file=sys.stderr)
        sys.exit(2)
