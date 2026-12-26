use super::*;
use core::{cmp::Ordering, ops::Range};

/// Fill exactly `out.len()` bytes relative to the start of this immutable section.
/// The caller controls block caching, physical addresses and all actual I/O.
pub trait ReadAt {
    fn read(&self, offset: u64, out: &mut [u8]) -> Result<()>;
}

#[derive(Clone, Copy)]
enum Source<'a> {
    Mapped(&'a [u8]),
    Paged(&'a dyn ReadAt),
}
impl Source<'_> {
    fn read(self, offset: u64, out: &mut [u8]) -> Result<()> {
        match self {
            Self::Mapped(data) => {
                let at = usize::try_from(offset).map_err(|_| Error::Invalid)?;
                out.copy_from_slice(
                    data.get(at..)
                        .and_then(|d| d.get(..out.len()))
                        .ok_or(Error::Invalid)?,
                );
                Ok(())
            }
            Self::Paged(reader) => reader.read(offset, out),
        }
    }
    fn entry(self, n: u32) -> Result<Entry> {
        let mut bytes = [0; ENTRY];
        self.read(HEADER as u64 + u64::from(n) * ENTRY as u64, &mut bytes)?;
        Ok(Entry {
            key: u64::from_le_bytes(bytes[..8].try_into().unwrap()),
            post: u64::from_le_bytes(bytes[8..16].try_into().unwrap()),
            pos: u64::from_le_bytes(bytes[16..24].try_into().unwrap()),
            df: u32::from_le_bytes(bytes[24..].try_into().unwrap()),
        })
    }
}

#[derive(Clone, Copy)]
struct Entry {
    key: u64,
    post: u64,
    pos: u64,
    df: u32,
}

/// OMNILEX1: fixed header, sorted directory with sentinel, then keys, gap-coded
/// posting lists and position lists. Offsets stay 64-bit even on a 32-bit device.
#[derive(Clone, Copy)]
pub struct Segment<'a> {
    source: Source<'a>,
    docs: u32,
    terms: u32,
    total: u64,
    start: Entry,
    end: u64,
}
#[derive(Default)]
struct List {
    postings: Range<u64>,
    positions: Range<u64>,
    df: u32,
}

impl<'a> Segment<'a> {
    pub fn documents(&self) -> u32 {
        self.docs
    }
    pub fn open(data: &'a [u8]) -> Result<Self> {
        Self::mount(Source::Mapped(data), data.len() as u64)
    }
    pub fn paged(reader: &'a dyn ReadAt, bytes: u64) -> Result<Self> {
        Self::mount(Source::Paged(reader), bytes)
    }
    fn mount(source: Source<'a>, bytes: u64) -> Result<Self> {
        if bytes < (HEADER + ENTRY) as u64 {
            return Err(Error::Invalid);
        }
        let mut header = [0; HEADER];
        source.read(0, &mut header)?;
        if !header.starts_with(MAGIC) {
            return Err(Error::Incompatible);
        }
        let docs = u32::from_le_bytes(header[8..12].try_into().unwrap());
        let terms = u32::from_le_bytes(header[12..16].try_into().unwrap());
        let total = u64::from_le_bytes(header[16..].try_into().unwrap());
        let directory = HEADER as u64 + (u64::from(terms) + 1) * ENTRY as u64;
        if directory > bytes || total > u64::from(docs) * u64::from(u32::MAX) {
            return Err(Error::Invalid);
        }
        let start = source.entry(0)?;
        let end = source.entry(terms)?;
        if start.key != directory
            || start.key > start.post
            || start.post > start.pos
            || start.pos > bytes
            || end.key != start.post
            || end.post != start.pos
            || end.pos != bytes
            || end.df != 0
        {
            return Err(Error::Invalid);
        }
        Ok(Self {
            source,
            docs,
            terms,
            total,
            start,
            end: bytes,
        })
    }
    fn lookup(&self, key: &str) -> Result<List> {
        let (mut lo, mut hi) = (0, self.terms);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let a = self.source.entry(mid)?;
            let b = self.source.entry(mid + 1)?;
            if a.key < self.start.key || a.key >= b.key || b.key > self.start.post {
                return Err(Error::Invalid);
            }
            let mut buf = [0; 128];
            let mut offset = a.key;
            let mut term = key.as_bytes();
            let order = loop {
                let n = (b.key - offset)
                    .min(buf.len() as u64)
                    .min(term.len() as u64) as usize;
                if n == 0 {
                    break (b.key - offset).cmp(&(term.len() as u64));
                }
                self.source.read(offset, &mut buf[..n])?;
                let cmp = buf[..n].cmp(&term[..n]);
                if cmp != Ordering::Equal {
                    break cmp;
                }
                offset += n as u64;
                term = &term[n..];
            };
            match order {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    if a.df == 0
                        || a.df > self.docs
                        || a.post < self.start.post
                        || a.post >= b.post
                        || b.post > self.start.pos
                        || a.pos < self.start.pos
                        || a.pos >= b.pos
                        || b.pos > self.end
                    {
                        return Err(Error::Invalid);
                    }
                    return Ok(List {
                        postings: a.post..b.post,
                        positions: a.pos..b.pos,
                        df: a.df,
                    });
                }
            }
        }
        Ok(List::default())
    }
}

