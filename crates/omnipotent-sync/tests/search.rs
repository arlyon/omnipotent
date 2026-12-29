#![cfg(feature = "library")]
use omnipotent_format::{
    Article, DocumentId, Provenance, ResourceId, ResourceKey, SourceId, Text, bundle,
    package::PassageRef, v1,
};
use omnipotent_index::Work;
use omnipotent_sync::{
    CollectionSummary, Error, Result,
    api::*,
    catalog::{Action, LibraryState},
    library::{App, Backend, Mount, ReadAt, Search},
    sha256,
};
use zerocopy::IntoBytes;

fn fixture(model: &str) -> Vec<u8> {
    let samples: Vec<_> = (0..256)
        .map(|i| {
            format!(
                "Preview article {i}: some test content and a reference {}",
                i * 7
            )
        })
        .collect();
    let dictionary = zstd::dict::from_samples(&samples, 1024).unwrap();
    let header = bundle::Header::new(1, 1, model, 0, 0);
    let article = Article {
        id: ResourceId {
            source: SourceId::new("preview").unwrap(),
            key: ResourceKey::new("one").unwrap(),
        },
        title: "One".into(),
        description: None,
        abstract_text: Some(Text::plain("Sample text")),
        provenance: Provenance {
            origin_uri: None,
            language: None,
            revision: None,
            licenses: vec![],
            extra: Default::default(),
        },
        parts: vec![],
        tables: vec![],
        references: vec![],
        assets: vec![],
        links: vec![],
        extra: Default::default(),
    };
    let mut encoder = zstd::bulk::Compressor::with_dictionary(15, &dictionary).unwrap();
    encoder.include_checksum(true).unwrap();
    let frame = encoder
        .compress(&omnipotent_format::record::encode(&article).unwrap())
        .unwrap();
    let mut body = v1::Header {
        spans: 1,
        dictionary_bytes: dictionary.len().try_into().unwrap(),
        dictionary_sha256: sha256(&dictionary),
    }
    .encode()
    .to_vec();
    body.extend_from_slice(header.as_bytes());
    for n in [0u32, 1, 1] {
        // Cluster boundaries and inverse norm.
        body.extend_from_slice(&n.to_le_bytes());
    }
    let search_columns = size_of::<bundle::Vector>()
        + size_of::<bundle::Books>()
        + size_of::<bundle::Code>()
        + size_of::<bundle::Vector>()
        + size_of::<u32>();
    body.resize(
        v1::HEADER_BYTES + header.directory_len() + search_columns,
        0,
    );
    body.extend_from_slice(
        &v1::Group {
            document: DocumentId(0),
            first: 0,
            count: 1,
        }
        .encode(),
    );
    body.extend_from_slice(&0u64.to_le_bytes());
    body.extend_from_slice(&(frame.len() as u64).to_le_bytes());
    body.extend_from_slice(&frame);
    body.extend_from_slice(
        &PassageRef::new(DocumentId(0), None, 0, 11)
            .unwrap()
            .as_bytes()[4..],
    );
    body.extend_from_slice(&dictionary);
    body
}
struct Library {
    objects: Vec<Vec<u8>>,
    model: [u8; 8],
}
struct Bytes<'a>(&'a [u8]);
impl ReadAt for Bytes<'_> {
    fn read_at(&self, at: u64, dst: &mut [u8]) -> Result<()> {
        dst.copy_from_slice(
            self.0
                .get(at as usize..at as usize + dst.len())
                .ok_or(Error::Io)?,
        );
        Ok(())
    }
}
impl Backend for Library {
    type Source<'a> = Bytes<'a>;
    fn mounts(&self, _: &str) -> Result<Vec<Mount<Self::Source<'_>>>> {
        Ok(self
            .objects
            .iter()
            .enumerate()
            .map(|(i, bytes)| Mount {
                id: format!("index-{i}"),
                generation: 1,
                bytes: bytes.len() as u64,
                source: Bytes(bytes.as_slice()),
            })
            .collect())
    }
    fn model(&self) -> [u8; 8] {
        self.model
    }
    fn catalog(&mut self, _: Option<Action>) -> Result<LibraryState> {
        Err(Error::Unsupported)
    }
    fn status(&self) -> DeviceStatus {
        DeviceStatus {
            wifi: WifiStatus::Unsupported,
            battery: BatteryStatus::Unsupported,
        }
    }
    fn metadata(&self) -> Capabilities {
        Capabilities {
            management: false,
            registry_only: false,
            preview: None,
        }
    }
    #[cfg(feature = "device")]
    fn management(&self) -> Result<&dyn omnipotent_sync::device::ManagementApi> {
        Err(Error::Unsupported)
    }
}
fn tag(model: &str) -> [u8; 8] {
    bundle::Header::new(1, 1, model, 0, 0).model_tag()
}

