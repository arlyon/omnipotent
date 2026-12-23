//! Byte-level dispatch extracted independently by verification/check.sh.

/// Literal, case-sensitive ownership of a raw path, before percent decoding.
#[derive(Clone, Copy)]
pub struct Route<'a> {
    pub(crate) base: &'a [u8],
    pub(crate) subtree: bool,
    pub(crate) strip: bool,
}

// Keep the traversal generic so extraction does not require a nested
// borrow of a slice of borrowed paths. Route is the only implementation.
pub trait Rule: Copy {
    fn lookup(self, path: &[u8]) -> Option<usize>;
}

impl Rule for Route<'_> {
    fn lookup(self, path: &[u8]) -> Option<usize> {
        decide(path, self.base, self.subtree, self.strip)
    }
}

pub fn select(mut routes: &[impl Rule], path: &[u8]) -> Option<usize> {
    while !routes.is_empty() {
        if let Some(offset) = routes[0].lookup(path) {
            return Some(offset);
        }
        routes = &routes[1..];
    }
    None
}

// None passes control back to the host. Some(n) authorizes serving the
// suffix at n, with an empty suffix denoting the mounted root.
pub fn decide(path: &[u8], base: &[u8], subtree: bool, strip: bool) -> Option<usize> {
    if path.len() < base.len() {
        return None;
    }
    let mut i = 0;
    while i < base.len() {
        if path[i] != base[i] {
            return None;
        }
        i += 1;
    }
    if i != path.len() && (!subtree || path[i] != b'/') {
        return None;
    }
    Some(if strip { i } else { 0 })
}