/// Independent sequential decoder. A window never crosses the end of a list.
#[derive(Default)]
pub(super) struct Stream {
    pub range: Range<u64>,
    buffered: usize,
    next: usize,
}
impl Stream {
    pub fn new(range: Range<u64>) -> Self {
        Self {
            range,
            ..Self::default()
        }
    }
    pub fn empty(&self) -> bool {
        self.next == self.buffered && self.range.is_empty()
    }
    pub fn varint(&mut self, segment: &Segment<'_>, buf: &mut [u8]) -> Result<u32> {
        let mut value = 0;
        for shift in (0..=28).step_by(7) {
            let b = match segment.source {
                Source::Mapped(bytes) => {
                    if self.range.is_empty() {
                        return Err(Error::Invalid);
                    }
                    let byte = bytes[self.range.start as usize];
                    self.range.start += 1;
                    byte
                }
                Source::Paged(reader) => {
                    if self.next == self.buffered {
                        if self.range.is_empty() {
                            return Err(Error::Invalid);
                        }
                        let n = (self.range.end - self.range.start).min(buf.len() as u64) as usize;
                        if n == 0 {
                            return Err(Error::Budget);
                        }
                        reader.read(self.range.start, &mut buf[..n])?;
                        self.range.start += n as u64;
                        self.buffered = n;
                        self.next = 0;
                    }
                    let byte = buf[self.next];
                    self.next += 1;
                    byte
                }
            };
            if shift == 28 && b > 15 {
                return Err(Error::Invalid);
            }
            value |= u32::from(b & 127) << shift;
            if b < 128 {
                return Ok(value);
            }
        }
        Err(Error::Invalid)
    }
}

pub(super) struct Posting<'a> {
    buf: &'a mut [u8],
    stream: Stream,
    remaining: u32,
    end: u64,
    pub doc: Option<u32>,
    tf: u32,
    len: u32,
    pub positions: Range<u64>,
}
impl Posting<'_> {
    fn advance(&mut self, segment: &Segment<'_>) -> Result<()> {
        if self.remaining == 0 {
            if !self.stream.empty() || self.positions.end != self.end {
                return Err(Error::Invalid);
            }
            self.doc = None;
            return Ok(());
        }
        let gap = self.stream.varint(segment, self.buf)?;
        let id = self
            .doc
            .map_or(Some(gap), |old| old.checked_add(gap))
            .filter(|&d| d < segment.docs && Some(d) != self.doc)
            .ok_or(Error::Invalid)?;
        self.doc = Some(id);
        self.tf = self.stream.varint(segment, self.buf)?;
        self.len = self.stream.varint(segment, self.buf)?;
        let size = self.stream.varint(segment, self.buf)?;
        let start = self.positions.end;
        if self.tf == 0
            || self.tf > self.len
            || size < self.tf
            || u64::from(size) > self.end - start
        {
            return Err(Error::Invalid);
        }
        self.positions = start..start + u64::from(size);
        self.remaining -= 1;
        Ok(())
    }
}

