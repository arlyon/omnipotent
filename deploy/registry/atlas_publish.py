"""Publish the complete national atlas in one conditional, signed index change."""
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


def stage_inputs(work, dest, pin, pack, decisions, withdrawals):
    leaves = load(work/'leaves.geojson')['features']
    expected = {f['id']+'-'+kind for f in leaves for kind in ('map', 'terrain')}
    require(expected and decisions.keys() == expected, 'expected both layers of every country')
    for name, decision in decisions.items():
        require(isinstance(decision, dict) and isinstance(decision.get('evidence'), str)
                and decision['evidence'].strip(), f'missing rights evidence: {name}')
    packs = build(load(work/'coverage-ledger.json'), load(work/'regions.geojson')['features'], leaves, pin)
    require(not set(withdrawals).intersection(expected | packs.keys()), 'cannot withdraw a current selection')
    batch = []
    for kind in ('map', 'terrain'):
        selected = {name for name in decisions if name.endswith('-'+kind)}
        batch.extend(prepare(work, work/(kind+'-plan.json'), dest, work/kind, decisions, selected=selected))
    for name, spec in packs.items():
        require(all(m['id'] in expected for m in spec['members']), f'unknown pack member: {name}')
        source = dest/(name+'.json')
        output = dest/(name+'.omnibin')
        atomic(source, canonical(spec))
        if not output.exists():
            temporary = dest/(name+'.omnibin.part')
            subprocess.run([pack, 'pack', '--input', source, '--output', temporary], check=True)
            temporary.replace(output)
        batch.append(dict(id=name, input=output.name))
    removals = [dict(withdraw=name, sha256=sha) for name, sha in withdrawals.items()]
    atomic(dest/'batch.json', canonical(batch+removals))
    return batch, packs


def validate(work, dest, pin, seq, old, decisions, packs, withdrawals):
    root = dest/'registry'
    raw = (root/ROOT).read_bytes()
    version, rows, pages = catalogue(raw, pin, lambda key: (root/key).read_bytes())
    require(version == seq and not pages, 'expected one inline catalogue at the next sequence')
    names = decisions.keys() | packs.keys()
    retained = {k: row for k, row in old.items() if k[1] not in names and k[1] not in withdrawals}
    require(all(rows.get(k) == row for k, row in retained.items()), 'unrelated release changed')
    require(rows.keys()-retained.keys() == {(pin, name) for name in names}, 'unexpected release set')
    features = {f['id']: f for f in load(work/'leaves.geojson')['features']}
    labels = {f['id']: f['properties']['name'] for f in load(work/'regions.geojson')['features']}
    groups = load(work/'coverage-ledger.json')['groups']
    for name in sorted(names):
        row = rows[pin, name]
        prior = old.get((pin, name))
        if row != prior:
            generation = prior['generation']+1 if prior else 1
            history = root/'collections'/name/'releases'/f'{generation}.json'
            require(row['generation'] == generation and history.read_bytes() == raw, f'invalid history: {name}')
        require('proof' in row, f'missing proof: {name}')
        proof(row, pin)
        sha = row['sha256']
        obj = root/'objects/sha256'/sha[:2]/sha
        if name in decisions:
            area, kind = name.rsplit('-', 1)
            receipt = load(work/kind/(name+'.json'))
            require(receipt['sha256'] == decisions[name]['native_sha256'] and
                    row['proof']['redistributable'] == decisions[name]['redistributable'], f'rights mismatch: {name}')
            atlas_ledger.layer(features[area], kind, labels, groups, row, receipt)
            atlas_ledger.check_archive(obj, row, receipt)
        else:
            require(row['summary']['members'] == packs[name]['members'] and
                    file_digest(obj) == sha == file_digest(dest/(name+'.omnibin')), f'wrong selection: {name}')
    return raw


def transfer(root, raw, basis, pin, remote, withdrawals=None):
    # Retry only failures before the conditional commit. A restart after a
    # lost acknowledgement checks the exact remote root before doing anything.
    for attempt in range(4):
        try:
            with remote(root) as origin:
                live = origin.get(ROOT)[0]
                if live == raw:
                    return
                require(live == basis, 'registry advanced; review a fresh basis')
                require(publish.run('diff', root, pin, origin, withdrawals=withdrawals), 'unexpected empty diff')
                publish.run('push', root, pin, origin, withdrawals=withdrawals)
                return
        except PreviewInterrupted:
            if attempt == 3:
                raise
            time.sleep(15 * 4**attempt)


