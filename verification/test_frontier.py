import unittest
from types import SimpleNamespace

import numpy as np
from centroids import centroid_reads, inline_reads, int4, lloyd, project
from frontier import (
    balanced_groups,
    coalesce,
    frontier,
    graph_order,
    replay,
    requests,
    select,
    summarize,
    top,
)


class CentroidTests(unittest.TestCase):
    def test_signed_int4_and_per_leaf_scale(self):
        x = np.zeros((2, 256), dtype=np.int32)
        x[:, :2] = [[-7, 7], [70, -70]]
        encoded = int4(x)
        self.assertEqual(encoded["codes"][:, 0].tolist(), [0x79, 0x97])
        proj, _ = project(x, **encoded)
        np.testing.assert_array_equal(proj, x @ x.T)

    def test_opq_order_and_rotation_direction(self):
        book = np.zeros((64, 16, 4), dtype=np.int8)
        book[0, 2, 0] = -3
        book[1, 15, 1] = 5
        mat = np.roll(np.eye(256, dtype=np.int8), 1, axis=1)
        codes = np.zeros((1, 32), dtype=np.uint8)
        codes[0, 0] = 0xF2
        q = np.zeros((1, 256), dtype=np.int32)
        q[0, -1] = 10
        q[0, 4] = 3
        proj, _ = project(q, codes, book=book, matrix=mat, scale=1.0, factor=1.0)
        self.assertEqual(proj.item(), -15)

    def test_empty_cell_keeps_its_word(self):
        words, ids = lloyd(np.array([[[1.0], [3.0]]]), np.array([[[0.0], [50.0]]]), 2)
        self.assertEqual(words.tolist(), [[[2.0], [50.0]]])
        self.assertEqual(ids.tolist(), [[0, 0]])

    def test_inline_moves_centroids_without_shifting_rerank_data(self):
        base = 65536 + 64 * 256 + 560
        sizes = np.ones(128, dtype=int)
        sizes[64] = 300
        c = SimpleNamespace(
            slots=np.repeat([0, 1], 64),
            bases=[base, base],
            bounds=np.r_[0, sizes.cumsum()],
            starts=[0, 64],
        )
        self.assertEqual(
            list(centroid_reads(c, [64, 63])),
            [(0, 0, 560 + 63 * 256, 256), (0, 1, 560, 256)],
        )
        tail = [(1, 1, base + 363 * 32, 256), (2, 1, base + 363 * 288, 4)]
        trace = list(
            inline_reads(
                c,
                [(j, int(sizes[j])) for j in range(64, 128)],
                [(0, 1, base, 32), *tail],
            )
        )
        self.assertEqual(trace[-2:], tail)
        end = base - 64 * 256
        for phase, slot, start, n in trace[:-2]:
            self.assertEqual((phase, slot, start), (0, 1, end))
            self.assertLessEqual(n, 8192)
            end += n
        self.assertEqual(end, tail[0][2])


class FrontierTests(unittest.TestCase):
    def test_whole_row_budget_before_physical_sort(self):
        c = SimpleNamespace(
            sizes=np.array([3, 5]),
            bounds=np.array([0, 3, 8]),
            rows=np.arange(8),
            slots=np.array([0, 0]),
            starts=np.array([0, 8]),
            bases=np.array([2048]),
            slot=np.zeros(8, dtype=int),
            lengths=np.array([8]),
            row=np.arange(8),
        )
        spans, ids = select(c, [1, 0], 2, 6 * 32 + 31)
        self.assertEqual(ids.tolist(), [3, 4, 5, 6, 7, 0])
        short = top(np.zeros(8), ids, 2)
        self.assertEqual(short.tolist(), [0, 3])
        self.assertEqual(
            list(requests(c, spans, short, [2080])),
            [
                (0, 0, 2048 + 3 * 32, 160),
                (1, 0, 2304, 256),
                (1, 0, 3072, 256),
                (2, 0, 4352, 4),
                (2, 0, 4364, 4),
            ],
        )
        self.assertEqual(select(c, [1], 1, 31)[1].size, 0)

    def test_sector_overlap_adjacency_and_slot_change(self):
        reads = [(0, 0, 480, 64), (0, 0, 544, 32), (1, 0, 1024, 256), (2, 1, 1536, 4)]
        self.assertEqual(replay(reads), [1024, 512, 512, 1, 0, 1])
        self.assertEqual(
            summarize([[10, 4, 2, *replay(reads)]])["storage_us"]["moderate"],
            [1103] * 3,
        )

    def test_coalescing_does_not_cross_slots_or_phases(self):
        reads = [(0, 0, 32, 64), (0, 0, 1540, 32), (0, 1, 3072, 32), (1, 1, 4096, 256)]
        self.assertEqual(list(coalesce(reads, 512)), reads)
        self.assertEqual(
            list(coalesce(reads, 1024)), [reads[0], (0, 0, 512, 1024), *reads[1:]]
        )
        self.assertEqual(replay(coalesce(reads, 1024)), [2560, 512, 0, 2, 1, 0])

    def test_groups_and_graph_do_not_duplicate_leaves(self):
        sizes = np.arange(18)
        groups = balanced_groups(np.eye(18, dtype=int), sizes)
        self.assertEqual(sorted(np.concatenate(groups)), list(range(1, 18)))
        self.assertEqual([len(g) for g in groups], [8, 8, 1])
        edges = np.array([[1, 2], [0, 2], [0, 1]])
        self.assertEqual(graph_order(np.ones(3), edges, [0, 0], 8).tolist(), [0, 1, 2])

    def test_dominated_and_duplicate_points_are_excluded(self):
        points = {
            k: {"mean_bytes": x, "recall": y}
            for k, x, y in [("a", 1, 0.8), ("b", 1, 0.9), ("c", 2, 0.9), ("d", 3, 0.95)]
        }
        self.assertEqual(frontier(points), ["b", "d"])
