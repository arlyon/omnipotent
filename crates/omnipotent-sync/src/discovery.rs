//! Signed projection of OMNIBIN contents. Publishing and installation use the
//! same inspector, including for packs imported from removable media.
use crate::{Error, Result, decode, valid_id};
use alloc::{collections::BTreeSet, string::String, vec, vec::Vec};
use omnipotent_format::{
    Collection, Manifest, Provenance,
    package::{MAX_RECORD_BYTES, ResourceKind},
    pmtiles,
};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub manifest: Manifest,
    pub members: Vec<Member>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonalPack {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub members: Vec<Member>,
}
impl PersonalPack {
    pub fn export(self) -> Result<String> {
        let manifest = Manifest {
            id: self.id,
            title: self.title,
            description: self.description,
            kind: "pack".into(),
            creator: None,
            tags: Vec::new(),
            provenance: Provenance::default(),
            subjects: Default::default(),
            geography: Default::default(),
            search: None,
        };
        encode_pack(&manifest, &self.members).map(|bytes| crate::hex(&bytes))
    }
}

const PACK_MEDIA: &str = "application/vnd.omnipotent.members+json";

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub publisher: String,
    pub id: String,
}
impl Member {
    pub fn validate(&self) -> Result<()> {
        if !valid_id(&self.id) || crate::hex(&decode::<32>(&self.publisher)?) != self.publisher {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectionSummary {
    pub title: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subjects: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub geography: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<omnipotent_format::SearchRequirement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "empty_provenance")]
    pub provenance: Provenance,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub contents: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub capabilities: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "zero")]
    pub count: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<Coverage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Member>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    /// West, south, east, north in ten-millionths of a degree, as in PMTiles.
    pub bounds_e7: [i32; 4],
    pub min_zoom: u8,
    pub max_zoom: u8,
}

// Empty fields must not change the signed bytes of Central's shipped index.
fn empty_provenance(p: &Provenance) -> bool {
    p == &Provenance::default()
}
fn zero(count: &u32) -> bool {
    *count == 0
}

pub(crate) fn check_members(members: &[Member]) -> Result<()> {
    if members.is_empty() {
        return Err(Error::Invalid);
    }
    let mut seen = BTreeSet::new();
    for m in members {
        m.validate()?;
        if !seen.insert(m) {
            return Err(Error::Conflict);
        }
    }
    Ok(())
}

/// The references are a data resource, not a header field: a World pack need
/// not fit the first page, and never embeds any of its members' payloads.
pub fn encode_pack(manifest: &Manifest, members: &[Member]) -> Result<Vec<u8>> {
    use omnipotent_format::{
        LocalId, ResourceId, ResourceKey, SourceId,
        package::{ObjectRef, Resource},
        resources,
    };
    if manifest.kind != "pack" {
        return Err(Error::Invalid);
    }
    check_members(members)?;
    let payload = serde_json::to_vec(members).map_err(|_| Error::Invalid)?;
    if payload.len() > MAX_RECORD_BYTES {
        return Err(Error::TooLarge);
    }
    let resource = Resource {
        id: ResourceId {
            source: SourceId::new("pack").map_err(|_| Error::Invalid)?,
            key: ResourceKey::new(&manifest.id).map_err(|_| Error::Invalid)?,
        },
        title: manifest.title.clone(),
        kind: ResourceKind::Data,
        media_type: PACK_MEDIA.into(),
        provenance: Provenance::default(),
        payload: ObjectRef {
            object: LocalId::new("members").map_err(|_| Error::Invalid)?,
            length: payload.len() as u64,
        },
    };
    let mut bytes = resources::encode_directory(&[resource]).map_err(|_| Error::Invalid)?;
    manifest.write(&mut bytes).map_err(|_| Error::Invalid)?;
    bytes.extend(payload);
    Ok(bytes)
}

