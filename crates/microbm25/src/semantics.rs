//! Pure retrieval transitions, also extracted by Charon for the Lean proofs.

#[derive(Clone, Copy)]
pub enum Binary {
    And,
    Or,
    Except,
}

/// Nonzero masks identify the positive terms to score. At block granularity
/// an excluded term might occur in an entirely different document.
#[inline]
pub fn combine(op: Binary, upper: bool, left: u32, right: u32) -> u32 {
    match op {
        Binary::Except if !upper && right != 0 => 0,
        Binary::Except => left,
        Binary::And if left == 0 || right == 0 => 0,
        Binary::And | Binary::Or => left | right,
    }
}

/// The first ID is absolute (including zero). Later gaps are strictly positive.
#[inline]
pub fn next_doc(previous: Option<u32>, gap: u32, docs: u32) -> Option<u32> {
    // Keep the checked result explicit: the extractor treats Option's `?`
    // implementation as opaque, which would add an unproved assumption.
    let candidate = match previous {
        None => Some(gap),
        Some(_) if gap == 0 => None,
        Some(old) => old.checked_add(gap),
    };
    match candidate {
        Some(id) if id < docs => Some(id),
        _ => None,
    }
}

pub enum Alignment {
    Read,
    Match,
    Restart(u32),
}

/// Compare in start coordinates. A target beyond u32::MAX cannot match, but
/// is not evidence of corrupt data: the cursor will run out of positions.
#[inline]
pub fn align(start: u32, offset: u32, position: u32) -> Alignment {
    if position < offset {
        return Alignment::Read;
    }
    let candidate = position - offset;
    if candidate < start {
        Alignment::Read
    } else if candidate == start {
        Alignment::Match
    } else {
        Alignment::Restart(candidate)
    }
}
