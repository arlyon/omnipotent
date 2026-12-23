"""Collect text-only, revision-pinned MediaWiki snapshots for local review."""
import argparse
import json
import time
import urllib.parse
from html.parser import HTMLParser
from http.client import HTTPSConnection
from pathlib import Path

SITES = {'wikibooks:en': 'https://en.wikibooks.org', 'appropedia': 'https://www.appropedia.org'}
# English Completed books, in editorial order. Resolve page IDs, not mutable titles.
BOOKS = [126301, 10332, 402579, 57254, 136225, 130351, 372837, 408338, 219435, 38169,
         225876, 45904, 421148, 409751, 290736, 34580, 45673, 150951, 21027, 365354,
         1848, 224076, 224061, 293741, 290332, 82, 76, 283766, 415911, 58766]


class Blocks(HTMLParser):
    """Keep reading order and headings, not site chrome or third-party media."""
    skip = {'script', 'style', 'nav', 'figure', 'noscript', 'sup', 'table'}
    boundaries = {'p', 'li', 'pre', 'dt', 'dd', 'br', 'div', 'blockquote'}
    headings = {'h1', 'h2', 'h3', 'h4', 'h5', 'h6'}

    def __init__(self):
        super().__init__()
        self.hidden = []
        self.heading = False
        self.text = []
        self.blocks = []

    def flush(self):
        text = ' '.join(''.join(self.text).split())
        if text:
            self.blocks.append((self.heading, text))
        self.text.clear()

    def handle_starttag(self, tag, attrs):
        if tag in {'br', 'hr', 'img', 'input', 'meta', 'link', 'wbr', 'source', 'area', 'col'}:
            if tag == 'br' and not self.hidden:
                self.flush()
            return
        classes = set((dict(attrs).get('class') or '').split())
        if tag in self.skip or classes & {'mw-editsection', 'navbox', 'noprint', 'toc', 'printfooter'}:
            self.hidden.append(tag)
        elif self.hidden:
            if tag == self.hidden[-1]:
                self.hidden.append(tag)
        elif tag in self.boundaries | self.headings:
            self.flush()
            self.heading = tag in self.headings

    def handle_endtag(self, tag):
        if self.hidden:
            if self.hidden[-1] == tag:
                self.hidden.pop()
        elif tag in self.boundaries | self.headings:
            self.flush()
            self.heading = False

    def handle_data(self, data):
        if not self.hidden:
            self.text.append(data)


def article(site, page):
    parser = Blocks()
    parser.feed(page['text'])
    parser.close()
    parser.flush()
    parts = []
    children = parts
    for i, (heading, text) in enumerate(parser.blocks, 1):
        plain = {'value': text, 'associated': [], 'spans': []}
        if heading:
            children = []
            parts.append({'id': i, 'content': {'kind': 'section', 'data': {'heading': plain, 'children': children}}})
        else:
            children.append({'id': i, 'content': {'kind': 'paragraph', 'data': plain}})
    if not any(not h for h, _ in parser.blocks):
        return None
    rev = str(page['revid'])
    url = f'{SITES[site]}/w/index.php?oldid={rev}'
    return {'id': {'source': site, 'key': str(page['pageid'])}, 'title': page['title'],
            'parts': parts, 'tables': [], 'references': [], 'assets': [], 'links': [], 'extra': {},
            'provenance': {'origin_uri': url, 'language': 'en', 'revision': {'id': rev}, 'extra': {},
                           'licenses': [{'identifier': 'CC-BY-SA-4.0',
                                         'url': 'https://creativecommons.org/licenses/by-sa/4.0/',
                                         'attribution': f"{page['title']} contributors, {url}; text adapted, media and tables omitted. Site default; check exceptions before redistribution."}]}}


