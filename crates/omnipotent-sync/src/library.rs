//! One library protocol for filesystem and flash adapters. A snapshot only
//! borrows installed extents during synchronous reads, never across network I/O.
#[path = "models.rs"]
pub(crate) mod models;
use crate::{
    Error, Result,
    api::{
        ArticleLink, ArticleResponse, Capabilities, DeviceStatus, SearchHit, SearchQuery,
        SearchResults,
    },
    catalog::{Action, LibraryState},
};
use alloc::{collections::BTreeMap, string::String, vec::Vec};
use embedded_io_async::{ErrorKind, ErrorType, Read, Seek, SeekFrom};
use omnipotent_decoder::{Decoder, Error as DecodeError};
use omnipotent_format::{
    ArticleLocator, ArticleTarget, DocumentId, LinkTarget, Record,
    bundle::{Header, Vector},
    v1,
};
use omnipotent_index::{Budget, Index, Scalar, Work};
#[cfg(test)]
use serde_json::json;

pub trait ReadAt {
    fn read_at(&self, at: u64, bytes: &mut [u8]) -> Result<()>;
    /// Unlike synchronous decoding, a stream may yield between reads. Reusable
    /// storage must confirm that its extent still belongs to this snapshot.
    fn read_stream(&self, at: u64, bytes: &mut [u8]) -> Result<()> {
        self.read_at(at, bytes)
    }
}

pub struct Mount<R> {
    pub id: String,
    pub generation: u64,
    pub bytes: u64,
    pub source: R,
}
impl<R: ReadAt> Mount<R> {
    pub(crate) fn read(&self, at: u64, buf: &mut [u8]) -> Result<()> {
        if at
            .checked_add(buf.len() as u64)
            .is_none_or(|end| end > self.bytes)
        {
            return Err(Error::Invalid);
        }
        self.source.read_at(at, buf)
    }
    pub(crate) fn resource_prefix(&self) -> Result<Option<Vec<u8>>> {
        let bytes = crate::prefix(self.bytes, |at, buf| self.read(at, buf))?;
        match omnipotent_format::Collection::parse(&bytes, self.bytes)
            .map_err(|_| Error::Integrity)?
        {
            omnipotent_format::Collection::Resources(_) => Ok(Some(bytes)),
            omnipotent_format::Collection::ArticleSearch(_) => Ok(None),
        }
    }
    fn decode_read(&self, at: u64, buf: &mut [u8]) -> core::result::Result<(), DecodeError> {
        self.read(at, buf).map_err(|_| DecodeError::Io)
    }
    fn search_model(&self) -> Result<[u8; 8]> {
        let mut header = [0; 32];
        self.read(v1::HEADER_BYTES as u64, &mut header)?;
        Ok(Header::parse(&header)
            .map_err(|_| Error::Integrity)?
            .model_tag())
    }
    fn decoder<'a>(&self, arena: &'a mut [u8]) -> Result<Decoder<'a>> {
        Decoder::open(arena, self.bytes, |at, buf| self.decode_read(at, buf)).map_err(decode_error)
    }
}
fn decode_error(error: DecodeError) -> Error {
    match error {
        DecodeError::Io => Error::Io,
        DecodeError::TooLarge | DecodeError::Workspace => Error::TooLarge,
        _ => Error::Integrity,
    }
}

