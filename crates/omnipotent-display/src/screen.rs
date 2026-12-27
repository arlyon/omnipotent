use crate::{STRIDE, WIDTH};

mod live;
pub use live::Activity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edition {
    BlackYellow,
    RedWhite,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Moon,
    Radio,
    Books,
    Mail,
    Sun,
    Battery,
    Live(Activity),
}

/// Presentation inputs, not sensors. Missing measurements are not zeroes.
#[derive(Clone, Copy)]
pub struct Screen<'a> {
    pub header: &'a str,
    pub title: &'a str,
    pub detail: &'a str,
    pub footer: &'a str,
    pub icon: Option<Icon>,
    pub battery: Option<u8>,
    pub used: Option<u8>,
}

impl<'a> Screen<'a> {
    pub const fn new(icon: Icon, header: &'a str, title: &'a str, detail: &'a str) -> Self {
        Self {
            icon: Some(icon),
            header,
            title,
            detail,
            footer: "",
            battery: None,
            used: None,
        }
    }
}

const PAPER: u8 = 0;
const BLACK: u8 = 1;
const ICONS: &[u8] = include_bytes!("icons.bin");
const FONT: &[u8] = include_bytes!("glyphs.bin");

fn glyph(c: char) -> &'static [u8] {
    let code = c.to_ascii_uppercase() as usize;
    let index = if (32..96).contains(&code) { code } else { 63 };
    &FONT[(index - 32) * 29..][..29]
}

struct Line {
    bytes: [u8; STRIDE],
    y: usize,
}

impl Line {
    fn fill(&mut self, x: usize, width: usize, ink: u8) {
        for i in x..(x + width).min(WIDTH) {
            let shift = 6 - (i % 4) * 2;
            let byte = &mut self.bytes[i / 4];
            *byte = (*byte & !(3 << shift)) | (ink << shift);
        }
    }

    fn text(&mut self, mut x: usize, y: usize, text: &str, scale: usize, ink: u8) {
        if self.y < y || self.y >= y + 14 * scale {
            return;
        }
        let row = 1 + (self.y - y) / scale * 2;
        for c in text.chars() {
            let g = glyph(c);
            let advance = g[0] as usize * scale;
            if x + advance > WIDTH - 4 {
                break;
            }
            let bits = u16::from_be_bytes([g[row], g[row + 1]]);
            for col in 0..16 {
                if bits & (0x8000 >> col) != 0 {
                    self.fill(x + col * scale, scale, ink);
                }
            }
            x += advance;
        }
    }

    fn meter(&mut self, x: usize, label: &str, value: Option<u8>, ink: u8) {
        let value = value.filter(|v| *v <= 100);
        self.text(x, 97, label, 1, BLACK);
        if let Some(n) = value {
            let digits = [b'1', b'0' + n / 10 % 10, b'0' + n % 10, b'%'];
            let start = if n == 100 {
                0
            } else if n >= 10 {
                1
            } else {
                2
            };
            if let Ok(percent) = core::str::from_utf8(&digits[start..]) {
                self.text(x + 96 + start * 8, 97, percent, 1, BLACK);
            }
        } else {
            self.text(x + 110, 97, "--", 1, BLACK);
        }
        if (113..123).contains(&self.y) {
            self.fill(x, 134, BLACK);
            if (115..121).contains(&self.y) {
                self.fill(x + 2, 130, PAPER);
                self.fill(x + 2, 130 * value.unwrap_or(0) as usize / 100, ink);
                for i in 1..10 {
                    self.fill(x + 1 + i * 13, 1, PAPER);
                }
            }
        }
    }
}

pub(super) struct Raster<'a> {
    screen: &'a Screen<'a>,
    line: Line,
    inks: [u8; 4],
    icon: &'static [u8],
    title_scale: usize,
}

impl<'a> Raster<'a> {
    pub fn new(screen: &'a Screen<'a>, edition: Edition) -> Self {
        let mut icon = ICONS;
        // Only the illustrated scenario icons are in the archived artwork.
        let index = match screen.icon {
            Some(Icon::Radio) => 1,
            Some(Icon::Books) => 2,
            Some(Icon::Mail) => 3,
            Some(Icon::Sun) => 4,
            Some(Icon::Battery) => 5,
            Some(Icon::Moon | Icon::Live(_)) | None => 0,
        };
        for _ in 0..index * 64 {
            icon = &icon[1 + icon[0] as usize..];
        }
        let width: usize = screen
            .title
            .chars()
            .take(64)
            .map(|c| glyph(c)[0] as usize)
            .sum();
        Self {
            screen,
            line: Line {
                bytes: [0; STRIDE],
                y: 0,
            },
            icon,
            inks: match edition {
                Edition::BlackYellow => [PAPER, BLACK, 2, 3],
                Edition::RedWhite => [PAPER, BLACK, 3, 2],
            },
            title_scale: if width <= 100 { 2 } else { 1 },
        }
    }

    pub fn row(&mut self, y: usize) -> &[u8; STRIDE] {
        let line = &mut self.line;
        let s = self.screen;
        line.y = y;
        line.bytes.fill(0);
        let Some(icon) = s.icon else {
            if !s.title.is_empty() && (63..65).contains(&y) {
                line.bytes.fill(0x55);
            }
            return &line.bytes;
        };
        if let Icon::Live(activity) = icon {
            line.live(s, activity, self.inks[2]);
            return &line.bytes;
        }
        let accent = self.inks[if icon == Icon::Battery { 3 } else { 2 }];
        match y {
            0..20 => {
                line.bytes.fill(0x55);
                if (6..14).contains(&y) {
                    line.fill(8, 8, accent);
                }
                line.text(22, 3, s.header, 1, PAPER);
            }
            20..94 => {
                if (25..89).contains(&y) {
                    let n = 1 + self.icon[0] as usize;
                    let mut x = 8;
                    for &run in &self.icon[1..n] {
                        let len = (run & 63) as usize + 1;
                        line.fill(x, len, self.inks[(run >> 6) as usize]);
                        x += len;
                    }
                    self.icon = &self.icon[n..];
                }
                line.text(
                    90,
                    33 + (2 - self.title_scale) * 8,
                    s.title,
                    self.title_scale,
                    BLACK,
                );
                line.text(91, 66, s.detail, 1, BLACK);
            }
            94..96 => line.fill(8, 280, BLACK),
            _ if !s.footer.is_empty() => line.text(8, 104, s.footer, 1, BLACK),
            _ => {
                line.meter(8, "BAT", s.battery, accent);
                line.meter(154, "USED", s.used, BLACK);
                if (100..123).contains(&y) {
                    line.fill(148, 1, BLACK);
                }
            }
        }
        &line.bytes
    }
}
