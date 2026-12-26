use super::*;
use alloc::collections::BTreeMap;

#[derive(Default)]
struct Encoded {
    last: u32,
    df: u32,
    postings: Vec<u8>,
    positions: Vec<u8>,
}

/// Host-side builder for a single segment. Append records in bundle document order.
#[derive(Default)]
pub struct Builder {
    lists: BTreeMap<String, Encoded>,
    docs: u32,
    total: u64,
}

fn put(out: &mut Vec<u8>, mut n: u32) {
    while n >= 128 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

impl Builder {
    pub fn record(&mut self, record: &omnipotent_format::Record<'_>) -> Result<u32> {
        let title = record.title().map_err(|_| Error::Invalid)?;
        let fields = record
            .nodes()
            .iter()
            .map(|n| n.text(record).map_err(|_| Error::Invalid))
            .collect::<Result<Vec<_>>>()?;
        self.add(title, fields)
    }

    pub fn add<'a>(
        &mut self,
        title: &'a str,
        fields: impl IntoIterator<Item = &'a str>,
    ) -> Result<u32> {
        let id = self.docs;
        let mut terms = BTreeMap::<String, Vec<u32>>::new();
        let mut pos = 0u32;
        let mut len = 0u32;
        for field in core::iter::once(title).chain(fields) {
            // A phrase may not bridge the title and body, or two unrelated nodes.
            pos = pos.checked_add(1).ok_or(Error::Budget)?;
            for term in tokens(field) {
                pos = pos.checked_add(1).ok_or(Error::Budget)?;
                terms
                    .entry(normalize(term).collect())
                    .or_default()
                    .push(pos);
                len += 1;
            }
        }
        if !title.trim().is_empty() {
            terms.entry(title_key(title).collect()).or_default().push(1);
        }
        self.docs = id.checked_add(1).ok_or(Error::Budget)?;
        self.total += u64::from(len);
        for (term, positions) in terms {
            let list = self.lists.entry(term).or_default();
            let start = list.positions.len();
            let mut last = 0;
            for &p in &positions {
                put(&mut list.positions, p - last);
                last = p;
            }
            put(&mut list.postings, id - list.last);
            put(&mut list.postings, positions.len() as u32);
            put(&mut list.postings, len.max(1));
            put(
                &mut list.postings,
                (list.positions.len() - start)
                    .try_into()
                    .map_err(|_| Error::Budget)?,
            );
            list.last = id;
            list.df += 1;
        }
        Ok(id)
    }

    /// Flush at document boundaries. Limits are in tokens and records, not
    /// bytes: peak memory includes one additional record and its term map.
    /// Each emitted segment uses local IDs starting at zero. The caller keeps
    /// the provided base ID for mapping hits back into the original bundle.
    pub fn blocks<I, F>(records: I, max_docs: u32, max_tokens: u64, mut emit: F) -> Result<()>
    where
        I: IntoIterator<Item = Result<Vec<u8>>>,
        F: FnMut(u32, Self) -> Result<()>,
    {
        if max_docs == 0 || max_tokens == 0 {
            return Err(Error::Budget);
        }
        let mut base = 0u32;
        let mut block = Self::default();
        for record in records {
            let bytes = record?;
            block.record(&omnipotent_format::Record::parse(&bytes).map_err(|_| Error::Invalid)?)?;
            if block.docs >= max_docs || block.total >= max_tokens {
                let next = base.checked_add(block.docs).ok_or(Error::Budget)?;
                emit(base, core::mem::take(&mut block))?;
                base = next;
            }
        }
        if block.docs != 0 {
            base.checked_add(block.docs).ok_or(Error::Budget)?;
            emit(base, block)?;
        }
        Ok(())
    }

    pub fn finish(self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.write_to(|chunk| {
            bytes.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(bytes)
    }

    /// Stream the four sections in wire order without constructing a second
    /// full copy. A failed sink must discard the unfinished segment.
    pub fn write_to(self, mut write: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let terms = u32::try_from(self.lists.len()).map_err(|_| Error::Budget)?;
        let mut key = HEADER as u64 + (u64::from(terms) + 1) * ENTRY as u64;
        let mut post = key + self.lists.keys().map(|s| s.len() as u64).sum::<u64>();
        let mut pos = post
            + self
                .lists
                .values()
                .map(|l| l.postings.len() as u64)
                .sum::<u64>();
        write(MAGIC)?;
        write(&self.docs.to_le_bytes())?;
        write(&terms.to_le_bytes())?;
        write(&self.total.to_le_bytes())?;
        let sentinel = Encoded::default();
        for (word, list) in self
            .lists
            .iter()
            .map(|(s, l)| (s.as_str(), l))
            .chain(core::iter::once(("", &sentinel)))
        {
            write(&key.to_le_bytes())?;
            write(&post.to_le_bytes())?;
            write(&pos.to_le_bytes())?;
            write(&list.df.to_le_bytes())?;
            key += word.len() as u64;
            post += list.postings.len() as u64;
            pos += list.positions.len() as u64;
        }
        for term in self.lists.keys() {
            write(term.as_bytes())?;
        }
        for list in self.lists.values() {
            write(&list.postings)?;
        }
        for list in self.lists.into_values() {
            write(&list.positions)?;
        }
        Ok(())
    }
}
