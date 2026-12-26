"""Pack a Vite production build into the S31 HTTPS image (requires brotli)."""
import json
from pathlib import Path
import sys

import brotli

root, out = map(Path, sys.argv[1:])
out = out.resolve()
out.mkdir(parents=True, exist_ok=True)
mime = {'.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css',
        '.webmanifest': 'application/manifest+json', '.png': 'image/png', '.woff2': 'font/woff2',
        '.wasm': 'application/wasm', '.txt': 'text/plain'}
# The small HTML shell is served with a live, request-specific JSON snapshot.
html = (root/'index.html').read_text()
assert html.count('id="bootstrap">null</script>') == 1
(out/'shell.html').write_text(html)
files = [root/name for name in ('shadcn-svelte-LICENSE.txt', 'maplibre-LICENSE.txt', 'sw.js', 'manifest.webmanifest',
                               'icon-192.png', 'icon-512.png')]
for folder in ('assets', 'fonts', 'inference'):
    files.extend(sorted((root/folder).glob('*')))
entries = []
for path in files:
    data = path.read_bytes()
    encoded = brotli.compress(data, quality=6)
    assert brotli.decompress(encoded) == data
    target = out/(str(len(entries))+'.br')
    target.write_bytes(encoded)
    url = '/' + path.relative_to(root).as_posix()
    entries.append(f'{json.dumps(url)} => Some(({json.dumps(mime[path.suffix])}, include_bytes!({json.dumps(str(target))}))),')
shell = json.dumps(str(out/'shell.html'))
(out/'assets.rs').write_text(f'const SHELL: &str = include_str!({shell});\n' +
    "fn asset(path: &str) -> Option<(&'static str, &'static [u8])> { match path {\n" +
    '\n'.join(entries) + '\n_ => None,\n} }\n')
print(len(entries), 'assets')