#[test]
fn mismatched_indexes_remain_readable_and_mixed_queries_report_omissions() {
    let backend = Library {
        objects: vec![fixture("test/model@one"), fixture("test/model@two")],
        model: tag("test/model@one"),
    };
    let mut workspace = Box::new(Work::NEW);
    let mut cache = vec![0; 1024 * 1024];
    let mut arena = vec![0; 2 * 1024 * 1024];
    let mut app = App::new(
        backend,
        Search::embedded(&mut workspace, &mut cache, &mut arena, || 0),
        0,
    );
    assert_eq!(
        app.article("index-1", 1, DocumentId(0))
            .unwrap()
            .unwrap()
            .title,
        "One"
    );
    let result = app
        .search(SearchQuery {
            embedding: vec![1; 256],
        })
        .unwrap();
    assert_eq!(result.omitted.len(), 1);
    assert_eq!(result.omitted[0].bundle, "index-1");
    assert_eq!(result.omitted[0].reason, "incompatible_encoder");
    assert!(!result.hits.is_empty());
    assert!(result.hits.iter().all(|hit| hit.bundle == "index-0"));
    app.backend.model = [0; 8];
    assert_eq!(
        app.search(SearchQuery {
            embedding: vec![1; 256]
        })
        .unwrap()
        .omitted
        .len(),
        2
    );
    app.backend.model = tag("test/model@two");
    let result = app
        .search(SearchQuery {
            embedding: vec![1; 256],
        })
        .unwrap();
    assert_eq!(result.omitted[0].bundle, "index-0");
    assert!(!result.hits.is_empty());
    assert!(result.hits.iter().all(|hit| hit.bundle == "index-1"));
    // A bad dictionary must fail even for an omitted model, not masquerade as a mismatch.
    *app.backend.objects[0].last_mut().unwrap() ^= 1;
    assert!(matches!(
        app.search(SearchQuery {
            embedding: vec![1; 256]
        }),
        Err(Error::Integrity)
    ));
}

#[test]
fn search_identity_and_taxonomy_are_verified_embedded_projections() {
    let mut bytes = fixture("test/model@one");
    let mut manifest = omnipotent_format::Manifest {
        id: "example".into(),
        title: "Example".into(),
        kind: "publisher.article".into(),
        creator: None,
        description: None,
        tags: vec![],
        provenance: Provenance::default(),
        subjects: vec!["science".into(), "publisher.custom".into()],
        geography: vec!["iso3166:GB".into()],
        search: Some(omnipotent_format::SearchRequirement {
            embedding_model: "test/model".into(),
            revision: "one".into(),
        }),
    };
    manifest.write(&mut bytes).unwrap();
    let summary = CollectionSummary::from_object("example", &bytes)
        .unwrap()
        .unwrap();
    assert_eq!(summary.search, manifest.search);
    assert_eq!(summary.subjects, manifest.subjects);
    assert_eq!(summary.geography, manifest.geography);
    manifest.search.as_mut().unwrap().revision = "two".into();
    manifest.write(&mut bytes).unwrap();
    assert!(matches!(
        CollectionSummary::from_object("example", &bytes),
        Err(Error::Conflict)
    ));
}

