"""Run the sparse publisher with a dedicated, loopback-only Wrangler remote preview."""
import argparse
import base64
from contextlib import contextmanager
import fcntl
import io
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import socket
import subprocess
import tempfile
import time

from botocore.exceptions import ClientError
import requests

import publish


class PreviewInterrupted(RuntimeError):
    """No conditional root write was attempted; a fresh preview can resume."""


class Binding:
    """The subset of Origin's storage operations used by publish.run."""
    def __init__(self, url, secret, slot, wrangler):
        self.session = requests.Session()
        self.session.trust_env = False
        self.session.headers.update(Authorization='Bearer '+secret, **{'Accept-Encoding': 'identity'})
        self.url, self.slot, self.wrangler = url, slot, wrangler

    def call(self, method, key, **kwargs):
        with self.session.request(method, self.url+key, timeout=(5, 180), allow_redirects=False, **kwargs) as response:
            code = response.status_code
            if code in (404, 412):
                error = 'NoSuchKey' if code == 404 else 'PreconditionFailed'
                raise ClientError({'Error': {'Code': error}, 'ResponseMetadata': {'HTTPStatusCode': code}}, method)
            publish.require(code == 200, f'R2 {method} {key}: HTTP {code}')
            if method == 'HEAD':
                return {'ContentLength': int(response.headers['Content-Length']), 'ETag': response.headers['ETag']}
            if method == 'GET':
                return {'Body': io.BytesIO(response.content), 'ETag': response.headers['ETag']}

    def head_object(self, Key, **kwargs):
        return self.call('HEAD', Key)

    def get_object(self, Key, **kwargs):
        return self.call('GET', Key)

    def put_object(self, Bucket, Key, Body, ContentMD5, **kwargs):
        if Key.startswith('chunks/'):
            publish.require(kwargs.get('IfNoneMatch') == '*', 'chunks are immutable')
            # A private slot per invocation keeps temporary storage bounded. The
            # preview promotes it server-side with SHA-256 and conditional create.
            # Retry only the private slot on transient Wrangler fetch failures.
            # The subprocess shares the file offset. Never retry the commit here.
            for attempt in range(4):
                Body.seek(0)
                result = subprocess.run([*self.wrangler, 'r2', 'object', 'put', f'{Bucket}/{self.slot}',
                                         '--remote', '--pipe'], stdin=Body, stderr=subprocess.PIPE)
                if not result.returncode:
                    break
                if b'fetch failed' not in result.stderr:
                    raise RuntimeError(f'Wrangler staging upload failed for {Key} (exit {result.returncode})')
                if attempt == 3:
                    raise PreviewInterrupted(f'Staging transport failed for {Key}')
                print(f'Transient staging failure for {Key}; retrying from byte zero', flush=True)
                time.sleep(2**attempt)
            self.call('POST', Key)
        else:
            headers = {'X-Hex-MD5': base64.b64decode(ContentMD5).hex(), 'Content-Type': 'application/json'}
            if 'IfMatch' in kwargs:
                headers['If-Match'] = kwargs['IfMatch']
            else:
                headers['If-None-Match'] = kwargs['IfNoneMatch']
            self.call('PUT', Key, headers=headers, data=Body)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command', choices=['pull', 'diff', 'push'])
    parser.add_argument('root', type=Path)
    parser.add_argument('--profile', required=True)
    parser.add_argument('--prefix', required=True, help='Explicit bucket prefix; empty for the live registry')
    args = parser.parse_args()
    with preview(args.root, args.profile, args.prefix) as origin:
        publish.run(args.command, args.root, os.environ['REGISTRY_PUBLISHER'], origin)


@contextmanager
def preview(root, profile, prefix):
    publish.require(re.fullmatch('(?:[a-z0-9-]+/)*', prefix), 'invalid prefix')
    bucket = os.environ['REGISTRY_BUCKET']
    root.mkdir(parents=True, exist_ok=True)
    wrangler = [os.environ.get('WRANGLER', 'wrangler'), '--profile', profile]
    with (root/'.writer.lock').open('a') as lock, tempfile.TemporaryDirectory(dir=root.parent) as tmp:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        work = Path(tmp)
        slot = secrets.token_hex(16)
        secret = secrets.token_hex(32)
        shutil.copyfile(Path(__file__).with_name('r2-writer.mjs'), work/'writer.mjs')
        (work/'.dev.vars').write_text('SECRET='+secret+'\n')
        (work/'wrangler.json').write_text(json.dumps(dict(
            name='registry-writer-'+slot, main='writer.mjs', compatibility_date='2026-06-01',
            workers_dev=False, preview_urls=False, vars=dict(PREFIX=prefix, SLOT=slot),
            r2_buckets=[dict(binding='BUCKET', bucket_name=bucket)])))
        with socket.socket() as sock:
            sock.bind(('127.0.0.1', 0))
            port = sock.getsockname()[1]
        url = f'http://127.0.0.1:{port}/'
        process = subprocess.Popen([*wrangler, 'dev', '--remote', '--ip', '127.0.0.1', '--port', str(port),
                                    '--inspector-port', '0'], cwd=work, stdin=subprocess.DEVNULL)
        try:
            binding = Binding(url, secret, prefix+'staging/'+slot, wrangler)
            origin = publish.Origin(bucket, binding)
            deadline = time.monotonic()+90
            while True:
                if process.poll() is not None or time.monotonic() >= deadline:
                    raise PreviewInterrupted('Wrangler remote preview unavailable')
                try:
                    with binding.session.get(url, timeout=3, allow_redirects=False) as response:
                        if response.status_code == 403:
                            break
                except (requests.ConnectionError, requests.Timeout):
                    pass
                time.sleep(0.5)
            yield origin
        finally:
            process.terminate()
            process.wait(timeout=30)


if __name__ == '__main__':
    main()