// The index is relative to the embedded PQ region, not the outer envelope.
struct Cursor<'a, R> {
    mount: &'a Mount<R>,
    position: u64,
    length: u64,
}
impl<R> ErrorType for Cursor<'_, R> {
    type Error = ErrorKind;
}
impl<R: ReadAt> Read for Cursor<'_, R> {
    async fn read(&mut self, buf: &mut [u8]) -> core::result::Result<usize, ErrorKind> {
        let n = (self.length - self.position).min(buf.len() as u64) as usize;
        self.mount
            .read(v1::HEADER_BYTES as u64 + self.position, &mut buf[..n])
            .map_err(|_| ErrorKind::Other)?;
        self.position += n as u64;
        Ok(n)
    }
}
impl<R> Seek for Cursor<'_, R> {
    async fn seek(&mut self, pos: SeekFrom) -> core::result::Result<u64, ErrorKind> {
        self.position = match pos {
            SeekFrom::Start(x) => Some(x),
            SeekFrom::Current(x) => self.position.checked_add_signed(x),
            SeekFrom::End(x) => self.length.checked_add_signed(x),
        }
        .filter(|p| *p <= self.length)
        .ok_or(ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}

pub trait Backend {
    type Source<'a>: ReadAt
    where
        Self: 'a;
    fn mounts(&self, format: &str) -> Result<Vec<Mount<Self::Source<'_>>>>;
    fn model(&self) -> [u8; 8];
    fn catalog(&mut self, action: Option<Action>) -> Result<LibraryState>;
    fn catalog_page(&mut self, page: usize) -> Result<LibraryState> {
        if page != 0 {
            return Err(Error::NotFound);
        }
        self.catalog(None)
    }
    /// Only authenticated range metadata can rule out a page. Backends without
    /// a directory must scan it to avoid silently omitting a mirrored offer.
    fn page_may_contain(&self, _page: usize, _id: &str) -> bool {
        true
    }
    fn selection(&mut self, members: &[crate::discovery::Member]) -> Result<LibraryState>
    where
        Self: Sized,
    {
        crate::selection::for_members(self, members)
    }
    fn discover(&mut self, filter: crate::selection::Filter) -> Result<LibraryState>
    where
        Self: Sized,
    {
        let mut state = self.catalog_page(filter.page)?;
        let mut selected = Vec::new();
        for item in state.search_catalog(&filter)? {
            if filter.fits
                && item
                    .release
                    .summary
                    .as_ref()
                    .is_some_and(|s| s.kind == "pack")
            {
                let member = crate::discovery::Member {
                    publisher: item.publisher.clone(),
                    id: item.release.id.clone(),
                };
                // A pack on one page can refer to leaves on any other page.
                let plan = if state.pages > 1 {
                    self.selection(core::slice::from_ref(&member))?
                        .plan(alloc::vec![member])
                } else {
                    state.plan(alloc::vec![member])
                };
                if !plan.is_ok_and(|p| p.fits) {
                    continue;
                }
            }
            selected.push(item.clone());
        }
        state.available = selected;
        Ok(state)
    }
    /// A backend without managed storage cannot serve arbitrary local mounts.
    fn registry(&self, _page: Option<&str>) -> Result<Vec<u8>> {
        Err(Error::NotFound)
    }
    fn shared_object(&self, _digest: &str) -> Result<Mount<Self::Source<'_>>> {
        Err(Error::NotFound)
    }
    fn device_info(&self) -> Option<crate::api::DeviceInfo> {
        None
    }
    fn status(&self) -> DeviceStatus;
    fn metadata(&self) -> Capabilities;
    fn poll(&mut self) {}
    #[cfg(feature = "device")]
    fn management(&self) -> Result<&dyn crate::device::ManagementApi>;
}

pub struct Search<'a> {
    pub workspace: &'a mut Work,
    pub cache: &'a mut [u8],
    pub arena: &'a mut [u8],
    pub budget: Budget,
    pub clock: fn() -> u64,
}

impl<'a> Search<'a> {
    pub fn embedded(
        workspace: &'a mut Work,
        cache: &'a mut [u8],
        arena: &'a mut [u8],
        clock: fn() -> u64,
    ) -> Self {
        Self {
            workspace,
            cache,
            arena,
            clock,
            budget: Budget {
                roots: 32,
                lists: 32,
                shortlist: 100,
                scan_bytes: 8 * 1024 * 1024,
                block_bytes: 512,
            },
        }
    }
}

#[derive(Default)]
struct Titles {
    collection: String,
    generation: u64,
    by_source: BTreeMap<String, BTreeMap<String, Option<u32>>>,
}
impl Titles {
    fn insert(&mut self, source: &str, title: &str, document: u32) {
        if !self.by_source.contains_key(source) {
            self.by_source.insert(source.into(), BTreeMap::new());
        }
        self.by_source
            .get_mut(source)
            .unwrap()
            .entry(title.into())
            .and_modify(|v| *v = None)
            .or_insert(Some(document));
    }
    fn resolve(&self, source: &str, title: &str) -> Option<u32> {
        self.by_source.get(source)?.get(title).copied().flatten()
    }
    fn load<R: ReadAt>(
        &mut self,
        m: &Mount<R>,
        decoder: &mut Decoder<'_>,
        limit: usize,
    ) -> Result<()> {
        if self.collection == m.id && self.generation == m.generation {
            return Ok(());
        }
        *self = Self::default();
        // Partial title directories are unsafe. If even the fixed entry cost
        // cannot fit, avoid decoding an entire collection for the first read.
        const ENTRY_BYTES: usize = 128;
        let mut remaining = limit;
        let count = decoder.articles();
        if count as u64 > (limit / ENTRY_BYTES) as u64 {
            return Ok(());
        }
        for id in 0..count {
            let bytes = match decoder.article(DocumentId(id), |at, b| m.decode_read(at, b)) {
                Ok(bytes) => bytes,
                Err(DecodeError::TooLarge) => {
                    self.by_source.clear();
                    break;
                }
                Err(e) => return Err(decode_error(e)),
            };
            let record = Record::parse(bytes).map_err(|_| Error::Invalid)?;
            let (source, _) = record.resource_id().map_err(|_| Error::Invalid)?;
            let title = record.title().map_err(|_| Error::Invalid)?;
            // Do not link against a partial directory: a later duplicate could invalidate a match.
            let Some(left) = remaining.checked_sub(ENTRY_BYTES + source.len() + title.len()) else {
                self.by_source.clear();
                break;
            };
            remaining = left;
            self.insert(source, title, id);
        }
        self.collection = m.id.clone();
        self.generation = m.generation;
        Ok(())
    }
}

