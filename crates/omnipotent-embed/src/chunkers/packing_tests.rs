use super::packing::{Groups, pack};

#[derive(Default)]
struct Probe {
    costs: Vec<usize>,
    emitted: Vec<(usize, usize)>,
    fail: Option<(usize, usize)>,
}

impl Groups<()> for Probe {
    fn measure(&mut self, start: usize, end: usize) -> Result<usize, ()> {
        if self.fail == Some((start, end)) {
            return Err(());
        }
        Ok(self.costs[end - start - 1])
    }

    fn emit(&mut self, start: usize, end: usize) {
        self.emitted.push((start, end));
    }
}

#[test]
fn thresholds_are_inclusive_only_at_the_target_and_cap() {
    for (first, joined, merge) in [
        (127, 128, true),
        (128, 128, false),
        (64, 129, false),
        (63, 256, true),
        (63, 257, false),
        (63, 0, false),
        (384, 200, false),
    ] {
        let mut p = Probe {
            costs: vec![first, joined],
            ..Probe::default()
        };
        pack(2, &mut p).unwrap();
        if merge {
            assert_eq!(p.emitted, [(0, 2)]);
        } else {
            assert_eq!(p.emitted, [(0, 1), (1, 2)]);
        }
    }
}

#[test]
fn empty_tail_full_groups_and_measurement_failure() {
    let mut p = Probe {
        costs: vec![1; 8],
        ..Probe::default()
    };
    pack(0, &mut p).unwrap();
    assert!(p.emitted.is_empty());
    pack(17, &mut p).unwrap();
    assert_eq!(p.emitted, [(0, 8), (8, 16), (16, 17)]);
    p.emitted.clear();
    p.fail = Some((8, 10));
    assert_eq!(pack(17, &mut p), Err(()));
    assert_eq!(p.emitted, [(0, 8)]);
}
