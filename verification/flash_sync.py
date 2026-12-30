"""Opt-in device smoke test. Fetch the published Wikipedia fixture over HTTPS.

Run with the release flash_device example built; no board or credentials required.
Set OMNIPOTENT_TEST_REPLAY to a downloaded signed mirror to test without network I/O.
"""
import hashlib
import http.client
import json
import os
import signal
import struct
import subprocess
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

SOURCE = {'id': 'omnipotent', 'url': 'https://registry.omnipotent.arlyon.dev',
          'publisher': 'e5ce327e92c4999f6e1055351b01ae3b1721594be3fee634735bfd86ce41e1fe'}
BOOK = 'wikipedia-en-flash-20mb'
GENERATION = 3
DIGEST = '722d88160dab1f882fdd41da1aff17293f3a4fd3a7b55e382f54cc8a0157beaa'


@contextmanager
def boot(directory):
    args = ['target/release/examples/flash_device', directory/'nor.img', '0']
    with subprocess.Popen(args,
                          stdout=subprocess.PIPE, text=True) as server:
        try:
            assert server.stdout is not None
            address = server.stdout.readline().strip()
            assert address.startswith('http://127.0.0.1:')
            port = int(address.rsplit(':', 1)[1])

            def request(method, path, body=None, expected=200):
                conn = http.client.HTTPConnection('127.0.0.1', port, timeout=10)
                try:
                    conn.request(method, path, json.dumps(body) if body is not None else None,
                                 {'Content-Type': 'application/json'})
                    response = conn.getresponse()
                    data = response.read()
                    assert response.status == expected, (response.status, data[:200])
                    return json.loads(data)
                finally:
                    conn.close()
            yield request
        finally:
            if server.poll() is None:
                server.send_signal(signal.SIGINT)
            server.wait(timeout=10)


def wait(request):
    for _ in range(360):
        jobs = request('GET', '/jobs')
        if jobs and all(job['state'] not in ('queued', 'running') for job in jobs):
            assert all(job['state'] == 'complete' for job in jobs), jobs
            return jobs
        time.sleep(0.25)
    raise TimeoutError('device jobs did not finish')


def run(directory):
    print('Transport:', 'signed replay' if 'OMNIPOTENT_TEST_REPLAY' in os.environ else 'direct HTTPS')
    with boot(directory) as request:
        request('POST', '/library', {'action': 'add', 'url': SOURCE['url']+'/index.json'})
        wait(request)
        source, = request('GET', '/library')['sources']
        assert source['sequence'] > 0
        assert source == {'url': SOURCE['url'], 'publisher': SOURCE['publisher'], 'sequence': source['sequence']}
        request('PUT', '/subscriptions/'+BOOK, {'publisher': source['publisher'], 'auto': True, 'pinned': GENERATION})
        print(wait(request))
        installed, = request('GET', '/bundles')['installed']
        release = installed['release']
        start = 1048576 + installed['offset']
        image = (directory/'nor.img').read_bytes()
        assert image[:1048576] == b'\xff'*1048576
        assert start < 16*1024*1024 < start + release['bytes']
        data = image[start:start+release['bytes']]
        assert hashlib.sha256(data).hexdigest() == release['sha256'] == DIGEST
        # Query with an actual stored passage vector, not synthetic text.
        assert data[:8] == b'OMNIBIN\x01' and data[4096:4104] == b'OMNIPQ8\0'
        data = data[4096:]
        clusters = struct.unpack_from('<I', data, 8)[0]
        rows = struct.unpack_from('<I', data, 32+4*clusters)[0]
        vectors = 36+8*clusters+12-8*(clusters % 2)+256*clusters+65536+32*rows
        query = {'embedding': struct.unpack_from('256b', data, vectors)}
        hits = request('POST', '/search', query)['hits']
        assert 0 < len(hits) <= 10 and hits[0]['row'] == 0 and hits[0]['bundle'] == BOOK
        assert hits[0]['title'] and hits[0]['excerpt']
        path = f"/resources/{BOOK}/{GENERATION}/{hits[0]['document']}"
        assert request('GET', path)['title'] == hits[0]['title']
        request('GET', path.replace(f'/{GENERATION}/', f'/{GENERATION-1}/'), expected=404)
        assert request('GET', '/library')['installed'][0]['release'] == release
        print('Verified bytes:', release['bytes'], 'first hit:', hits[0])
    with boot(directory) as request:
        assert request('POST', '/search', query)['hits'] == hits
        assert [job['kind'] for job in wait(request)] == ['refresh']
        print('Reboot preserved all hits; no duplicate download.', request('GET', '/storage'))


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp:
        run(Path(tmp))
