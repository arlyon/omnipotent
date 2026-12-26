use std::{
    cell::OnceCell,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    os::unix::fs::FileExt,
    path::Path,
    sync::Arc,
};

use nanofish::Error;
use omnipotent_format::{
    DocumentId, LocalId,
    package::{ARTICLE_MEDIA_TYPE, ObjectRef, Resource, ResourceKind},
};
use omnipotent_nanofish::{FileStat, FileStore};
use omnipotent_pack::grouped::Reader;

/// Pin the inode while providing independent offsets across concurrent requests.
#[derive(Clone)]
struct Cursor {
    file: Arc<File>,
    len: u64,
    position: u64,
}
impl Read for Cursor {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.file.read_at(out, self.position)?;
        self.position += n as u64;
        Ok(n)
    }
}
impl Seek for Cursor {
    fn seek(&mut self, seek: SeekFrom) -> io::Result<u64> {
        self.position = match seek {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::End(offset) => self.len.checked_add_signed(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
        }
        .filter(|&position| position <= self.len)
        .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}

#[derive(Clone)]
pub(crate) struct BundleMount(Cursor);
impl BundleMount {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        let source = Cursor {
            file: Arc::new(file),
            len,
            position: 0,
        };
        Reader::open(source.clone()).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        Ok(Self(source))
    }
    pub(crate) fn files(&self) -> BundleFiles {
        BundleFiles {
            source: self.0.clone(),
            entry: OnceCell::new(),
        }
    }
}

pub(crate) struct BundleFiles {
    source: Cursor,
    entry: OnceCell<Entry>,
}
struct Entry {
    path: String,
    record: Vec<u8>,
    metadata: Option<Vec<u8>>,
}
impl Entry {
    fn body(&self) -> &[u8] {
        self.metadata.as_deref().unwrap_or(&self.record)
    }
}

impl FileStore for BundleFiles {
    fn stat(&self, path: &str) -> Option<FileStat<'_>> {
        if self.entry.get().is_none() {
            let suffix = path.strip_prefix("/resources/")?;
            let (id, metadata) = suffix
                .strip_suffix("/metadata")
                .map_or((suffix, false), |id| (id, true));
            if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let document = DocumentId(id.parse().ok()?);
            let record = Reader::open(self.source.clone())
                .ok()?
                .article(document)
                .ok()?;
            let metadata = if metadata {
                let article = omnipotent_format::Record::parse(&record)
                    .ok()?
                    .to_owned()
                    .ok()?;
                let resource = Resource {
                    id: article.id,
                    title: article.title,
                    provenance: article.provenance,
                    kind: ResourceKind::Article,
                    media_type: ARTICLE_MEDIA_TYPE.into(),
                    payload: ObjectRef {
                        object: LocalId::new(format!("resource/{}/payload", document.0)).ok()?,
                        length: record.len() as u64,
                    },
                };
                Some(serde_json::to_vec(&resource).ok()?)
            } else {
                None
            };
            self.entry
                .set(Entry {
                    path: path.into(),
                    record,
                    metadata,
                })
                .ok()?;
        }
        let entry = self.entry.get().filter(|e| e.path == path)?;
        Some(FileStat {
            len: entry.body().len(),
            etag: None,
            content_type: Some(if entry.metadata.is_some() {
                "application/json"
            } else {
                ARTICLE_MEDIA_TYPE
            }),
        })
    }
    fn stat_gzip(&self, _: &str) -> Option<FileStat<'_>> {
        None
    }
    async fn read(
        &self,
        path: &str,
        gzip: bool,
        offset: usize,
        out: &mut [u8],
    ) -> Result<usize, Error> {
        if gzip {
            return Err(Error::FileError("No encoded variant"));
        }
        let entry = self
            .entry
            .get()
            .filter(|e| e.path == path)
            .ok_or(Error::FileError("Resource not opened"))?;
        let body = entry.body();
        let count = out.len().min(body.len().saturating_sub(offset));
        if count != 0 {
            out[..count].copy_from_slice(&body[offset..offset + count]);
        }
        Ok(count)
    }
}
