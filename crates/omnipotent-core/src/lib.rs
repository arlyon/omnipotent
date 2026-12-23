//! Sans-I/O routing and job lifecycles. No transport, storage, allocator or executor.
#![no_std]
#![forbid(unsafe_code)]

mod delegate;
#[cfg(target_has_atomic = "32")]
pub mod jobs;
#[cfg(target_has_atomic = "32")]
mod lifecycle;

pub use delegate::Route;

impl<'a> Route<'a> {
    /// Own just this path, e.g. `/opds`. Panics for non-absolute paths.
    pub const fn exact(path: &'a str) -> Self {
        let base = path.as_bytes();
        assert!(!base.is_empty() && base[0] == b'/');
        Self {
            base,
            subtree: false,
            strip: false,
        }
    }

    /// Own this base and descendants without rewriting the path. Panics for
    /// non-absolute bases or trailing slashes other than the root `/`.
    pub const fn tree(path: &'a str) -> Self {
        let mut route = Self::exact(path);
        if route.base.len() == 1 {
            route.base = b"";
        } else {
            assert!(route.base[route.base.len() - 1] != b'/');
        }
        route.subtree = true;
        route
    }

    /// Like [`Self::tree`], but remove the base before resource lookup.
    /// The same configuration restrictions apply.
    pub const fn mount(path: &'a str) -> Self {
        Self {
            strip: true,
            ..Self::tree(path)
        }
    }
}

/// The only application effect in the file-serving protocol. `None` means
/// no operation: the host retains the request, including its unread body.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation<'a> {
    Serve(&'a str),
}

/// Classify a raw absolute path without its query. The first match wins.
/// A missing resource inside a matched namespace is *not* a route miss.
#[must_use]
pub fn classify<'a>(routes: &[Route<'_>], path: &'a str) -> Option<Operation<'a>> {
    if !path.starts_with('/') {
        return None;
    }
    let n = delegate::select(routes, path.as_bytes())?;
    // The removed bytes equal a complete UTF-8 string.
    Some(Operation::Serve(if n == path.len() {
        "/"
    } else {
        &path[n..]
    }))
}

#[cfg(test)]
mod tests {
    use super::{Operation::Serve, Route, classify};

    #[test]
    fn ownership_and_rebasing() {
        let routes = [
            Route::exact("/opds"),
            Route::tree("/resources"),
            Route::mount("/bibliothèque"),
        ];
        for path in [
            "/",
            "/opds/",
            "/resources-old",
            "/resources%2F42",
            "/bibliothèques",
            "*",
        ] {
            assert_eq!(classify(&routes, path), None);
        }
        for path in ["/opds", "/resources", "/resources/42/metadata"] {
            assert_eq!(classify(&routes, path), Some(Serve(path)));
        }
        assert_eq!(classify(&routes, "/bibliothèque"), Some(Serve("/")));
        assert_eq!(classify(&routes, "/bibliothèque/"), Some(Serve("/")));
        assert_eq!(
            classify(&routes, "/bibliothèque/a%20b"),
            Some(Serve("/a%20b"))
        );
        assert_eq!(
            classify(&[Route::tree("/"), Route::mount("/x")], "/x/y"),
            Some(Serve("/x/y"))
        );
        assert_eq!(classify(&[Route::mount("/")], "/x"), Some(Serve("/x")));
        assert_eq!(classify(&[], "/"), None);
    }
}
