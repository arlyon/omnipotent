//! Sans-I/O 296 × 128 display. A frame is a set of non-overlapping rectangles
//! into a single 2-bit raster: paper, black, yellow, red, high bits first.
#![no_std]

mod screen;
pub mod waveshare;
pub use screen::{Activity, Edition, Icon, Screen};
#[cfg(target_arch = "wasm32")]
mod wasm;

pub const WIDTH: usize = 296;
pub const HEIGHT: usize = 128;
pub const STRIDE: usize = WIDTH / 4;
pub const BYTES: usize = STRIDE * HEIGHT;
const LIMIT: usize = 16;

/// Horizontal coordinates are bytes (four pixels); vertical coordinates are rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Region {
    pub x: u8,
    pub y: u8,
    pub width: u8,
    pub height: u8,
}

impl Region {
    const FULL: Self = Self {
        x: 0,
        y: 0,
        width: STRIDE as u8,
        height: HEIGHT as u8,
    };
    fn area(self) -> usize {
        self.width as usize * self.height as usize
    }
}

pub struct Display {
    pixels: [u8; BYTES],
    regions: [Region; LIMIT],
    count: usize,
    synced: bool,
}

impl Default for Display {
    fn default() -> Self {
        Self::new()
    }
}

impl Display {
    pub const fn new() -> Self {
        Self {
            pixels: [0; BYTES],
            regions: [Region {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            }; LIMIT],
            count: 0,
            synced: false,
        }
    }

    /// Render in place. Until acknowledged, abandoning this update forces the
    /// next render to resynchronise, even if its content is identical.
    pub fn render(&mut self, screen: &Screen<'_>, edition: Edition) -> &[Region] {
        let mut bounded = false;
        let mut left = STRIDE;
        let mut top = HEIGHT;
        let mut right = 0;
        let mut bottom = 0;
        self.count = 0;
        let mut raster = screen::Raster::new(screen, edition);
        for y in 0..HEIGHT {
            let row = raster.row(y);
            let offset = y * STRIDE;
            let old = &self.pixels[offset..offset + STRIDE];
            if old == row {
                continue;
            }
            if self.synced {
                top = top.min(y);
                bottom = y + 1;
                let mut x = 0;
                while x < STRIDE {
                    if old[x] == row[x] {
                        x += 1;
                        continue;
                    }
                    let start = x;
                    let mut end = x + 1;
                    // Four bytes of bounds cost as much as a four-byte gap.
                    while x < STRIDE && x < end + 4 {
                        if old[x] != row[x] {
                            end = x + 1;
                        }
                        x += 1;
                    }
                    left = left.min(start);
                    right = right.max(end);
                    if bounded {
                        continue;
                    }
                    let active = &mut self.regions[..self.count];
                    if let Some(r) = active.iter_mut().find(|r| {
                        r.y as usize + r.height as usize == y
                            && r.x as usize == start
                            && r.width as usize == end - start
                    }) {
                        r.height += 1;
                    } else if self.count == LIMIT {
                        bounded = true;
                    } else {
                        self.regions[self.count] = Region {
                            x: start as u8,
                            y: y as u8,
                            width: (end - start) as u8,
                            height: 1,
                        };
                        self.count += 1;
                    }
                }
            }
            self.pixels[offset..offset + STRIDE].copy_from_slice(row);
        }
        if !self.synced {
            self.regions[0] = Region::FULL;
            self.count = 1;
        } else if self.count > 1 {
            let bounds = Region {
                x: left as u8,
                y: top as u8,
                width: (right - left) as u8,
                height: (bottom - top) as u8,
            };
            if bounded
                || bounds.area() + 4
                    <= self.regions[..self.count]
                        .iter()
                        .map(|r| r.area() + 4)
                        .sum::<usize>()
            {
                self.regions[0] = bounds;
                self.count = 1;
            }
        }
        self.synced = self.count == 0;
        self.regions()
    }

    pub fn regions(&self) -> &[Region] {
        &self.regions[..self.count]
    }
    pub fn pixels(&self) -> &[u8; BYTES] {
        &self.pixels
    }
    /// Call only after the host has applied every region and completed refresh.
    pub fn commit(&mut self) {
        self.synced = true;
        self.count = 0;
    }
    pub fn invalidate(&mut self) {
        self.synced = false;
    }
}
