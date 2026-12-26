//! Waveshare 2.9-inch G. The vendor's `epd2in9g.py` getbuffer/display path
//! rotates landscape 90° counterclockwise, then writes a full frame. Do not
//! assume this controller accepts the simulator's rectangular updates.
use crate::{BYTES, Edition, HEIGHT, Screen, WIDTH, screen::Raster};

pub struct Panel {
    frame: [u8; BYTES],
    synced: bool,
}

/// After panel initialization, send each command followed by its data. Wait
/// for BUSY release before committing. On any error, leave uncommitted.
pub type Transfer<'a> = [(u8, &'a [u8]); 2];

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

impl Panel {
    pub const fn new() -> Self {
        Self {
            frame: [0; BYTES],
            synced: false,
        }
    }

    pub fn prepare(&mut self, screen: &Screen<'_>, edition: Edition) -> Option<Transfer<'_>> {
        let mut raster = Raster::new(screen, edition);
        let mut changed = !self.synced;
        for y in 0..HEIGHT {
            let row = raster.row(y);
            let shift = 6 - 2 * (y % 4);
            for x in 0..WIDTH {
                let pigment = (row[x / 4] >> (6 - 2 * (x % 4))) & 3;
                // This controller uses 00 for black and 01 for white.
                let code = [1, 0, 2, 3][pigment as usize];
                let byte = &mut self.frame[(WIDTH - 1 - x) * (HEIGHT / 4) + y / 4];
                let next = (*byte & !(3 << shift)) | (code << shift);
                changed |= *byte != next;
                *byte = next;
            }
        }
        self.synced = !changed;
        changed.then_some([(0x10, &self.frame), (0x12, &[0])])
    }

    pub fn commit(&mut self) {
        self.synced = true;
    }
    pub fn invalidate(&mut self) {
        self.synced = false;
    }
}
