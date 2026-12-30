"""Publish a reviewed queue of new atlas layers; resume from signed snapshots, not log messages."""
import argparse
import fcntl
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

import publish
from publish import catalogue, digest, require, ROOT
from r2_publish import preview, PreviewInterrupted
from signing import signer
from verify_public import Reader, audit, proof

REPO = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(REPO/'verification'), str(REPO/'bins/omnipotent-pack')]
import atlas_ledger
from atlas_ledger import load
from atlas_packs import build
from atlas_release import prepare
from map_extract import atomic, canonical, file_digest


def stage_inputs(work, dest, pin, pack, decisions, old):
    require(isinstance(decisions, dict) and decisions and not any((pin, name) in old for name in decisions),
            'empty batch or existing layer')
    for name, decision in decisions.items():
        require(isinstance(decision, dict) and isinstance(decision.get('evidence'), str)
                and decision['evidence'].strip(), f'missing rights evidence: {name}')
    batch = []
    for kind in ('map', 'terrain'):
        selected = {name for name in decisions if name.endswith('-'+kind)}
        if selected:
            batch.extend(prepare(work, work/(kind+'-plan.json'), dest, work/kind,
                                 decisions, selected=selected))
    require({item['id'] for item in batch} == decisions.keys(), 'invalid layer selection')
    packs = build(load(work/'coverage-ledger.json'), load(work/'regions.geojson')['features'],
                  load(work/'leaves.geojson')['features'], pin)
    known = {name for issuer, name in old if issuer == pin} | decisions.keys()
    # build() yields selections in dependency order, so no unresolved pack is advertised.
    for name, spec in packs.items():
        if name in known or not all(m['id'] in known for m in spec['members']):
            continue
        source = dest/(name+'.json')
        output = dest/(name+'.omnibin')
        atomic(source, canonical(spec))
        if not output.exists():
            temporary = dest/(name+'.omnibin.part')
            subprocess.run([pack, 'pack', '--input', source, '--output', temporary], check=True)
            temporary.replace(output)
        batch.append(dict(id=name, input=output.name))
        known.add(name)
    atomic(dest/'batch.json', canonical(batch))
    return batch, packs


def validate(work, dest, pin, seq, old, batch, decisions, packs):
    root = dest/'registry'
    raw = (root/ROOT).read_bytes()
    version, rows, _ = catalogue(raw, pin, lambda key: (root/key).read_bytes())
    require(version == seq and all(rows.get(k) == row for k, row in old.items()), 'wrong sequence or prior history')
    require(rows.keys()-old.keys() == {(pin, item['id']) for item in batch}, 'unexpected release set')
    features = {f['id']: f for f in load(work/'leaves.geojson')['features']}
    names = {f['id']: f['properties']['name'] for f in load(work/'regions.geojson')['features']}
    groups = load(work/'coverage-ledger.json')['groups']
    for item in batch:
        name = item['id']
        row = rows[pin, name]
        require('proof' in row and row['generation'] == 1 and
                (root/'collections'/name/'releases/1.json').read_bytes() == raw, f'invalid history: {name}')
        proof(row, pin)
        sha = row['sha256']
        obj = root/'objects/sha256'/sha[:2]/sha
        if name in decisions:
            area, kind = name.rsplit('-', 1)
            receipt = load(work/kind/(name+'.json'))
            require(receipt['sha256'] == decisions[name]['native_sha256'] and
                    row['proof']['redistributable'] == decisions[name]['redistributable'], f'rights mismatch: {name}')
            atlas_ledger.layer(features[area], kind, names, groups, row, receipt)
            atlas_ledger.check_archive(obj, row, receipt)
        else:
            require(row['summary']['members'] == packs[name]['members'] and
                    file_digest(obj) == sha == file_digest(dest/item['input']), f'wrong selection: {name}')
    return raw


def transfer(root, raw, basis, pin, remote):
    # A preview may expire during private staging. Never retry a conditional commit blindly.
    for attempt in range(4):
        try:
            with remote(root) as origin:
                live = origin.get(ROOT)[0]
                if live == raw:
                    return
                require(live == basis, 'registry advanced; review a fresh basis')
                require(publish.run('diff', root, pin, origin), 'unexpected empty diff')
                publish.run('push', root, pin, origin)
                return
        except PreviewInterrupted:
            if attempt == 3:
                raise
            time.sleep(15 * 4**attempt)


