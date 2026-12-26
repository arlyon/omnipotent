//! Random-access host reader for grouped OMNIBIN files. Mounting and span
//! lookups do not require a decoder or reading the article arena.
use crate::hybrid::Codec;
use anyhow::{Result, ensure};
use omnipotent_format::{
    DocumentId, Record,
    package::{MAX_ARTICLE_BYTES, PassageRef},
    v3::{self, Layout},
};
use std::io::{Read, Seek, SeekFrom};

pub struct Reader<R> {
    file: R,
    pub layout: Layout,
    decoder: Option<Codec>,
}
impl<R: Read + Seek> Reader<R> {
    pub fn open(mut file: R) -> Result<Self> {
        let len = file.seek(SeekFrom::End(0))?;
        file.rewind()?;
        let mut prefix = [0; v3::DIRECTORY_PREFIX_BYTES];
        file.read_exact(&mut prefix)?;
        let layout = Layout::parse(&prefix, len)?;
        // The final boundary ties the advertised frame arena to the actual file length.
        if let Some(last) = layout.articles().checked_sub(1) {
            let doc = DocumentId(last);
            let mut pair = [0; 16];
            file.seek(SeekFrom::Start(layout.pair_offset(doc)?))?;
            file.read_exact(&mut pair)?;
            layout.frame(doc, &pair)?;
        }
        Ok(Self {
            file,
            layout,
            decoder: None,
        })
    }
    fn at<const N: usize>(&mut self, offset: u64) -> Result<[u8; N]> {
        self.file.seek(SeekFrom::Start(offset))?;
        let mut buf = [0; N];
        self.file.read_exact(&mut buf)?;
        Ok(buf)
    }
    pub fn group(&mut self, row: u32) -> Result<v3::Group> {
        let raw = self.at(self.layout.group_offset(row)?)?;
        Ok(self.layout.group(&raw)?.0)
    }
    /// Iterate rather than allocating from an untrusted alias count.
    pub fn spans(
        &mut self,
        row: u32,
        mut visit: impl FnMut(PassageRef) -> Result<()>,
    ) -> Result<()> {
        let raw = self.at(self.layout.group_offset(row)?)?;
        let (group, range) = self.layout.group(&raw)?;
        self.file.seek(SeekFrom::Start(range.start))?;
        for _ in 0..group.count {
            let mut raw = [0; v3::ENTRY_BYTES];
            self.file.read_exact(&mut raw)?;
            visit(group.span(&raw)?)?;
        }
        Ok(())
    }
    pub fn frame(&mut self, document: DocumentId) -> Result<Vec<u8>> {
        let pair = self.at(self.layout.pair_offset(document)?)?;
        let range = self.layout.frame(document, &pair)?;
        let n = usize::try_from(range.end - range.start)?;
        ensure!(
            n <= zstd::zstd_safe::compress_bound(MAX_ARTICLE_BYTES),
            "oversized compressed article"
        );
        self.file.seek(SeekFrom::Start(range.start))?;
        let mut bytes = vec![0; n];
        self.file.read_exact(&mut bytes)?;
        Ok(bytes)
    }
    pub fn article(&mut self, document: DocumentId) -> Result<Vec<u8>> {
        let frame = self.frame(document)?;
        if self.decoder.is_none() {
            self.file
                .seek(SeekFrom::Start(self.layout.dictionary().start))?;
            let mut dict = vec![0; self.layout.header().dictionary_bytes as usize];
            self.file.read_exact(&mut dict)?;
            ensure!(
                ring::digest::digest(&ring::digest::SHA256, &dict).as_ref()
                    == self.layout.header().dictionary_sha256,
                "dictionary checksum mismatch"
            );
            self.decoder = Some(Codec::new(&dict)?);
        }
        let bytes = self.decoder.as_mut().unwrap().decode(&frame)?;
        Record::parse(&bytes)?;
        Ok(bytes)
    }
}
