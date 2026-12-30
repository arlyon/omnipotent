"""Install the Saint Martin selection from Central or a replay, then reboot offline."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import math
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time

import requests


@contextmanager
def boot(binary, image, replay):
    env = os.environ.copy()
    if replay is None:
        env.pop('OMNIPOTENT_TEST_REPLAY', None)
    else:
        env['OMNIPOTENT_TEST_REPLAY'] = str(replay)
    with subprocess.Popen([binary, image, '0'], stdout=subprocess.PIPE, text=True, env=env) as server:
        try:
            origin = server.stdout.readline().strip()
            assert origin.startswith('http://127.0.0.1:')

            def request(path, data=None):
                result = requests.request('GET' if data is None else 'POST', origin+path,
                                          json=data, timeout=30, allow_redirects=False)
                result.raise_for_status()
                assert result.status_code == 200, path
                return result.content if path.startswith('/tiles/') else result.json()
            yield request
        finally:
            server.send_signal(signal.SIGINT)
            server.wait(timeout=15)


def wait(request, ready):
    deadline = time.monotonic()+90
    while time.monotonic() < deadline:
        state = request('/library')
        if state['error'] or any(item.get('error') for item in state['queue']['items']):
            raise RuntimeError((state['error'], state['queue']))
        if ready(state):
            return
        time.sleep(.1)
    raise TimeoutError('Flash emulator did not finish processing the selection')


def run(binary, image, replay):
    if replay is None:
        from flash_sync import SOURCE
        publisher = SOURCE['publisher']
        url = SOURCE['url']+'/index.json'
    else:
        publisher = json.loads((replay/'index.json').read_bytes())['index']['publisher']
        url = 'http://192.168.1.2:8000/index.json'
    members = [dict(id='saint-martin-island-'+kind, publisher=publisher) for kind in ('combined', 'maps-only')]
    probes = {'saint-martin': (-63.08, 18.08), 'sint-maarten': (-63.05, 18.025)}
    ids = {f'{side}-{layer}' for side in probes for layer in ('map', 'terrain')}
    with boot(binary, image, replay) as request:
        request('/library', dict(action='add', url=url))
        wait(request, lambda s: s['available'])
        plan = request('/library/plan', members)
        assert plan['fits'] and not plan['missing'] and len(plan['leaves']) == 4
        assert {leaf['id'] for leaf in plan['leaves']} == ids
        print('Download and allocation bytes:', plan['download'], plan['required'])

        def queue(leaves):
            targets = [{k: leaf[k] for k in ('id', 'publisher', 'generation', 'sha256')}
                       for leaf in leaves if not leaf['installed']]
            request('/library', dict(action='enqueue', items=targets))

        queue(plan['leaves'][:1])
        wait(request, lambda s: len(s['installed']) == 1)
        rest = request('/library/plan', members)
        assert rest['download'] == plan['download']-plan['leaves'][0]['bytes']
        print('Remaining download bytes:', rest['download'])
        queue(rest['leaves'])
        wait(request, lambda s: len(s['installed']) == 4)
        assert request('/library/plan', members)['download'] == 0

    with boot(binary, image, image.parent/'absent') as request:
        installed = {item['release']['id']: item for item in request('/bundles')['installed']}
        assert installed.keys() == ids
        archives = request('/maps')
        assert {a['id'] for a in archives} == ids
        for archive in archives:
            name = archive['id']
            item = installed[name]
            release = item['release']
            start = 1048576+item['offset']
            with image.open('rb') as raw:
                raw.seek(start)
                assert hashlib.sha256(raw.read(release['bytes'])).hexdigest() == release['sha256']
            assert archive['licenses'] == release['summary']['provenance']['licenses']
            lon, lat = probes[name.rsplit('-', 1)[0]]
            z = archive['max_zoom']
            assert z == (12 if name.endswith('-terrain') else 15)
            x = int((lon+180)/360*2**z)
            y = int((1-math.asinh(math.tan(math.radians(lat)))/math.pi)/2*2**z)
            tile = request(f"/tiles/{name}/{archive['generation']}/{z}/{x}/{y}")
            assert tile
            print(name, z, x, y, len(tile))
        shared = request('/index.json')['index']['collections']
        assert {r['id']: r for r in shared} == {k: v['release'] for k, v in installed.items()
                                                 if v['release']['proof']['redistributable']}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('registry', nargs='?', type=Path, help='Signed replay directory; omit to install from Central')
    parser.add_argument('--device', type=Path, default=Path('target/debug/examples/flash_device'))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir='target') as directory:
        run(args.device, Path(directory)/'nor.img', args.registry)