def deliver(work, queue, pin, pack, reader, remote, evidence, reserve):
    first = queue['sequence']
    previous = queue['root_sha256']
    require(type(first) is int and first > 0 and queue['batches'] and reserve >= 0, 'invalid queue')
    require(queue['boundaries_sha256'] == file_digest(work/'leaves.geojson'), 'boundary pin changed')
    for seq, decisions in enumerate(queue['batches'], first+1):
        prior = work/str(seq-1)/'registry'
        basis = (prior/ROOT).read_bytes()
        require(digest(basis) == previous, 'unexpected basis digest')
        version, old, pages = catalogue(basis, pin, lambda key: (prior/key).read_bytes())
        require(version == seq-1, 'unexpected basis sequence')
        for (issuer, name), row in old.items():
            require(issuer == pin and 'proof' in row, f'unexpected issuer or missing proof: {name}')
            proof(row, issuer)
        dest = work/str(seq)
        root = dest/'registry'
        evidence = [*evidence, root]
        marker = dest/'verified.json'
        intent = dict(sequence=seq, basis=previous, origin=reader.base, decisions=decisions)
        if marker.exists():
            done = load(marker)
            previous = file_digest(root/ROOT)
            require(done == dict(intent, root_sha256=previous) and
                    load(dest/'ledger.json')['root_sha256'] == previous, 'completed batch changed')
            continue
        live = reader.metadata(ROOT)
        require(live == basis or ((root/ROOT).is_file() and live == (root/ROOT).read_bytes()),
                'unexpected public index; do not restage')
        print('Preparing sequence', seq, 'layers', len(decisions), flush=True)
        root.mkdir(parents=True, exist_ok=True)
        if not (root/ROOT).exists():
            for key, data in pages.items():
                atomic(root/key, data)
            atomic(root/ROOT, basis)
        plan = dest/'intent.json'
        if plan.exists():
            require(load(plan) == intent, 'in-progress batch changed')
        batch, packs = stage_inputs(work, dest, pin, pack, decisions, old)
        if not plan.exists():
            atomic(plan, canonical(intent))
        if (root/ROOT).read_bytes() == basis:
            size = sum((dest/item['input']).stat().st_size for item in batch)
            require(shutil.disk_usage(work).free >= reserve+size+publish.CHUNK, 'insufficient staging space')
            subprocess.run([pack, 'registry', 'stage', '--root', root, '--batch', dest/'batch.json',
                            '--key', '-'], input=signer(pin), check=True)
        raw = validate(work, dest, pin, seq, old, batch, decisions, packs)
        require(shutil.disk_usage(work).free >= reserve+publish.CHUNK, 'insufficient transport space')
        transfer(root, raw, basis, pin, remote)
        receipt = dest/'public.jsonl'
        audit(reader, raw, pin, receipt)
        with remote(root) as origin:
            require(not publish.run('diff', root, pin, origin), 'nonempty post-publication diff')
        report = atlas_ledger.reconcile(work, root, receipt, evidence, pin, reader.base)
        previous = digest(raw)
        require(report['sequence'] == seq and report['root_sha256'] == previous and
                not set(report['missing']).intersection(decisions), 'incomplete batch coverage')
        atomic(dest/'ledger.json', canonical(report))
        atomic(marker, canonical(dict(intent, root_sha256=previous)))
        print('Verified sequence', seq, 'outstanding atlas entries', len(report['missing']), flush=True)
    require(digest(reader.metadata(ROOT)) == previous, 'public index no longer matches queue')


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('workspace', type=Path)
    cli.add_argument('queue', type=Path)
    cli.add_argument('--origin', required=True)
    cli.add_argument('--profile', required=True)
    cli.add_argument('--prefix', required=True)
    cli.add_argument('--evidence', type=Path, action='append', default=[])
    cli.add_argument('--reserve-bytes', type=int, required=True)
    args = cli.parse_args()
    os.umask(0o077)
    work = args.workspace.resolve()
    pack = Path(os.environ.get('PACK', REPO/'target/release/omnipotent-pack')).resolve(strict=True)
    pin = os.environ['REGISTRY_PUBLISHER']
    evidence = [work/'map', work/'terrain', *args.evidence]
    with (work/'.delivery.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        deliver(work, load(args.queue), pin, pack, Reader(args.origin),
                lambda root: preview(root, args.profile, args.prefix), evidence, args.reserve_bytes)


if __name__ == '__main__':
    main()