#[cfg(test)]
fn vector(data: &[u8]) -> Result<Vector> {
    checked_vector(serde_json::from_slice(data).map_err(|_| Error::Invalid)?)
}
fn checked_vector(q: SearchQuery) -> Result<Vector> {
    let v: Vector = q.embedding.try_into().map_err(|_| Error::Invalid)?;
    if v.contains(&i8::MIN) || v.iter().all(|&x| x == 0) {
        return Err(Error::Invalid);
    }
    Ok(v)
}

pub struct App<'a, B> {
    pub backend: B,
    scratch: Search<'a>,
    titles: Titles,
    title_limit: usize,
}
impl<'a, B: Backend> App<'a, B> {
    pub fn new(backend: B, scratch: Search<'a>, title_limit: usize) -> Self {
        Self {
            backend,
            scratch,
            titles: Titles::default(),
            title_limit,
        }
    }
    pub fn bootstrap(&mut self) -> Result<crate::api::Bootstrap> {
        Ok(crate::api::Bootstrap {
            preview: self.backend.metadata(),
            status: self.backend.status(),
            catalog: self.backend.catalog(None)?,
            // The optional desktop model host supplies its own manifest when serving HTML.
        })
    }
    /// Reuse idle decoder memory. Unrecognised layouts remain in the catalogue
    /// total but have no section breakdown; I/O errors are not zero usage.
    pub fn usage(&mut self) -> Result<crate::api::LibraryUsage> {
        let mut bundles = Vec::new();
        for mount in self.backend.mounts("omnibin")? {
            let n = mount.bytes.min(v1::DIRECTORY_PREFIX_BYTES as u64) as usize;
            let prefix = self.scratch.arena.get_mut(..n).ok_or(Error::Space)?;
            mount.read(0, prefix)?;
            let Ok((layout, sections)) = v1::Layout::inspect(prefix, mount.bytes) else {
                continue;
            };
            bundles.push(crate::api::BundleUsage {
                id: mount.id,
                generation: mount.generation,
                bytes: mount.bytes,
                articles: layout.articles(),
                rows: layout.rows(),
                sections,
            });
        }
        Ok(crate::api::LibraryUsage {
            device: self.backend.device_info(),
            format_version: v1::MAGIC[7],
            workspace_bytes: size_of::<Work>(),
            cache_bytes: self.scratch.cache.len(),
            decoder_bytes: self.scratch.arena.len(),
            bundles,
        })
    }
    pub fn search(&mut self, data: SearchQuery) -> Result<SearchResults> {
        let query = checked_vector(data)?;
        let s = &mut self.scratch;
        let start = (s.clock)();
        let mut hits = Vec::new();
        let mut omitted = Vec::new();
        for m in self.backend.mounts("omnibin")? {
            if m.resource_prefix()?.is_some() {
                continue;
            }
            let mut decoder = m.decoder(s.arena)?;
            if m.search_model()? != self.backend.model() {
                omitted.push(crate::api::SearchOmission {
                    bundle: m.id.clone(),
                    generation: m.generation,
                    reason: "incompatible_encoder".into(),
                });
                continue;
            }
            let region = decoder.layout().search();
            let length = region.end - region.start;
            let mut cursor = Cursor {
                mount: &m,
                position: 0,
                length,
            };
            let mut index = Index::new(s.cache, 1).map_err(|_| Error::Space)?;
            // File and flash reads are immediately ready. No activation can interleave with a query.
            let result = embassy_futures::block_on(async {
                index
                    .mount(0, &mut cursor, s.workspace)
                    .await
                    .map_err(|_| Error::Invalid)?;
                index
                    .search(
                        &mut [&mut cursor],
                        s.workspace,
                        &mut Scalar,
                        &query,
                        s.budget,
                    )
                    .await
                    .map_err(|_| Error::Io)
            })?;
            let mut seen = Vec::new();
            for hit in result.hits {
                let layout = decoder.layout();
                let mut buf = [0; v1::ENTRY_BYTES];
                m.read(
                    layout.group_offset(hit.row).map_err(|_| Error::Invalid)?,
                    &mut buf,
                )?;
                let (group, spans) = layout.group(&buf).map_err(|_| Error::Invalid)?;
                if seen.contains(&group.document) {
                    continue;
                }
                seen.push(group.document);
                m.read(spans.start, &mut buf)?;
                let span = group.span(&buf).map_err(|_| Error::Invalid)?;
                let bytes = decoder
                    .article(group.document, |at, b| m.decode_read(at, b))
                    .map_err(decode_error)?;
                let record = Record::parse(bytes).map_err(|_| Error::Invalid)?;
                let excerpt = record
                    .excerpt(span.node(), span.start(), span.end())
                    .map_err(|_| Error::Invalid)?;
                hits.push(SearchHit {
                    bundle: m.id.clone(),
                    generation: m.generation,
                    row: hit.row,
                    score: hit.score,
                    document: group.document.0,
                    node: span.node().map_or(0, |n| n.0.get()),
                    start: span.start(),
                    end: span.end(),
                    title: record.title().map_err(|_| Error::Invalid)?.into(),
                    excerpt: excerpt.chars().take(320).collect(),
                });
            }
            hits.sort_by_key(|hit| core::cmp::Reverse(hit.score));
            hits.truncate(10);
        }
        Ok(SearchResults {
            hits,
            omitted,
            us: (s.clock)().saturating_sub(start),
        })
    }
    pub fn article(
        &mut self,
        id: &str,
        generation: u64,
        document: DocumentId,
    ) -> Result<Option<ArticleResponse>> {
        let Some(m) = self
            .backend
            .mounts("omnibin")?
            .into_iter()
            .find(|m| m.id == id && m.generation == generation)
        else {
            return Ok(None);
        };
        if m.resource_prefix()?.is_some() {
            return Ok(None);
        }
        let mut decoder = m.decoder(self.scratch.arena)?;
        if document.0 >= decoder.articles() {
            return Ok(None);
        }
        self.titles.load(&m, &mut decoder, self.title_limit)?;
        let bytes = decoder
            .article(document, |at, b| m.decode_read(at, b))
            .map_err(decode_error)?;
        let article = Record::parse(bytes)
            .and_then(|r| r.to_owned())
            .map_err(|_| Error::Invalid)?;
        let omnipotent_format::Article {
            id,
            title,
            description,
            abstract_text,
            provenance,
            parts,
            tables,
            references,
            assets,
            links,
            extra,
        } = article;
        let links = links
            .into_iter()
            .map(|link| {
                let document = match &link.target {
                    LinkTarget::Article(ArticleTarget::NotInstalled {
                        locator: ArticleLocator::Title { source, title },
                        ..
                    }) => self.titles.resolve(source.as_str(), title),
                    _ => None,
                };
                ArticleLink { link, document }
            })
            .collect();
        Ok(Some(ArticleResponse {
            id,
            title,
            description,
            abstract_text,
            provenance,
            parts,
            tables,
            references,
            assets,
            links,
            extra,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_maps_are_not_mountable_as_collections() {
        struct Raw;
        impl ReadAt for Raw {
            fn read_at(&self, at: u64, dst: &mut [u8]) -> Result<()> {
                assert_eq!(at, 0);
                dst[..8].copy_from_slice(b"PMTiles\x03");
                Ok(())
            }
        }
        let m = Mount {
            id: "map".into(),
            generation: 1,
            bytes: 8192,
            source: Raw,
        };
        assert_eq!(m.resource_prefix(), Err(Error::Unsupported));
    }

    #[test]
    fn match_titles_only_within_their_source() {
        let mut titles = Titles::default();
        titles.insert("wikipedia:en", "France", 0);
        titles.insert("wikibooks:en", "France", 2);
        assert_eq!(titles.resolve("wikipedia:en", "France"), Some(0));
        assert_eq!(titles.resolve("wikipedia:de", "France"), None);
        titles.insert("wikipedia:en", "France", 1);
        assert_eq!(titles.resolve("wikipedia:en", "France"), None);
        assert_eq!(titles.resolve("wikibooks:en", "France"), Some(2));
    }

    #[test]
    fn vector_only_query() {
        for (length, value) in [(256, 0), (255, 1), (256, -128), (257, 1)] {
            assert!(
                vector(
                    &serde_json::to_vec(&json!({"embedding":alloc::vec![value;length]})).unwrap()
                )
                .is_err()
            );
        }
        let mut body = json!({"embedding":alloc::vec![1;256]});
        assert_eq!(
            vector(&serde_json::to_vec(&body).unwrap()).unwrap(),
            [1; 256]
        );
        body["query"] = json!("not transmitted");
        assert!(vector(&serde_json::to_vec(&body).unwrap()).is_err());
    }
}