def api(site, **params):
    query = urllib.parse.urlencode({'format': 'json', 'formatversion': 2, 'maxlag': 5, **params})
    host = SITES[site].removeprefix('https://')
    delay = 6
    for attempt in range(5):
        time.sleep(delay)
        delay = 60 * 2**attempt
        client = HTTPSConnection(host, timeout=45)
        try:
            client.request('GET', '/w/api.php?' + query, headers={
                'User-Agent': 'OmnipotentLibraryResearch/0.1 (offline reference catalog; local text snapshot)'})
            with client.getresponse() as response:
                if response.status in (429, 502, 503, 504):
                    retry = response.getheader('Retry-After', '') or ''
                    if retry and not retry.isdecimal():
                        raise ValueError(f'{host}: retry after {retry}')
                    delay = max(delay, int(retry or '0'))
                    continue
                if response.status != 200:
                    raise ValueError(f'{host}: HTTP {response.status}')
                data = json.load(response)
                if data.get('error', {}).get('code') in ('maxlag', 'ratelimited'):
                    continue
                if 'error' in data:
                    raise ValueError(data['error'])
                return data
        except (OSError, json.JSONDecodeError) as error:
            if attempt == 4:
                raise ValueError(f'{host}: could not retrieve MediaWiki response') from error
        finally:
            client.close()
    raise ValueError(f'{host}: retry budget exhausted; resume later')


def listing(site, **params):
    token = {}
    while True:
        data = api(site, action='query', **params, **token)
        yield from data['query'][params['list']]
        if 'continue' not in data:
            break
        token = data['continue']


def selection(site, books, titles):
    if titles:
        yield from ({'page': title} for title in titles)
    elif site == 'appropedia':
        for row in listing(site, list='allpages', apnamespace=0, apfilterredir='nonredirects', aplimit=500):
            yield {'pageid': row['pageid']}
    else:
        completed = {row['pageid']: row['title'] for row in listing(
            site, list='categorymembers', cmtitle='Category:Completed_books', cmnamespace=0, cmlimit=500)}
        for key in books:
            title = completed[key]
            yield {'pageid': key}
            for row in listing(site, list='allpages', apprefix=title + '/', apfilterredir='nonredirects', aplimit=500):
                suffix = row['title'][len(title) + 1:].lower()
                if not suffix.startswith(('print version', 'printable version', 'collection', 'printable')):
                    yield {'pageid': row['pageid']}


def collect(site, pages, limit, out):
    seen = set()
    out.seek(0)
    for line in out:
        try:
            identity = json.loads(line)['id']
        except (KeyError, json.JSONDecodeError) as error:
            raise ValueError('damaged partial snapshot') from error
        if identity['source'] != site or not line.endswith('\n'):
            raise ValueError('wrong source or incomplete row in partial snapshot')
        seen.add(int(identity['key']))
    if limit and len(seen) > limit:
        raise ValueError('partial snapshot exceeds requested limit')
    for selector in pages:
        if len(seen) == limit:
            break
        if selector.get('pageid') in seen:
            continue
        page = api(site, action='parse', prop='text|revid', **selector)['parse']
        if page['pageid'] in seen:
            continue
        if site == 'appropedia':
            info = api(site, action='query', prop='info', pageids=page['pageid'])['query']['pages'][0]
            if info['pagelanguage'] != 'en':
                continue
        record = article(site, page)
        if record:
            seen.add(page['pageid'])
            print(json.dumps(record, ensure_ascii=False), file=out, flush=True)
            if len(seen) == limit:
                break
    if not seen:
        raise ValueError('no readable pages')


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('site', choices=SITES)
    cli.add_argument('output', type=Path)
    cli.add_argument('--limit', type=int)
    cli.add_argument('--resume', action='store_true', help='reuse a partial snapshot with the same selection')
    select = cli.add_mutually_exclusive_group()
    select.add_argument('--title', action='append')
    select.add_argument('--book', action='append', type=int, choices=BOOKS)
    args = cli.parse_args()
    if (args.limit is not None and args.limit <= 0) or (args.book and args.site != 'wikibooks:en'):
        cli.error('expected positive limit and Wikibooks-only book IDs')
    partial = args.output.with_suffix(args.output.suffix + '.partial')
    if args.output.exists():
        cli.error('output exists')
    with partial.open('r+' if args.resume else 'x+', encoding='utf-8') as stream:
        collect(args.site, selection(args.site, args.book or BOOKS, args.title), args.limit, stream)
    args.output.hardlink_to(partial)
    partial.unlink()