def deliver(work, review, pin, pack, reader, remote, evidence, reserve):
    require(set(review) == {'sequence', 'root_sha256', 'boundaries_sha256', 'layers', 'withdrawals'},
            'expected a single reviewed atlas snapshot')
    first = review['sequence']
    require(type(first) is int and first > 0 and reserve >= 0, 'invalid basis')
    require(review['boundaries_sha256'] == file_digest(work/'leaves.geojson'), 'boundary pin changed')
    prior = work/str(first)/'registry'
    basis = (prior/ROOT).read_bytes()
    require(digest(basis) == review['root_sha256'], 'unexpected basis digest')
    version, old, pages = catalogue(basis, pin, lambda key: (prior/key).read_bytes())
    require(version == first, 'unexpected basis sequence')
    decisions, withdrawals = review['layers'], review['withdrawals']
    require(isinstance(decisions, dict) and isinstance(withdrawals, dict), 'invalid review')
    for (issuer, name), row in old.items():
        require(issuer == pin and 'proof' in row, f'unexpected issuer or missing proof: {name}')
        proof(row, issuer)
    for name, sha in withdrawals.items():
        row = old.get((pin, name))
        require(row and row['sha256'] == sha and row['summary']['kind'] in ('map', 'pack'),
                f'unknown, unrelated or changed withdrawal: {name}')
    seq = first+1
    dest = work/str(seq)
    root = dest/'registry'
    marker = dest/'verified.json'
    intent = dict(sequence=seq, origin=reader.base, review=review)
    live = reader.metadata(ROOT)
    if marker.exists():
        actual = file_digest(root/ROOT)
        require(load(marker) == dict(intent, root_sha256=actual) and digest(live) == actual and
                load(dest/'ledger.json')['root_sha256'] == actual, 'completed snapshot changed')
        return
    require(live == basis or ((root/ROOT).is_file() and live == (root/ROOT).read_bytes()),
            'unexpected public index; do not restage')
    print('Preparing one snapshot', seq, 'layers', len(decisions), flush=True)
    root.mkdir(parents=True, exist_ok=True)
    plan = dest/'intent.json'
    if plan.exists():
        require(load(plan) == intent, 'in-progress review changed')
    else:
        require(not (root/ROOT).exists(), 'use a fresh workspace for a different candidate')
    if not (root/ROOT).exists() or (root/ROOT).read_bytes() == basis:
        batch, packs = stage_inputs(work, dest, pin, pack, decisions, withdrawals)
        names = decisions.keys() | packs.keys()
        for (_, name), row in old.items():
            if row['summary']['kind'] in ('map', 'pack'):
                require(name in names or name in withdrawals, f'unreviewed prior atlas entry: {name}')
        atomic(plan, canonical(intent))
        for key, data in pages.items():
            atomic(root/key, data)
        atomic(root/ROOT, basis)
        size = sum((dest/item['input']).stat().st_size for item in batch)
        require(shutil.disk_usage(work).free >= reserve+size+publish.CHUNK, 'insufficient staging space')
        subprocess.run([pack, 'registry', 'stage', '--root', root, '--batch', dest/'batch.json',
                        '--key', '-'], input=signer(pin), check=True)
    else:
        packs = build(load(work/'coverage-ledger.json'), load(work/'regions.geojson')['features'],
                      load(work/'leaves.geojson')['features'], pin)
    raw = validate(work, dest, pin, seq, old, decisions, packs, withdrawals)
    require(shutil.disk_usage(work).free >= reserve+publish.CHUNK, 'insufficient transport space')
    transfer(root, raw, basis, pin, remote, withdrawals)
    receipt = dest/'public.jsonl'
    audit(reader, raw, pin, receipt)
    with remote(root) as origin:
        require(not publish.run('diff', root, pin, origin), 'nonempty post-publication diff')
    report = atlas_ledger.reconcile(work, root, receipt, [*evidence, root], pin, reader.base)
    require(report['sequence'] == seq and report['root_sha256'] == digest(raw) and
            not report['missing'], 'incomplete national atlas')
    atomic(dest/'ledger.json', canonical(report))
    atomic(marker, canonical(dict(intent, root_sha256=digest(raw))))
    print('Verified complete atlas', seq, flush=True)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('workspace', type=Path)
    cli.add_argument('review', type=Path)
    cli.add_argument('--origin', required=True)
    cli.add_argument('--profile', required=True)
    cli.add_argument('--prefix', required=True)
    cli.add_argument('--reserve-bytes', type=int, required=True)
    args = cli.parse_args()
    os.umask(0o077)
    work = args.workspace.resolve()
    pack = Path(os.environ.get('PACK', REPO/'target/release/omnipotent-pack')).resolve(strict=True)
    pin = os.environ['REGISTRY_PUBLISHER']
    with (work/'.delivery.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        deliver(work, load(args.review), pin, pack, Reader(args.origin),
                lambda root: preview(root, args.profile, args.prefix), [work/'map', work/'terrain'], args.reserve_bytes)


if __name__ == '__main__':
    main()
