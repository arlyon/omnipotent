//! Platform-independent catalogue wire contract and release policy.
use crate::Release;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Collection {
    #[serde(default)]
    pub auto: bool,
    pub publisher: String,
    #[serde(deserialize_with = "crate::migration::installed")]
    #[cfg_attr(feature = "schema", schemars(with = "Release"))]
    pub release: Release,
}
#[derive(Clone, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Available {
    pub source: String,
    pub publisher: String,
    pub release: Release,
    pub compatible: bool,
    /// Bytes already downloaded for this exact artifact, including a zero-byte reservation.
    pub staged: Option<u64>,
    /// Additional allocatable space needed, not counting a reserved flash extent.
    pub required: u64,
    pub blocked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TransferPhase {
    Downloading,
    Verifying,
    Activating,
    Pausing,
    Cancelling,
}

#[derive(Clone, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Transfer {
    pub job: u64,
    pub id: String,
    pub generation: u64,
    pub bytes: u64,
    pub total: u64,
    pub phase: TransferPhase,
}
impl Transfer {
    pub fn new(job: u64, release: &Release, bytes: u64) -> Self {
        Self {
            job,
            id: release.id.clone(),
            generation: release.generation,
            bytes,
            total: release.bytes,
            phase: TransferPhase::Downloading,
        }
    }
    pub fn stop(&mut self, job: u64, discard: bool) -> crate::Result<()> {
        if self.job != job
            || !matches!(
                self.phase,
                TransferPhase::Downloading | TransferPhase::Verifying
            )
        {
            return Err(crate::Error::Conflict);
        }
        self.phase = if discard {
            TransferPhase::Cancelling
        } else {
            TransferPhase::Pausing
        };
        Ok(())
    }
    pub fn report(&mut self, phase: TransferPhase, bytes: u64) -> crate::Result<()> {
        if matches!(
            self.phase,
            TransferPhase::Pausing | TransferPhase::Cancelling
        ) {
            return Err(crate::Error::Interrupted);
        }
        self.phase = phase;
        self.bytes = bytes;
        Ok(())
    }
}
#[derive(Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CatalogSource {
    pub url: String,
    pub publisher: String,
    /// Present only for a locally authenticated snapshot, not just a key pin.
    pub sequence: Option<u64>,
}
#[derive(Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PhysicalFlash {
    pub total: u64,
    pub firmware: u64,
    pub reserved: u64,
}
#[derive(Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LibraryState {
    pub queue: crate::downloads::Queue,
    pub sharing: bool,
    pub native: CatalogSource,
    pub pages: usize,
    pub flash: Option<PhysicalFlash>,
    pub visible: bool,
    pub sources: Vec<CatalogSource>,
    pub installed: Vec<Collection>,
    pub available: Vec<Available>,
    pub free: u64,
    pub capacity: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(with = "u64"))]
    pub largest: Option<u64>,
    pub partial: u64,
    pub transfer: Option<Transfer>,
    pub busy: Option<String>,
    pub error: Option<String>,
}

/// Provisioned alongside the signed Central snapshot, never learned from a URL.
pub const CENTRAL_PUBLISHER: &str =
    "e5ce327e92c4999f6e1055351b01ae3b1721594be3fee634735bfd86ce41e1fe";
pub fn central() -> CatalogSource {
    CatalogSource {
        url: ORIGIN.into(),
        publisher: CENTRAL_PUBLISHER.into(),
        sequence: None,
    }
}
pub fn native_pin(url: &str) -> Option<&'static str> {
    (url == ORIGIN).then_some(CENTRAL_PUBLISHER)
}
pub const ORIGIN: &str = "https://registry.omnipotent.arlyon.dev";

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Enqueue {
        items: Vec<crate::downloads::Target>,
    },
    EditDownload {
        target: crate::downloads::Target,
        operation: crate::downloads::Operation,
    },
    PauseQueue {
        paused: bool,
    },
    ClearQueue,
    Sharing {
        enabled: bool,
    },
    Add {
        url: String,
    },
    Refresh {
        url: String,
    },
    Forget {
        url: String,
    },
    Download {
        publisher: String,
        id: String,
    },
    Pause {
        job: u64,
    },
    Cancel {
        job: u64,
    },
    AutoUpdate {
        publisher: String,
        id: String,
        enabled: bool,
    },
    Remove {
        publisher: String,
        id: String,
    },
    SetLocal {
        visible: bool,
    },
    ClearPartial,
}

pub fn advertised(
    source: &str,
    publisher: &str,
    release: &Release,
    _model: &[u8; 8],
    reserved: &str,
) -> Available {
    let compatible = release.id != reserved && release.installable();
    Available {
        source: source.into(),
        publisher: publisher.into(),
        release: release.clone(),
        compatible,
        staged: None,
        required: release.bytes,
        blocked: false,
    }
}
