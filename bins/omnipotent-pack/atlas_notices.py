"""Central's attribution for clipped Protomaps and Mapterhorn resources.

The full source-specific credits remain embedded in each PMTiles archive.
These notices supplement them, not a replacement licence for the aggregate.
"""
from pathlib import Path
import json

SOURCES = Path(__file__).resolve().parents[2] / 'docs/atlas-extraction'
# Last-Modified on a pinned 206 response, not the survey date of each source.
MODIFIED = {
    '0fbab8c6e15461e192b647c6e85b067e-524': '2026-12-25T09:06:49Z',
    'fa356a37f6efbb757fe00d1767bddf01-2650': '2026-09-11T14:58:22Z',
}
TERRAIN = (
    'Elevation data via Mapterhorn. Regional extract of converted, combined and resampled sources. '
    'Keep these notices and the embedded PMTiles credits (producers, datasets, dates, source and licence links) '
    'on redistribution. Source terms apply independently. No official endorsement. '
    'Where applicable: produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH '
    '2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved. '
    'The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability '
    'for any use of the Copernicus WorldDEM-30. Subsequent users must retain these obligations. '
    'Contains public sector information licensed under the Open Government Licence v3.0. '
    '© Environment Agency, Scottish Government, Welsh Government and NRW. '
    'https://www.nationalarchives.gov.uk/doc/open-government-licence/version/3/ '
    'Contains information licensed under the Open Government Licence – Canada. '
    'https://open.canada.ca/en/open-government-licence-canada '
    'Data from the Faroese Environment Agency, Umhvørvisstovan: DTM hæddarmodell, 2025. '
    'https://www.foroyakort.fo/um-foeroyakort/terms-and-conditions-in-english '
    'Elevation data 2021-2024: Republic of Estonia Land and Spatial Development Board. '
    'https://geoportaal.maaruum.ee/opendata-licence '
    'Federal Office of Topography swisstopo. ASTER GDEM courtesy of METI and NASA. '
    'Conține informații publice în baza Licenței pentru Guvernare Deschisă v1.0. '
    'bevat overheidsinformatie, verkregen onder de modellicentie voor gratis hergebruik Vlaanderen v1.0. '
    'Datenlizenz Deutschland – Namensnennung – Version 2.0: https://www.govdata.de/dl-de/by-2-0. '
    'CC BY 4.0: https://creativecommons.org/licenses/by/4.0/.'
)


def provenance(kind):
    if kind not in ('map', 'terrain'):
        raise ValueError('Unknown source')
    source = json.loads((SOURCES / (kind+'-source.json')).read_bytes())
    if kind == 'terrain':
        notice = dict(identifier='LicenseRef-Mapterhorn-Sources', name='Mapterhorn source licences',
                      url='https://mapterhorn.com/attribution', attribution=TERRAIN)
    else:
        notice = dict(identifier='ODbL-1.0', name='Open Database Licence 1.0',
                      url='https://opendatacommons.org/licenses/odbl/1-0/',
                      attribution=source['attribution']['attribution']+'. Regional extract; includes Natural Earth.')
    revision = source['etag'].strip('"')
    return dict(origin_uri=source['url'], language=None, revision=dict(id=revision, modified=MODIFIED.get(revision)),
                licenses=[notice], extra={})
