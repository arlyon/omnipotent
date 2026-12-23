//! Paginated OMNIGEO1 queries. Only the current page and bounded DFS path are resident.
use crate::{Error, read_at};
use embedded_io_async::{Read, Seek, SeekFrom};
use omnipotent_format::geo::{Bounds, CAPACITY, FAN, HEADER, MAGIC, PAGE, Point};

const EARTH: f64 = 6_371_008.8;

pub fn metres(a: Point, b: Point) -> f64 {
    let (x, y) = (a.lat().to_radians(), b.lat().to_radians());
    let d = (a.lon() - b.lon()).abs();
    let half = libm::sin((x - y) * 0.5);
    let mut h = half * half;
    if a.lat().abs() < 90. && b.lat().abs() < 90. {
        let s = libm::sin(d.min(360. - d).to_radians() * 0.5);
        h += libm::cos(x) * libm::cos(y) * s * s;
    }
    2. * EARTH * libm::asin(libm::sqrt(h.min(1.)))
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub document: u32,
    pub point: Point,
    pub distance: f64,
}

pub struct Spatial<R> {
    file: R,
    count: u32,
    // u32::MAX points fit in four levels (341 * 256^3).
    offsets: [u64; 4],
    depth: usize,
}

impl<R: Read + Seek> Spatial<R> {
    pub async fn open(mut file: R, generation: &[u8; 32]) -> Result<Self, Error> {
        let mut header = [0; HEADER];
        read_at(&mut file, 0, &mut header).await?;
        if &header[..8] != MAGIC || &header[8..40] != generation || header[40] != 1 {
            return Err(Error::Incompatible);
        }
        let count = u32::from_le_bytes(header[41..].try_into().unwrap());
        let mut offsets = [0; 4];
        let mut depth = 0;
        let mut end = HEADER as u64;
        let mut pages = count.div_ceil(CAPACITY);
        loop {
            offsets[depth] = end;
            end += u64::from(pages) * PAGE as u64;
            if pages <= 1 {
                break;
            }
            depth += 1;
            pages = pages.div_ceil(FAN);
        }
        if file.seek(SeekFrom::End(0)).await.map_err(|_| Error::Io)? != end {
            return Err(Error::Invalid);
        }
        Ok(Self {
            file,
            count,
            offsets,
            depth,
        })
    }

    pub async fn viewport(
        &mut self,
        area: Bounds,
        mut visit: impl FnMut(u32, Point),
    ) -> Result<(), Error> {
        self.scan(area, |id, point, _| visit(id, point)).await
    }

    async fn scan(
        &mut self,
        mut area: Bounds,
        mut visit: impl FnMut(u32, Point, &mut Bounds),
    ) -> Result<(), Error> {
        if self.count == 0 {
            return Ok(());
        }
        let mut stack = [(0u32, 0usize); 4];
        let mut level = self.depth;
        let mut page = [0; PAGE];
        loop {
            let (id, start) = stack[level];
            let pos = self.offsets[level] + u64::from(id) * PAGE as u64;
            read_at(&mut self.file, pos, &mut page).await?;
            if level == 0 {
                let len = CAPACITY.min(self.count - id * CAPACITY) as usize;
                for row in page.as_chunks::<12>().0.iter().take(len) {
                    let point = Point::from_bytes(&row[..8]).ok_or(Error::Invalid)?;
                    if area.contains(point) {
                        visit(
                            u32::from_le_bytes(row[8..].try_into().map_err(|_| Error::Invalid)?),
                            point,
                            &mut area,
                        );
                    }
                }
            } else {
                let children =
                    ((self.offsets[level] - self.offsets[level - 1]) / PAGE as u64) as u32;
                let len = FAN.min(children - id * FAN) as usize;
                let mut child = None;
                for (i, row) in page
                    .as_chunks::<16>()
                    .0
                    .iter()
                    .enumerate()
                    .take(len)
                    .skip(start)
                {
                    let b = Bounds::from_bytes(row).ok_or(Error::Invalid)?;
                    if area.intersects(b) {
                        child = Some(i);
                        break;
                    }
                }
                if let Some(i) = child {
                    stack[level].1 = i + 1;
                    level -= 1;
                    stack[level] = (id * FAN + i as u32, 0);
                    continue;
                }
            }
            if level == self.depth {
                return Ok(());
            }
            level += 1;
        }
    }

    pub async fn nearest<const K: usize>(
        &mut self,
        center: Point,
        radius: f64,
    ) -> Result<heapless::Vec<Hit, K>, Error> {
        if K == 0 || !radius.is_finite() || radius < 0. {
            return Err(Error::Invalid);
        }
        let envelope = |radius: f64| {
            let delta = (radius / EARTH).to_degrees().min(180.) + 0.0000002;
            let (south, north) = (
                (center.lat() - delta).max(-90.),
                (center.lat() + delta).min(90.),
            );
            let (west, east) = if south <= -90. || north >= 90. {
                (-180., 180.)
            } else {
                let span = libm::asin(
                    (libm::sin(delta.to_radians()) / libm::cos(center.lat().to_radians())).min(1.),
                )
                .to_degrees();
                let wrap = |x: f64| (x + 540.) % 360. - 180.;
                (wrap(center.lon() - span), wrap(center.lon() + span))
            };
            Bounds::new(west, south, east, north)
        };
        let mut hits = heapless::Vec::<Hit, K>::new();
        self.scan(
            envelope(radius).ok_or(Error::Invalid)?,
            |document, point, area| {
                let distance = metres(center, point);
                if distance > radius {
                    return;
                }
                let i = hits.partition_point(|h| (h.distance, h.document) < (distance, document));
                if i < K {
                    if hits.is_full() {
                        hits.pop();
                    }
                    hits.insert(
                        i,
                        Hit {
                            document,
                            point,
                            distance,
                        },
                    )
                    .expect("i < K and a slot was reserved");
                    // The remaining search area can only shrink as closer hits arrive.
                    if hits.is_full()
                        && let Some(next) = envelope(hits[K - 1].distance)
                    {
                        *area = next;
                    }
                }
            },
        )
        .await?;
        Ok(hits)
    }
}
