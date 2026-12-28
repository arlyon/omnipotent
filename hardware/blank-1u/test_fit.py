import unittest

from shell import build


class Fit(unittest.TestCase):
    def test_sizes(self):
        for slots, packs, draft in [(0, 1, 0), (2, 1, 1), (4, 2, 1)]:
            with self.subTest(slots=slots):
                parts, model = build(slots, packs, draft=draft)
                self.assertEqual(len(model.children), 4+2*slots)
                self.assertAlmostEqual(parts["shell"].val().BoundingBox().zmax,
                                       80*packs + 18.4 + slots*6, places=4)
                self.assertLess(parts["shell"].val().Volume(), parts["blank"].val().Volume())

    def test_key_rejects_reversed_stack(self):
        from shell import spacer, pitch, rim
        from rails import guides
        rail = guides(pitch, -1, 12, 16)
        for part in (spacer(), rim(4.4), rim(10.4)):
            self.assertAlmostEqual(part.intersect(rail).val().Volume(), 0)
            reversed_part = part.rotate((0, 0, 0), (0, 0, 1), 180)
            self.assertGreater(reversed_part.intersect(rail).val().Volume(), 0)

    def test_bad_inputs(self):
        for args in [dict(slots=-1), dict(packs=0), dict(unit=2), dict(draft=-1)]:
            with self.assertRaises(ValueError):
                build(**args)
