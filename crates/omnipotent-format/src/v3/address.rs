//! Independently extracted by verification/check.sh. The caller has decoded the
//! little-endian fields, but the selected group and frame may be untrusted.

pub fn spans(base: u64, limit: u64, first: u32, count: u32) -> Option<(u64, u64)> {
    let start = 12 * first as u64;
    let end = start + 12 * count as u64;
    if count == 0 || limit < base || end > limit - base {
        return None;
    }
    Some((base + start, base + end))
}

pub fn frame(
    base: u64,
    limit: u64,
    doc: u32,
    docs: u32,
    start: u64,
    end: u64,
) -> Option<(u64, u64)> {
    if doc >= docs || limit < base || start >= end || end > limit - base {
        return None;
    }
    if (doc == 0 && start != 0) || (doc + 1 == docs && end != limit - base) {
        return None;
    }
    Some((base + start, base + end))
}