impl CollectionSummary {
    pub fn from_object(id: &str, bytes: &[u8]) -> Result<Option<Self>> {
        Self::inspect(id, bytes, bytes.len() as u64, |at, dst| {
            let tail = bytes
                .get(usize::try_from(at).map_err(|_| Error::Invalid)?..)
                .ok_or(Error::Invalid)?;
            dst.copy_from_slice(tail.get(..dst.len()).ok_or(Error::Invalid)?);
            Ok(())
        })
    }
    pub fn inspect(
        id: &str,
        prefix: &[u8],
        total: u64,
        mut read: impl FnMut(u64, &mut [u8]) -> Result<()>,
    ) -> Result<Option<Self>> {
        let Some(m) = Manifest::read(prefix).map_err(|_| Error::Invalid)? else {
            return Ok(None);
        };
        if m.id != id {
            return Err(Error::Conflict);
        }
        let mut s = Self {
            title: m.title,
            kind: m.kind,
            description: m.description,
            creator: m.creator,
            tags: m.tags,
            provenance: m.provenance,
            subjects: m.subjects,
            geography: m.geography,
            search: m.search,
            ..Self::default()
        };
        match Collection::parse(prefix, total).map_err(|_| Error::Unsupported)? {
            Collection::ArticleSearch(layout) => {
                let header = omnipotent_format::bundle::Header::parse(
                    &prefix[omnipotent_format::v1::HEADER_BYTES..],
                )
                .map_err(|_| Error::Integrity)?;
                if s.search.as_ref().is_some_and(|identity| {
                    !identity.valid()
                        || omnipotent_format::bundle::Header::new(1, 1, &identity.identity(), 0, 0)
                            .model_tag()
                            != header.model_tag()
                }) {
                    return Err(Error::Conflict);
                }
                s.count = layout.articles();
                s.contents.insert("article".into());
                s.capabilities
                    .extend(["read".into(), "search.semantic".into()]);
            }
            Collection::Resources(dir) => {
                if s.search.is_some() {
                    return Err(Error::Conflict);
                }
                dir.validate().map_err(|_| Error::Invalid)?;
                s.count = dir.count();
                for i in 0..dir.count() {
                    let item = dir.item(i).map_err(|_| Error::Invalid)?;
                    let size = item.range.end - item.range.start;
                    let media = item.media_type;
                    let content = match item.kind {
                        ResourceKind::Data if media == PACK_MEDIA => {
                            if dir.count() != 1 || s.kind != "pack" {
                                return Err(Error::Invalid);
                            }
                            // Membership is one structured record, subject to the same
                            // allocation budget as all other decoded OMNIBIN records.
                            if size > MAX_RECORD_BYTES as u64 {
                                return Err(Error::TooLarge);
                            }
                            let mut raw = vec![0; size as usize];
                            read(item.range.start, &mut raw)?;
                            s.members = serde_json::from_slice(&raw).map_err(|_| Error::Invalid)?;
                            check_members(&s.members)?;
                            s.count = s.members.len().try_into().map_err(|_| Error::TooLarge)?;
                            "pack"
                        }
                        ResourceKind::Map => {
                            if size < 127 {
                                return Err(Error::Invalid);
                            }
                            let mut header = [0; 127];
                            read(item.range.start, &mut header)?;
                            let h = pmtiles::Header::parse_format(
                                &header,
                                size,
                                pmtiles::encoding(media).ok_or(Error::Unsupported)?,
                            )
                            .map_err(|_| Error::Invalid)?;
                            let mut bounds_e7 = [0; 4];
                            for (dst, chunk) in
                                bounds_e7.iter_mut().zip(h.bounds.bytes().chunks_exact(4))
                            {
                                *dst = i32::from_le_bytes(chunk.try_into().unwrap());
                            }
                            s.maps.push(Coverage {
                                bounds_e7,
                                min_zoom: h.min,
                                max_zoom: h.max,
                            });
                            if media == pmtiles::TERRAIN_MEDIA {
                                s.capabilities.insert("map.elevation".into());
                                "elevation"
                            } else {
                                // MapView supports coordinate navigation and a text
                                // lookup over named features in the visible tiles.
                                // This is not a global gazetteer or an article index.
                                s.capabilities.extend([
                                    "map.render".into(),
                                    "search.geo".into(),
                                    "search.text.viewport".into(),
                                ]);
                                "map"
                            }
                        }
                        ResourceKind::Article => {
                            s.capabilities.insert("read".into());
                            "article"
                        }
                        ResourceKind::Publication => "publication",
                        ResourceKind::TideStations => "tide-stations",
                        _ if media.starts_with("image/") => "image",
                        _ if media.starts_with("audio/") => "audio",
                        _ if media.starts_with("video/") => "video",
                        _ if media.split(';').next() == Some("text/html") => "html",
                        _ if s.kind == "model" => {
                            // Native files are served by the model endpoint. Whether
                            // the browser can run this revision is a separate check.
                            s.capabilities.insert("model.serve".into());
                            "model"
                        }
                        _ => "data",
                    };
                    s.contents.insert(content.into());
                }
            }
        }
        if (s.kind == "pack") != !s.members.is_empty() {
            return Err(Error::Invalid);
        }
        Ok(Some(s))
    }
}