/// The slot is local to this immutable search snapshot, never a durable key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Document {
    pub slot: usize,
    pub id: u32,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub document: Document,
    pub score: f64,
}

pub fn retain<const K: usize>(top: &mut heapless::Vec<Hit, K>, hit: Hit) {
    let at = top.partition_point(|h| {
        h.score > hit.score || (h.score == hit.score && h.document < hit.document)
    });
    if at < K {
        if top.is_full() {
            top.pop();
        }
        top.insert(at, hit).expect("space reserved");
    }
}

pub fn search<const K: usize>(
    segments: &[Segment<'_>],
    query: &Query,
) -> Result<heapless::Vec<Hit, K>> {
    ranked(segments, query, |_| {})
}

pub fn ranked<const K: usize>(
    segments: &[Segment<'_>],
    query: &Query,
    matched: impl FnMut(Document),
) -> Result<heapless::Vec<Hit, K>> {
    search_in(segments, query, &mut [0; MAX_TERMS * 64], matched)
}

/// For paged segments, split caller-provided bytes equally across distinct terms.
/// A single byte per term suffices. Larger windows reduce refills, not recall.
/// Mappings are consumed directly and require no posting buffer.
pub fn search_in<const K: usize>(
    segments: &[Segment<'_>],
    query: &Query,
    arena: &mut [u8],
    mut matched: impl FnMut(Document),
) -> Result<heapless::Vec<Hit, K>> {
    let n = query.terms().len();
    if n == 0 {
        return Err(Error::Invalid);
    }
    let stride = arena.len() / n;
    if stride == 0
        && segments
            .iter()
            .any(|s| matches!(s.source, Source::Paged(_)))
    {
        return Err(Error::Budget);
    }
    let mut total = 0u64;
    let mut docs = 0u64;
    let mut df = [0u64; MAX_TERMS];
    for segment in segments {
        total = total.checked_add(segment.total).ok_or(Error::Budget)?;
        docs = docs
            .checked_add(u64::from(segment.docs))
            .ok_or(Error::Budget)?;
        for (i, term) in query.terms().enumerate() {
            df[i] += u64::from(segment.lookup(term)?.df);
        }
    }
    let avg = (total as f64 / docs.max(1) as f64).max(f64::EPSILON);
    let mut idf = [0.; MAX_TERMS];
    for i in 0..n {
        idf[i] = libm::log1p(((docs - df[i]) as f64 + 0.5) / (df[i] as f64 + 0.5));
    }
    let mut top = heapless::Vec::new();
    for (slot, segment) in segments.iter().enumerate() {
        let mut cursors = heapless::Vec::<_, MAX_TERMS>::new();
        let mut free = &mut *arena;
        let mut present = 0u32;
        for (i, term) in query.terms().enumerate() {
            let list = segment.lookup(term)?;
            if list.df > 0 {
                present |= 1 << i;
            }
            let (buf, tail) = free.split_at_mut(stride);
            free = tail;
            let cursor = Posting {
                buf,
                stream: Stream::new(list.postings),
                remaining: list.df,
                end: list.positions.end,
                doc: None,
                tf: 0,
                len: 0,
                positions: list.positions.start..list.positions.start,
            };
            cursors.push(cursor).map_err(|_| Error::Budget)?;
        }
        if !query.possible(present)? {
            continue;
        }
        for cursor in &mut cursors {
            cursor.advance(segment)?;
        }
        while let Some(id) = cursors.iter().filter_map(|c| c.doc).min() {
            let mask = query.evaluate(segment, &cursors, id)?;
            let mut score = 0.;
            for (i, c) in cursors.iter_mut().enumerate() {
                if c.doc != Some(id) {
                    continue;
                }
                if mask & (1 << i) != 0 {
                    let tf = f64::from(c.tf);
                    score +=
                        idf[i] * tf * 2.2 / (tf + 1.2 * (0.25 + 0.75 * f64::from(c.len) / avg));
                }
                c.advance(segment)?;
            }
            if mask != 0 {
                let document = Document { slot, id };
                matched(document);
                retain(&mut top, Hit { document, score });
            }
        }
    }
    Ok(top)
}
