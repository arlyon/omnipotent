//! The live library's 180/116 readout and signal, drawn directly into a scanline.
use super::{BLACK, Line, PAPER, Screen};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Starting,
    Ready,
    Transfer,
    Installed,
    Interrupted,
    Search,
    Reading,
    Unavailable,
}

struct Strike(&'static [u8]);
const LABEL: Strike = Strike(include_bytes!("../allo-14.bin"));
const BODY: Strike = Strike(include_bytes!("../allo-16.bin"));
const HEADING: Strike = Strike(include_bytes!("../allo-20.bin"));
const VALUE: Strike = Strike(include_bytes!("../allo-28.bin"));

fn word(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

impl Strike {
    // Advance and pair adjustments are in 26.6 pixels. Round only at blit time.
    fn kern(&self, key: [u8; 2]) -> i32 {
        let pairs = &self.0[word(&self.0[190..]) as usize..];
        let (mut start, mut end) = (0, pairs.len() / 4);
        while start < end {
            let mid = (start + end) / 2;
            let p = &pairs[mid * 4..];
            match [p[0], p[1]].cmp(&key) {
                core::cmp::Ordering::Less => start = mid + 1,
                core::cmp::Ordering::Greater => end = mid,
                core::cmp::Ordering::Equal => return word(&p[2..]) as i16 as i32,
            }
        }
        0
    }

    fn run(&self, text: &str) -> impl Iterator<Item = (i32, i32, &'static [u8])> {
        let mut pen = 0;
        let mut last = 0;
        text.chars().map(move |c| {
            let index = match c {
                ' '..='~' => c as u8,
                _ => b'?',
            } - 32;
            let offset = word(&self.0[usize::from(index) * 2..]);
            let glyph = &self.0[usize::from(offset)..];
            let origin = pen + self.kern([last, index]);
            pen = origin + i32::from(word(glyph));
            last = index;
            ((origin + 32) / 64, (pen + 32) / 64, glyph)
        })
    }
}

impl Line {
    fn type_line(&mut self, font: &Strike, baseline: usize, text: &str) {
        if self.y + 32 < baseline || self.y > baseline + 10 {
            return;
        }
        // Reserve whole glyphs for the ellipsis, rather than overwriting
        // the bottom of the last character on the baseline scanlines.
        let truncated = font.run(text).any(|(_, end, _)| end > 156);
        if truncated && (self.y == baseline || self.y + 1 == baseline) {
            for x in [158, 162, 166] {
                self.fill(x, 2, BLACK);
            }
        }
        for (origin, end, glyph) in font.run(text) {
            if truncated && end > 144 {
                break;
            }
            let row = self.y as i32 - baseline as i32 + i32::from(glyph[3] as i8);
            if !(0..i32::from(glyph[4])).contains(&row) {
                continue;
            }
            let x = 12 + origin + i32::from(glyph[2] as i8);
            let stride = usize::from(glyph[5]);
            let bytes = &glyph[6 + row as usize * stride..][..stride];
            for bit in 0..stride * 8 {
                if bytes[bit / 8] & (128 >> (bit % 8)) != 0 {
                    self.fill((x + bit as i32) as usize, 1, BLACK);
                }
            }
        }
    }

    fn circle(&mut self, y: usize, r: usize, ink: u8) {
        let dy = self.y.abs_diff(y);
        if dy <= r {
            let half = (r * r - dy * dy).isqrt();
            self.fill(238 - half, half * 2 + 1, ink);
        }
    }

    pub(super) fn live(&mut self, s: &Screen<'_>, activity: Activity, accent: u8) {
        use Activity::*;
        let y = self.y;
        self.fill(180, 116, BLACK);
        self.type_line(&LABEL, 20, s.header);
        let title = if matches!(activity, Transfer | Search | Starting)
            && VALUE.run(s.title).all(|(_, end, _)| end <= 156)
        {
            &VALUE
        } else {
            &HEADING
        };
        self.type_line(title, 64, s.title);
        self.type_line(&BODY, 92, s.detail);
        self.type_line(&LABEL, 116, s.footer);
        match activity {
            Ready => {
                for (x, top, w, ink) in [
                    (202, 35, 17, PAPER),
                    (224, 27, 20, accent),
                    (249, 42, 18, PAPER),
                ] {
                    if (top..95).contains(&y) {
                        self.fill(x, w, ink);
                        if (top + 7..top + 10).contains(&y) || (86..88).contains(&y) {
                            self.fill(x + 3, w - 6, BLACK);
                        }
                    }
                }
                if (99..102).contains(&y) {
                    self.fill(197, 77, PAPER);
                }
            }
            Starting => {
                self.circle(67, 33, accent);
                self.circle(67, 27, BLACK);
                if y < 60 {
                    self.fill(226, 24, BLACK);
                }
                if (22..65).contains(&y) {
                    self.fill(235, 7, PAPER);
                }
            }
            Transfer => {
                if (20..108).contains(&y) {
                    self.fill(213, 50, PAPER);
                    if (23..105).contains(&y) {
                        self.fill(216, 44, BLACK);
                        if let Some(n @ 0..=100) = s.used {
                            if (102 - usize::from(n) * 76 / 100..102).contains(&y) {
                                self.fill(219, 38, accent);
                            }
                        }
                    }
                }
            }
            Installed => {
                self.circle(64, 39, accent);
                if (61..86).contains(&y) {
                    self.fill(212 + y - 61, 8, BLACK);
                }
                if (44..86).contains(&y) {
                    self.fill(229 + 85 - y, 8, BLACK);
                }
            }
            Interrupted | Unavailable => {
                self.circle(64, 38, accent);
                if (38..71).contains(&y) || (80..88).contains(&y) {
                    self.fill(234, 9, BLACK);
                }
            }
            Search => {
                if (70..102).contains(&y) {
                    self.fill(244 + y - 70, 8, PAPER);
                }
                if (24..=82).contains(&y) {
                    let dy = y.abs_diff(53);
                    let half = (29 - dy) * (29 + dy);
                    let w = half.isqrt();
                    self.fill(228 - w, 2 * w + 1, accent);
                    if dy <= 23 {
                        let w = (529 - dy * dy).isqrt();
                        self.fill(228 - w, 2 * w + 1, BLACK);
                    }
                }
            }
            Reading => {
                if (36..96).contains(&y) {
                    let inset = if y < 44 { (44 - y) * 4 } else { 0 };
                    self.fill(198, 38 - inset, PAPER);
                    self.fill(240 + inset, 38 - inset, PAPER);
                    if y < 66 {
                        self.fill(257, 11, accent);
                    }
                    if matches!(y, 54 | 62 | 70 | 78) {
                        self.fill(205, 24, BLACK);
                    }
                }
            }
        }
    }
}
