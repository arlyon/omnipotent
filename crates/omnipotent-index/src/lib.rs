//! Omnipotent collection adapters and document-level fusion.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod geo;
pub mod lexical;
pub use micropq::*;

/// A desktop caller may reuse one allocation across sequential stages. Rust's
/// borrow prevents resizing the buffer until all loans from the stage expire.
#[derive(Default)]
pub struct GrowingArena(alloc::vec::Vec<u8>);
impl GrowingArena {
    pub fn acquire(&mut self, bytes: usize) -> Result<&mut [u8], Error> {
        if bytes > self.0.len() {
            self.0
                .try_reserve(bytes - self.0.len())
                .map_err(|_| Error::Budget)?;
            self.0.resize(bytes, 0);
        }
        Ok(&mut self.0[..bytes])
    }
}
