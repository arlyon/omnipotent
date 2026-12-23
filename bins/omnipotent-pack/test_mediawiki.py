import io
import json
import unittest
from unittest.mock import patch

import mediawiki as wiki


class SnapshotTests(unittest.TestCase):
    def test_article(self):
        page = {'title': 'Water', 'pageid': 12, 'revid': 54,
                'text': '<h2>Filter<span class="mw-editsection">edit</span></h2>'
                        '<p>Sand &amp; <b>gravel</b>.</p><table><tr><td>hidden</td></tr></table>'}
        record = wiki.article('appropedia', page)
        self.assertIsNotNone(record)
        assert record is not None
        self.assertEqual(record['id'], {'source': 'appropedia', 'key': '12'})
        self.assertEqual(record['provenance']['revision']['id'], '54')
        self.assertTrue(record['provenance']['origin_uri'].endswith('oldid=54'))
        self.assertIn('contributors', record['provenance']['licenses'][0]['attribution'])
        section = record['parts'][0]['content']['data']
        self.assertEqual(section['heading']['value'], 'Filter')
        self.assertEqual(section['children'][0]['content']['data']['value'], 'Sand & gravel.')
        self.assertNotIn('hidden', str(record))

    @patch('mediawiki.api')
    def test_book_membership_continuation_print_duplicates(self, api):
        self.assertEqual(len(set(wiki.BOOKS)), 30)
        api.side_effect = [
            {'query': {'categorymembers': []}, 'continue': {'cmcontinue': 'next'}},
            {'query': {'categorymembers': [{'title': 'Book', 'pageid': 42}]}},
            {'query': {'allpages': [{'title': 'Book/Chapter', 'pageid': 43},
                                    {'title': 'Book/Print version', 'pageid': 44}]}}]
        self.assertEqual(list(wiki.selection('wikibooks:en', [42], None)), [{'pageid': 42}, {'pageid': 43}])
        self.assertEqual(api.call_args_list[1].kwargs['cmcontinue'], 'next')
        self.assertEqual(api.call_args.kwargs['apprefix'], 'Book/')

    @patch('mediawiki.api')
    def test_app_language_dedup_and_resume(self, api):
        out = io.StringIO()
        page = {'title': 'Roof', 'pageid': 9, 'revid': 87, 'text': '<p>Tiles</p>'}
        api.side_effect = [{'parse': dict(page, pageid=8)}, {'query': {'pages': [{'pagelanguage': 'es'}]}},
                           {'parse': page}, {'query': {'pages': [{'pagelanguage': 'en'}]}}]
        wiki.collect('appropedia', [{'pageid': i} for i in [8, 9, 9]], None, out)
        wiki.collect('appropedia', [{'pageid': 9}], None, out)
        self.assertEqual(out.getvalue().count('\n'), 1)
        self.assertEqual(json.loads(out.getvalue())['id']['key'], '9')
        with self.assertRaises(ValueError):
            wiki.collect('wikibooks:en', [], None, out)
