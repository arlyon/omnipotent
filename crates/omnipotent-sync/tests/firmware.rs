use ed25519_dalek::{Signer, SigningKey};
use embassy_futures::block_on;
use embedded_io_async::{ErrorKind, ErrorType, Read, Write};
use omnipotent_sync::{
    Active, Error, Hash, Index, Release, Result, SLOT, SignedIndex, Store, Subscription, Watch,
    hex, install, lan::Lan, sha256,
};

struct Socket<'a> {
    bytes: &'a [u8],
    sent: &'a mut Vec<u8>,
    chunk: usize,
}
impl ErrorType for Socket<'_> {
    type Error = ErrorKind;
}
impl Read for Socket<'_> {
    async fn read(&mut self, out: &mut [u8]) -> core::result::Result<usize, ErrorKind> {
        let n = out.len().min(self.chunk).min(self.bytes.len());
        out[..n].copy_from_slice(&self.bytes[..n]);
        self.bytes = &self.bytes[n..];
        Ok(n)
    }
}
impl Write for Socket<'_> {
    async fn flush(&mut self) -> core::result::Result<(), ErrorKind> {
        Ok(())
    }
    async fn write(&mut self, data: &[u8]) -> core::result::Result<usize, ErrorKind> {
        self.sent.extend_from_slice(data);
        Ok(data.len())
    }
}
fn lan<'a>(bytes: &'a [u8], sent: &'a mut Vec<u8>, chunk: usize) -> Lan<Socket<'a>> {
    Lan::new(
        Socket { bytes, sent, chunk },
        "192.168.1.3:8000".parse().unwrap(),
    )
    .unwrap()
}
struct Card {
    free: u64,
    part: Vec<u8>,
    object: Vec<u8>,
    slots: [[u8; SLOT]; 2],
}
impl Store for Card {
    fn slots(&mut self, _: &Hash) -> Result<[[u8; SLOT]; 2]> {
        Ok(self.slots)
    }
    fn available(&self) -> Result<u64> {
        Ok(self.free)
    }
    fn staged_len(&self, _: &Hash) -> Result<u64> {
        Ok(self.part.len() as u64)
    }
    fn read(&mut self, _: &Hash, offset: u64, dst: &mut [u8]) -> Result<usize> {
        dst.copy_from_slice(&self.part[offset as usize..][..dst.len()]);
        Ok(dst.len())
    }
    fn append(&mut self, _: &Hash, offset: u64, bytes: &[u8]) -> Result<()> {
        assert_eq!(self.part.len() as u64, offset);
        self.part.extend_from_slice(bytes);
        Ok(())
    }
    fn discard_staging(&mut self, _: &Hash) -> Result<()> {
        self.part.clear();
        Ok(())
    }
    fn promote(&mut self, d: &Hash) -> Result<()> {
        assert_eq!(&sha256(&self.part), d);
        self.object = core::mem::take(&mut self.part);
        Ok(())
    }
    fn commit(&mut self, _: &Hash, slot: usize, data: &[u8; SLOT]) -> Result<()> {
        assert!(!self.object.is_empty());
        self.slots[slot] = *data;
        Ok(())
    }
}
#[test]
fn firmware_does_not_install_superseded_text_layouts() {
    let pin = [0; 32];
    let model = [0; 8];
    let sub = Subscription {
        publisher: hex(&pin),
        id: "wikipedia-preview".into(),
        pinned: None,
    };
    let release = Release {
        id: sub.id.clone(),
        generation: 1,
        bytes: 1 << 20,
        sha256: hex(&[0; 32]),
        format: "omnibin-v2".into(),
        model_tag: Some(hex(&model)),
        summary: None,
        proof: None,
    };
    let mut card = Card {
        free: release.bytes,
        part: vec![],
        object: vec![],
        slots: [[0; SLOT]; 2],
    };
    assert_eq!(
        omnipotent_sync::needed(&mut card, &sub, &release, &model),
        Err(Error::Unsupported)
    );
}

