//! Homepage-only PNGs. Run `ALLO_FONT=... mise run ink-assets` from the repo root.
//! The type lab's FreeType/HarfBuzz helper provides masks for individual runs.
//! Layout, illustration, palette and PNG encoding are all handled here in Rust.
use omnipotent_display::{HEIGHT, WIDTH};
use std::{env, f64::consts::PI, fs, process::Command};

const PAPER: u8 = 0;
const INK: u8 = 1;
const ACCENT: u8 = 2;
const SPLIT: usize = 180;
const LABEL: (usize, usize, usize) = (14, 550, 100);
const BODY: (usize, usize, usize) = (16, 450, 8);
const VALUE: (usize, usize, usize) = (40, 600, 32);

struct Frame(Vec<u8>);

impl Frame {
    fn new(paper: u8, ink: u8) -> Self {
        let mut frame = Self(vec![paper; WIDTH * HEIGHT]);
        frame.rect(SPLIT, 0, WIDTH - SPLIT, HEIGHT, ink);
        frame
    }

    fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u8) {
        assert!(x + w <= WIDTH && y + h <= HEIGHT);
        for row in y..y + h {
            let start = row * WIDTH + x;
            self.0[start..start + w].fill(color);
        }
    }

    fn disc(&mut self, x: usize, y: usize, radius: usize, color: u8) {
        for row in y - radius..=y + radius {
            let dx = (radius * radius - row.abs_diff(y).pow(2)).isqrt();
            self.rect(x - dx, row, 2 * dx + 1, 1, color);
        }
    }

    fn text(
        &mut self,
        x: usize,
        baseline: usize,
        value: &str,
        (px, weight, round): (usize, usize, usize),
        ink: u8,
    ) {
        let end = if x < SPLIT { SPLIT } else { WIDTH };
        self.run(x..end, baseline, value, (px, weight, round), ink);
    }

    fn run(
        &mut self,
        columns: std::ops::Range<usize>,
        baseline: usize,
        value: &str,
        (px, weight, round): (usize, usize, usize),
        ink: u8,
    ) {
        let mask = Command::new("target/screens/strike")
            .arg(env::var_os("ALLO_FONT").expect("set ALLO_FONT to AlloVariable.woff2"))
            .arg(value)
            .args([px, weight, round].map(|n| n.to_string()))
            .output()
            .expect("build the strike helper with mise run ink-assets");
        assert!(mask.status.success(), "could not rasterize {value:?}");
        assert_eq!(mask.stdout.len(), WIDTH * 64);
        for (i, &v) in mask.stdout.iter().enumerate() {
            if v != 0 {
                let col = columns.start + i % WIDTH;
                assert!(col < columns.end, "{value} overflows");
                self.rect(col, baseline + i / WIDTH - 48, 1, 1, ink);
            }
        }
    }
}

fn daylight() -> Frame {
    let mut f = Frame::new(PAPER, INK);
    f.text(12, 20, "Daylight", LABEL, INK);
    f.text(126, 20, "21 Jun", LABEL, INK);
    f.text(10, 64, "14h 31m", VALUE, INK);
    f.text(12, 92, "Kyoto  /  16:30", BODY, INK);
    f.text(12, 116, "Rise 04:43   Set 19:14", LABEL, INK);
    let rise = 4 * 60 + 43;
    let set = 19 * 60 + 14;
    let position = |min: usize| {
        let t = (min - rise) as f64 / (set - rise) as f64;
        (
            192 + (91. * t).round() as usize,
            92 - (56. * (PI * t).sin()).round() as usize,
        )
    };
    f.rect(192, 92, 92, 1, PAPER);
    for min in rise..=set {
        let (x, y) = position(min);
        f.rect(x, y, 1, 2, PAPER);
    }
    for hour in [6, 9, 12, 15, 18] {
        let (x, y) = position(hour * 60);
        f.rect(x, y - 3, 1, 6, PAPER);
    }
    for x in [192, 283] {
        f.disc(x, 92, 3, PAPER);
    }
    let (x, y) = position(16 * 60 + 30);
    for v in (y..92).step_by(4) {
        f.rect(x, v, 1, 2, PAPER);
    }
    f.disc(x, y, 10, INK);
    f.disc(x, y, 9, PAPER);
    f.disc(x, y, 8, ACCENT);
    f
}

fn asleep() -> Frame {
    let mut f = Frame::new(INK, PAPER);
    f.text(12, 20, "Library", LABEL, PAPER);
    f.text(122, 20, "Offline", LABEL, PAPER);
    f.text(10, 64, "Asleep", (28, 600, 0), PAPER);
    f.text(12, 92, "Radios off", BODY, PAPER);
    f.text(12, 116, "Press to wake", LABEL, PAPER);
    f.disc(238, 64, 37, ACCENT);
    f.disc(253, 51, 32, PAPER);
    f
}

fn library() -> Frame {
    let mut f = Frame::new(PAPER, INK);
    f.text(12, 20, "Library", LABEL, INK);
    f.text(12, 92, "Local copies", BODY, INK);
    f.text(12, 116, "On this device", LABEL, INK);
    for (x, top, w, ink) in [
        (202, 35, 17, PAPER),
        (224, 27, 20, ACCENT),
        (249, 42, 18, PAPER),
    ] {
        f.rect(x, top, w, 95 - top, ink);
        f.rect(x + 3, top + 7, w - 6, 3, INK);
        f.rect(x + 3, 86, w - 6, 2, INK);
    }
    f.rect(197, 99, 77, 3, PAPER);
    f
}

fn storage() -> Frame {
    let mut f = Frame::new(PAPER, INK);
    f.text(12, 20, "Storage", LABEL, INK);
    f.text(12, 92, "microSD card", BODY, INK);
    f.text(12, 116, "Capacity", LABEL, INK);
    f.rect(209, 25, 58, 78, PAPER);
    for i in 0..15 {
        f.rect(209, 25 + i, 15 - i, 1, INK);
    }
    for x in (228..263).step_by(7) {
        f.rect(x, 30, 4, 12, INK);
    }
    f.rect(213, 49, 50, 50, ACCENT);
    f.text(222, 82, "GB", (20, 600, 0), INK);
    f
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The last row holds ten 28×48 cells for the two variable readings.
    // Keep this order in sync with js/preview-ink.mjs.
    let mut digits = Frame::new(PAPER, PAPER);
    for n in 0..10 {
        let x = n * 28;
        digits.run(x..x + 26, 40, &n.to_string(), VALUE, INK);
    }
    let mut pixels = Vec::new();
    for frame in [daylight(), asleep(), library(), storage(), digits] {
        pixels.extend(frame.0);
    }
    for (edition, accent) in [("yellow", [248, 210, 0]), ("red", [196, 29, 34])] {
        let file = fs::File::create(format!("assets/images/panel-{edition}.png"))?;
        let mut png = png::Encoder::new(file, WIDTH as u32, (5 * HEIGHT) as u32);
        png.set_color(png::ColorType::Indexed);
        png.set_palette([[245, 243, 233], [25, 25, 24], accent].concat());
        let mut writer = png.write_header()?;
        writer.write_image_data(&pixels)?;
        writer.finish()?;
    }
    Ok(())
}
