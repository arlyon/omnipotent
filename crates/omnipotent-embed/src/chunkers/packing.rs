//! Hybrid 128 driver. Extracted directly by verification/check.sh.
//! Indices address ordered representatives of a single article.

pub trait Groups<E> {
    /// Measure [start, end). Zero rejects a structurally incompatible merge.
    fn measure(&mut self, start: usize, end: usize) -> Result<usize, E>;
    fn emit(&mut self, start: usize, end: usize);
}

fn group_end<E>(start: usize, size: usize, groups: &mut impl Groups<E>) -> Result<usize, E> {
    let mut end = start + 1;
    let mut current = groups.measure(start, end)?;
    while end < size && end - start < 8 && current < 128 {
        let joined = groups.measure(start, end + 1)?;
        // A short group may overshoot the target once, up to the hard limit.
        if joined == 0 || joined > 256 || (joined > 128 && current >= 64) {
            break;
        }
        current = joined;
        end += 1;
    }
    Ok(end)
}

pub fn pack<E>(size: usize, groups: &mut impl Groups<E>) -> Result<(), E> {
    let mut start = 0;
    while start < size {
        let end = group_end(start, size, groups)?;
        groups.emit(start, end);
        start = end;
    }
    Ok(())
}