#[test]
fn embedded_http_to_pointer() {
    let key = SigningKey::from_bytes(&[17; 32]);
    let pin = key.verifying_key().to_bytes();
    let sub = Subscription {
        publisher: hex(&pin),
        id: "map".into(),
        pinned: None,
    };
    let mut object = [0; 256];
    object[..8].copy_from_slice(b"PMTiles\x03");
    object[8] = 127;
    object[16] = 5;
    object[56] = 132;
    object[64] = 124;
    object[97..102].copy_from_slice(&[1, 1, 1, 0, 1]);
    let mut wrapped =
        omnipotent_format::pmtiles::wrap("map", &object, object.len() as u64, false).unwrap();
    wrapped.extend(object);
    let object = wrapped;
    let size = object.len();
    let mut index = Index {
        pages: vec![],
        version: 1,
        publisher: hex(&pin),
        sequence: 1,
        collections: vec![Release {
            id: sub.id.clone(),
            generation: 1,
            bytes: size as u64,
            sha256: hex(&sha256(&object)),
            format: "pmtiles-v3".into(),
            model_tag: None,
            proof: None,
            summary: omnipotent_sync::CollectionSummary::from_object("map", &object).unwrap(),
        }],
    };
    assert_eq!(index.message(), Err(Error::Unsupported));
    index.collections[0].format = "omnibin".into();
    let signature = hex(&key.sign(&index.message().unwrap()).to_bytes());
    let body = serde_json::to_vec(&SignedIndex { index, signature }).unwrap();
    let mut reply = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"v1\"\r\n\r\n",
        body.len()
    )
    .into_bytes();
    reply.extend(body);
    let mut watch = Watch::default();
    let mut sent = vec![];
    use omnipotent_sync::lan::Endpoint;
    let endpoint = Endpoint::parse("https://example.org:8443/archive/en/index.json").unwrap();
    assert_eq!(endpoint.base, "https://example.org:8443/archive/en");
    assert_eq!(endpoint.host, "example.org");
    assert_eq!(endpoint.port, 8443);
    for invalid in [
        "https://bad@site/index.json",
        "https://example.org/a\r\nHeader",
        "https://example.org/../b",
        "https://bad:0/",
        "file:///tmp/book",
        "http://example.org",
    ] {
        assert!(Endpoint::parse(invalid).is_err(), "{invalid}");
    }
    let connection = Lan::connected(
        Socket {
            bytes: &reply,
            sent: &mut sent,
            chunk: 1,
        },
        &endpoint,
    );
    let first = block_on(connection.observe(None, &mut Watch::default(), 4096)).unwrap();
    assert!(sent.starts_with(b"GET /archive/en/index.json HTTP/1.1\r\nHost: example.org:8443\r\n"));
    sent.clear();
    let index = block_on(lan(&reply, &mut sent, 1).poll(&pin, &mut watch, 4096)).unwrap();
    assert_eq!(index, first);
    sent.clear();
    assert_eq!(
        block_on(lan(b"HTTP/1.1 304 Same\r\n\r\n", &mut sent, 256).poll(&pin, &mut watch, 4096))
            .unwrap(),
        index
    );
    assert!(
        String::from_utf8(sent)
            .unwrap()
            .contains("If-None-Match: \"v1\"")
    );
    let mut card = Card {
        free: 0,
        part: vec![],
        object: vec![],
        slots: [[0; SLOT]; 2],
    };
    let attempt = |card: &mut Card, bytes: &[u8]| {
        let mut sent = vec![];
        let result = block_on(install(
            card,
            &mut lan(bytes, &mut sent, 256),
            &sub,
            &index,
            &[0; 8],
            &mut [0; 128],
        ));
        (result, String::from_utf8(sent).unwrap())
    };
    assert_eq!(attempt(&mut card, b""), (Err(Error::Space), String::new()));
    card.free = size as u64;
    let mut partial = format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\n\r\n").into_bytes();
    partial.extend(&object[..100]);
    assert_eq!(attempt(&mut card, &partial).0, Err(Error::Interrupted));
    assert_eq!(card.part.len(), 100);
    assert_eq!(attempt(&mut card, &partial).0, Err(Error::Invalid));
    assert_eq!(card.slots, [[0; SLOT]; 2]);
    let mut rest = format!(
        "HTTP/1.1 206 Partial\r\nContent-Length: {}\r\nContent-Range: bytes 100-{}/{size}\r\n\r\n",
        size - 100,
        size - 1
    )
    .into_bytes();
    rest.extend(&object[100..]);
    let (result, request) = attempt(&mut card, &rest);
    assert_eq!(result, Ok(true));
    assert!(request.contains("Range: bytes=100-"));
    assert_eq!(
        Active::recover(&sub.scope().unwrap(), &card.slots)
            .unwrap()
            .digest,
        sha256(&object)
    );
    assert_eq!(attempt(&mut card, b""), (Ok(false), String::new()));

    // Even a valid publisher signature cannot substitute different catalogue
    // metadata for the manifest in a verified object.
    let mut wrong = index.into_index();
    wrong.collections[0].summary.as_mut().unwrap().title = "Other".into();
    let signature = hex(&key.sign(&wrong.message().unwrap()).to_bytes());
    let signed = SignedIndex {
        index: wrong,
        signature,
    };
    let wrong = SignedIndex::verify(&serde_json::to_vec(&signed).unwrap(), &pin).unwrap();
    let mut fresh = Card {
        free: size as u64,
        part: object,
        object: vec![],
        slots: [[0; SLOT]; 2],
    };
    let mut sent = vec![];
    let result = block_on(install(
        &mut fresh,
        &mut lan(&[], &mut sent, 256),
        &sub,
        &wrong,
        &[0; 8],
        &mut [0; 128],
    ));
    assert_eq!(result, Err(Error::Conflict));
    assert!(fresh.part.is_empty() && fresh.object.is_empty());
    assert_eq!(fresh.slots, [[0; SLOT]; 2]);
}