struct Store {
    part: Vec<u8>,
    active: bool,
    slots: [[u8; omnipotent_sync::SLOT]; 2],
}
impl omnipotent_sync::Store for Store {
    fn slots(&mut self, _: &omnipotent_sync::Hash) -> Result<[[u8; omnipotent_sync::SLOT]; 2]> {
        Ok(self.slots)
    }
    fn available(&self) -> Result<u64> {
        Ok(u64::MAX)
    }
    fn staged_len(&self, _: &omnipotent_sync::Hash) -> Result<u64> {
        Ok(self.part.len() as u64)
    }
    fn read(&mut self, _: &omnipotent_sync::Hash, at: u64, dst: &mut [u8]) -> Result<usize> {
        dst.copy_from_slice(&self.part[at as usize..at as usize + dst.len()]);
        Ok(dst.len())
    }
    fn append(&mut self, _: &omnipotent_sync::Hash, at: u64, bytes: &[u8]) -> Result<()> {
        assert_eq!(at, self.part.len() as u64);
        self.part.extend(bytes);
        Ok(())
    }
    fn discard_staging(&mut self, _: &omnipotent_sync::Hash) -> Result<()> {
        self.part.clear();
        Ok(())
    }
    fn promote(&mut self, _: &omnipotent_sync::Hash) -> Result<()> {
        self.active = true;
        Ok(())
    }
    fn commit(
        &mut self,
        _: &omnipotent_sync::Hash,
        slot: usize,
        bytes: &[u8; omnipotent_sync::SLOT],
    ) -> Result<()> {
        self.slots[slot] = *bytes;
        Ok(())
    }
}
struct Remote<'a>(&'a [u8], usize);
impl omnipotent_sync::Remote for Remote<'_> {
    async fn open(&mut self, _: &str, at: u64, _: u64) -> Result<()> {
        self.1 = at as usize;
        Ok(())
    }
    async fn read(&mut self, dst: &mut [u8]) -> Result<usize> {
        let n = dst.len().min(self.0.len() - self.1);
        dst[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
        self.1 += n;
        Ok(n)
    }
}
#[test]
fn signed_install_ignores_selected_encoder_but_rejects_digest_and_metadata_conflicts() {
    use ed25519_dalek::{Signer, SigningKey};
    use omnipotent_sync::{Index, Release, SignedIndex, Subscription, hex, install};
    let key = SigningKey::from_bytes(&[41; 32]);
    let pin = key.verifying_key().to_bytes();
    let object = fixture("test/model@one");
    let release = Release {
        id: "example".into(),
        generation: 1,
        bytes: object.len() as u64,
        sha256: hex(&sha256(&object)),
        format: "omnibin".into(),
        summary: None,
        proof: None,
    };
    let sub = Subscription {
        id: release.id.clone(),
        publisher: hex(&pin),
        pinned: None,
    };
    let signed = |release| {
        let index = Index {
            version: 1,
            publisher: hex(&pin),
            sequence: 1,
            collections: vec![release],
            pages: vec![],
        };
        let signature = hex(&key.sign(&index.message().unwrap()).to_bytes());
        SignedIndex::verify(
            &serde_json::to_vec(&SignedIndex { index, signature }).unwrap(),
            &pin,
        )
        .unwrap()
    };
    let attempt = |object: &[u8], release| {
        let index = signed(release);
        let mut store = Store {
            part: vec![],
            active: false,
            slots: [[0; omnipotent_sync::SLOT]; 2],
        };
        let result = embassy_futures::block_on(install(
            &mut store,
            &mut Remote(object, 0),
            &sub,
            &index,
            &[0; 8],
            &mut [0; 8192],
        ));
        (result, store.active)
    };
    assert_eq!(attempt(&object, release.clone()), (Ok(true), true));
    let mut corrupt = object.clone();
    *corrupt.last_mut().unwrap() ^= 1;
    assert_eq!(
        attempt(&corrupt, release.clone()),
        (Err(Error::Integrity), false)
    );
    let mut inconsistent = release;
    inconsistent.summary = Some(CollectionSummary {
        title: "Not embedded".into(),
        kind: "article".into(),
        ..Default::default()
    });
    assert_eq!(
        attempt(&object, inconsistent),
        (Err(Error::Conflict), false)
    );
}
