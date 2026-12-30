import hashlib
import unittest
from unittest.mock import patch

from requests import Response
from requests.exceptions import ChunkedEncodingError

import verify_public as public


class AuditTest(unittest.TestCase):
    def setUp(self):
        self.reader = public.Reader('https://example.invalid')
        self.body = bytes(range(100))
        self.sha = hashlib.sha256(self.body).hexdigest()
        self.calls = []
        self.corrupt = False
        self.enterContext(patch.object(public, 'CHUNK', 50))
        self.enterContext(patch.object(self.reader.http, 'request', self.request))

    def request(self, method, url, headers, **kwargs):
        span = (headers or {}).get('Range')
        self.calls.append((method, span))
        response = Response()
        response.status_code = 200
        response.headers.update({'ETag': f'"{self.sha}"', 'Accept-Ranges': 'bytes',
                                 'Access-Control-Allow-Origin': '*', 'Content-Length': '100'})
        response._content_consumed = True
        response._content = self.body
        if method == 'HEAD':
            response._content = b''
        elif not span:
            def cut(_):
                yield self.body[:51]
                raise ChunkedEncodingError('interrupted at seam')
            response.iter_content = cut
        elif span == 'bytes=100-':
            response.status_code = 416
            response.headers['Content-Range'] = 'bytes */100'
        else:
            self.assertEqual(headers['If-Range'], f'"{self.sha}"')
            start, end = span[6:].split('-')
            start, end = int(start), int(end or 99)
            response.status_code = 206
            response._content = self.body[start:end+1]
            if self.corrupt and end != 99:
                response._content = bytes(len(response._content))
            response.headers.update({'Content-Range': f'bytes {start}-{end}/100',
                                     'Content-Length': str(end-start+1)})
        return response

    def test_resume_inside_seam(self):
        self.reader.object(self.sha, 100)
        self.assertEqual(self.calls, [('HEAD', None), ('GET', None), ('GET', 'bytes=51-'),
                                      ('GET', 'bytes=34-65'), ('GET', 'bytes=100-')])
        self.assertEqual(self.reader.received, 132)

    def test_bad_seam_body(self):
        self.corrupt = True
        with self.assertRaisesRegex(ValueError, 'bad partial read'):
            self.reader.object(self.sha, 100)

    def test_corrupt_full_stream_with_correct_etag(self):
        self.body = bytes(100)
        with self.assertRaisesRegex(ValueError, 'bad digest'):
            self.reader.object(self.sha, 100)
