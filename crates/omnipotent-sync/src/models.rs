//! Mounted model directories and streaming reads of opaque native payloads.
use crate::{
    Error, Result,
    api::{ModelArchive, ModelFile},
    library::{App, Backend, Mount, ReadAt},
};
use alloc::{format, string::String, vec::Vec};
use core::ops::Range;
use embedded_io_async::{Read, Write};
use nanofish::{BodyLength, HttpHeader, ResponseWriter};
use omnipotent_format::{Manifest, resources};

fn byte_range(value: &str, bytes: u64) -> Option<Range<u64>> {
    fn number(value: &str) -> Option<u64> {
        if !value.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        value.parse().ok()
    }
    let (unit, spec) = value.split_once('=')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (first, last) = spec.split_once('-')?;
    let range = if first.is_empty() {
        bytes.saturating_sub(number(last)?)..bytes
    } else {
        let end = if last.is_empty() {
            bytes
        } else {
            number(last)?.saturating_add(1).min(bytes)
        };
        number(first)?..end
    };
    (!range.is_empty()).then_some(range)
}

impl<B: Backend> App<'_, B> {
    pub(crate) fn models(&self) -> Result<Vec<ModelArchive>> {
        let mut models = Vec::new();
        for mount in self.backend.mounts("omnibin")? {
            let Some(prefix) = mount.resource_prefix()? else {
                continue;
            };
            let Some(manifest) = Manifest::read(&prefix).map_err(|_| Error::Integrity)? else {
                continue;
            };
            if manifest.kind != "model" {
                continue;
            }
            let directory =
                resources::Directory::parse(&prefix, mount.bytes).map_err(|_| Error::Integrity)?;
            let mut files = Vec::new();
            for id in 0..directory.count() {
                let item = directory.item(id).map_err(|_| Error::Integrity)?;
                files.push(ModelFile {
                    id,
                    path: item.id.1.into(),
                    bytes: item.range.end - item.range.start,
                });
            }
            models.push(ModelArchive {
                collection: mount.id,
                generation: mount.generation,
                origin_uri: manifest.provenance.origin_uri,
                revision: manifest.provenance.revision.map(|r| r.id.as_str().into()),
                files,
            });
        }
        Ok(models)
    }
}

pub(crate) struct ModelRequest {
    pub collection: String,
    pub generation: u64,
    pub id: u32,
    pub range: Option<String>,
}

pub(crate) struct ModelStream<R> {
    mount: Mount<R>,
    prefix: Vec<u8>,
    at: u64,
    length: usize,
    pub status: u16,
    content_range: Option<String>,
}

impl ModelRequest {
    pub fn open<B: Backend>(self, backend: &B) -> Result<ModelStream<B::Source<'_>>> {
        if !crate::valid_id(&self.collection) {
            return Err(Error::NotFound);
        }
        let mount = backend
            .mounts("omnibin")?
            .into_iter()
            .find(|m| m.id == self.collection && m.generation == self.generation)
            .ok_or(Error::NotFound)?;
        let prefix = mount.resource_prefix()?.ok_or(Error::NotFound)?;
        if !Manifest::read(&prefix)
            .map_err(|_| Error::Integrity)?
            .is_some_and(|m| m.kind == "model")
        {
            return Err(Error::NotFound);
        }
        let directory =
            resources::Directory::parse(&prefix, mount.bytes).map_err(|_| Error::Integrity)?;
        if self.id >= directory.count() {
            return Err(Error::NotFound);
        }
        let file = directory.item(self.id).map_err(|_| Error::Integrity)?.range;
        ModelStream::open(mount, prefix, file, self.range)
    }
}
impl<R: ReadAt> ModelStream<R> {
    pub(crate) fn open(
        mount: Mount<R>,
        prefix: Vec<u8>,
        file: Range<u64>,
        requested: Option<String>,
    ) -> Result<Self> {
        let size = file.end - file.start;
        let (status, range, content_range) = match requested {
            None => (200, 0..size, None),
            Some(value) => match byte_range(&value, size) {
                Some(r) => (
                    206,
                    r.clone(),
                    Some(format!("bytes {}-{}/{size}", r.start, r.end - 1)),
                ),
                None => (416, 0..0, Some(format!("bytes */{size}"))),
            },
        };
        let length = usize::try_from(range.end - range.start).map_err(|_| Error::TooLarge)?;
        Ok(ModelStream {
            mount,
            prefix,
            at: file.start + range.start,
            length,
            status,
            content_range,
        })
    }
}

impl<R: ReadAt> ModelStream<R> {
    pub async fn send<S: Read + Write, const N: usize>(
        mut self,
        out: &mut ResponseWriter<'_, S, N>,
    ) -> core::result::Result<(), nanofish::Error> {
        let headers = [
            HttpHeader::content_type("application/octet-stream"),
            HttpHeader::new("Cache-Control", "no-store"),
            HttpHeader::new("Accept-Ranges", "bytes"),
            HttpHeader::new("Content-Range", self.content_range.as_deref().unwrap_or("")),
        ];
        out.send_head(
            self.status.into(),
            &headers[..3 + usize::from(self.content_range.is_some())],
            BodyLength::Known(self.length),
        )
        .await?;
        // Flash reads need a mutable destination and TLS writes borrow a slice.
        // The parsed directory is dead: reuse its storage for the whole stream.
        while self.length != 0 {
            let n = self.length.min(self.prefix.len());
            let dst = &mut self.prefix[..n];
            self.mount
                .source
                .read_stream(self.at, dst)
                .map_err(|_| nanofish::Error::FileError("object read failed"))?;
            out.write(dst).await?;
            self.at += n as u64;
            self.length -= n;
        }
        Ok(())
    }
}
