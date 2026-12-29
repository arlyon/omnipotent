//! Shared library wire types. Only the host-side schema feature inspects them.
use alloc::{collections::BTreeMap, string::String, vec::Vec};
use omnipotent_format::{
    Asset, Link, LocalId, Node, OpaqueData, Provenance, Reference, ResourceId, Table, Text,
};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct ModelArchive {
    pub collection: String,
    pub generation: u64,
    pub origin_uri: Option<String>,
    pub revision: Option<String>,
    pub files: Vec<ModelFile>,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct ModelFile {
    pub id: u32,
    pub path: String,
    pub bytes: u64,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct MapArchive {
    pub title: String,
    pub licenses: Vec<omnipotent_format::License>,
    pub terrarium: bool,
    pub id: String,
    pub generation: u64,
    pub bounds: [f64; 4],
    pub min_zoom: u8,
    pub max_zoom: u8,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct LibraryUsage {
    pub device: Option<DeviceInfo>,
    pub format_version: u8,
    pub workspace_bytes: usize,
    pub cache_bytes: usize,
    pub decoder_bytes: usize,
    pub bundles: Vec<BundleUsage>,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct BundleUsage {
    pub id: String,
    pub generation: u64,
    pub bytes: u64,
    pub articles: u32,
    pub rows: u32,
    pub sections: omnipotent_format::v1::SectionBytes,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct Bootstrap {
    pub preview: Capabilities,
    pub status: DeviceStatus,
    pub catalog: crate::catalog::LibraryState,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct DeviceInfo {
    pub platform: &'static str,
    pub software: &'static str,
    pub version: &'static str,
    pub image_sha256: Option<String>,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct Capabilities {
    pub management: bool,
    pub registry_only: bool,
    #[serde(flatten)]
    pub preview: Option<LocalPreview>,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct LocalPreview {
    pub id: String,
    pub generation: u64,
    pub title: String,
    pub articles: u32,
    pub bytes: u64,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct DeviceStatus {
    pub wifi: WifiStatus,
    pub battery: BatteryStatus,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum WifiStatus {
    Unsupported,
    Disconnected,
    Connected { dbm: Option<i16> },
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum BatteryStatus {
    Unsupported,
    NotPresent,
    Charging { percent: u8 },
    Discharging { percent: u8, seconds: Option<u32> },
    Full,
    Idle { percent: u8 },
    Unknown { percent: u8 },
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchQuery {
    #[cfg_attr(feature = "schema", schemars(length(equal = 256), transform = crate::schema::vector_bounds))]
    pub embedding: Vec<i8>,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct SearchHit {
    pub bundle: String,
    pub generation: u64,
    pub row: u32,
    pub score: i64,
    pub document: u32,
    pub node: u32,
    pub start: u32,
    pub end: u32,
    pub title: String,
    pub excerpt: String,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct SearchOmission {
    pub bundle: String,
    pub generation: u64,
    /// Install or select a compatible encoder; collection reading remains available.
    pub reason: String,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct SearchResults {
    pub omitted: Vec<SearchOmission>,
    pub hits: Vec<SearchHit>,
    pub us: u64,
}

// Local document numbers belong to a particular mount, not the stored article.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct ArticleLink {
    #[serde(flatten)]
    pub link: Link,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(with = "u32"))]
    pub document: Option<u32>,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct ArticleResponse {
    pub id: ResourceId,
    pub title: String,
    pub description: Option<String>,
    pub abstract_text: Option<Text>,
    pub provenance: Provenance,
    pub parts: Vec<Node>,
    pub tables: Vec<Table>,
    pub references: Vec<Reference>,
    pub assets: Vec<Asset>,
    pub links: Vec<ArticleLink>,
    pub extra: BTreeMap<LocalId, OpaqueData>,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct ApiError {
    pub error: String,
}

#[cfg(feature = "schema")]
pub use crate::routes::openapi;
