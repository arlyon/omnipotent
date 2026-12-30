import gzip
import unittest
from unittest.mock import patch

import numpy as np
import shapely

import map_plan as plan


class MapPlan(unittest.TestCase):
    def test_hilbert_order_and_zoom_offsets(self):
        # PMTiles v3, z=2 in row-major display order, including parent IDs 0..4.
        ids = [[5, 6, 19, 20], [8, 7, 18, 17], [9, 12, 13, 16], [10, 11, 14, 15]]
        for y, latitude in enumerate([75, 25, -25, -75]):
            for x, longitude in enumerate([-135, -45, 45, 135]):
                point = shapely.Point(longitude, latitude).buffer(.1)
                tile = ids[y][x]
                self.assertEqual(plan.tile_ranges(point, 2, 2).tolist(), [[tile, tile+1]])
        world = shapely.box(-180, -90, 180, 90)
        self.assertEqual(plan.tile_ranges(world, 0, 4).tolist(), [[0, 341]])

    def test_disconnected_coasts_and_hole(self):
        islands = shapely.union_all([shapely.box(-180, 1, -179, 2), shapely.box(179, 1, 180, 2)])
        self.assertEqual(plan.tile_ranges(islands, 2, 2).tolist(), [[8, 9], [17, 18]])
        lake = shapely.box(-180, -90, 180, 90).difference(shapely.box(-91, -1, 1, 67))
        self.assertEqual(plan.tile_ranges(lake, 2, 2).tolist(), [[5, 7], [8, 21]])

    def test_run_clipping_gaps_and_reused_contents(self):
        # IDs 1..5 share bytes, ID 6 is missing, ID 8 reuses the first offset.
        data = gzip.compress(bytes([3, 1, 6, 1, 5, 1, 1, 130, 1, 4, 130, 1, 1, 0, 1]))
        ids, runs, offsets, lengths = plan.directory(data)
        self.assertEqual(ids.tolist(), [1, 7, 8])
        self.assertEqual(runs.tolist(), [5, 1, 1])
        self.assertEqual(offsets.tolist(), [0, 130, 0])
        self.assertEqual(lengths.tolist(), [130, 4, 130])
        self.assertEqual(plan.sizes([(offsets, lengths)])['tile_bytes'], 134)
        with self.assertRaises(ValueError):
            plan.directory(gzip.compress(bytes([1, 2, 128])))

    def test_sizes_counts_shared_payload_once(self):
        result = plan.sizes([(np.array([5, 5, 18, 100000]), np.array([10, 10, 5, 5]))])
        self.assertEqual(result['tile_bytes'], 20)

    def test_changed_source_is_rejected_before_body_read(self):
        with patch.object(plan.session(), 'get') as get:
            response = get.return_value.__enter__.return_value
            response.status_code = 206
            response.headers = {'Content-Range': 'bytes 10-19/100', 'ETag': 'new'}
            with self.assertRaises(ValueError):
                plan.read_range('url', 10, 20, 'old', 100)
            response.iter_content.assert_not_called()
