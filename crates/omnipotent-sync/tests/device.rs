#![cfg(feature = "device")]
use ed25519_dalek::{Signer, SigningKey};
use embassy_futures::block_on;
use embedded_io_async::{ErrorKind, ErrorType, Read, Write};
use omnipotent_index::Work;
use omnipotent_sync::{
    Error, Index, Release, Remote, Result, SignedIndex, Verified, Watch,
    device::{
        Device, Network, Source,
        flash::{Flash, SECTOR},
    },
    hex,
    library::{App, Search},
    sha256,
};
use serde_json::{Value, json};
use std::{cell::Cell, rc::Rc};

const CAP: usize = 31 * 1024 * 1024;
struct Nor {
    data: Vec<u8>,
    tear: Rc<Cell<bool>>,
    reads: Rc<Cell<usize>>,
}
impl Nor {
    fn blank() -> Self {
        Self {
            data: vec![0xff; CAP],
            tear: Rc::new(Cell::new(false)),
            reads: Rc::new(Cell::new(0)),
        }
    }
}
impl Flash for Nor {
    fn chip_and_firmware_bytes(&self) -> Option<(usize, usize)> {
        Some((32 * 1024 * 1024, 900 * 1024))
    }
    fn capacity(&self) -> usize {
        self.data.len()
    }
    fn read(&mut self, at: usize, dst: &mut [u8]) -> Result<()> {
        self.reads.set(self.reads.get() + 1);
        dst.copy_from_slice(&self.data[at..at + dst.len()]);
        Ok(())
    }
    fn replace(&mut self, at: usize, src: &[u8; SECTOR]) -> Result<()> {
        assert_eq!(at % SECTOR, 0);
        let page = &mut self.data[at..at + SECTOR];
        page.fill(0xff);
        if at < 32768 && self.tear.replace(false) {
            page[..26].copy_from_slice(&src[..26]);
            return Err(Error::Io);
        }
        page.copy_from_slice(src);
        Ok(())
    }
}
struct Net {
    source: Source,
    root: Vec<u8>,
    object: Rc<Vec<u8>>,
    cut: usize,
    offset: Rc<Cell<usize>>,
    corrupt: bool,
}
impl Net {
    fn new(generation: u64, size: usize) -> Self {
        Self::archive(generation, size, "pmtiles-v3", 1)
    }
    fn archive(generation: u64, size: usize, format: &str, tile_type: u8) -> Self {
        let key = SigningKey::from_bytes(&[73; 32]);
        let publisher = hex(key.verifying_key().as_bytes());
        let source = Source {
            id: "test".into(),
            publisher: publisher.clone(),
            url: "http://192.168.1.2:8000".into(),
        };
        let mut bytes = vec![0; size];
        bytes[..8].copy_from_slice(b"PMTiles\x03");
        bytes[8] = 127;
        bytes[16] = 5;
        bytes[56] = 132;
        bytes[64..72].copy_from_slice(&((size - 132) as u64).to_le_bytes());
        bytes[97..102].copy_from_slice(&[1, 1, tile_type, 0, 1]);
        bytes[127..132].copy_from_slice(&[1, 0, 1, 1, 1]);
        for (i, p) in bytes[132..].chunks_mut(SECTOR).enumerate() {
            p.fill((i as u8).wrapping_add(generation as u8));
        }
        if tile_type == 4 {
            // Solid sea-level Terrarium tile: lossless 512x512 RGB(128,0,0).
            let webp=b"RIFF,\0\0\0WEBPVP8L \0\0\0/\xff\xc1\x7f\0\x07\x10\x05\x8c\xfe\x07\x04\x02\xc9\xfe\xde3\x14\xd1\xff\x8c\xff\xfc\xe7?\xff\xf9\xcf\x7f\xfe\xf3\x7f";
            bytes[130] = webp.len() as u8;
            bytes[132..132 + webp.len()].copy_from_slice(webp);
        }
        let terrain = format == omnipotent_format::pmtiles::TERRARIUM;
        let mut declared = bytes[..127].to_vec();
        declared[99] = if terrain { 4 } else { 1 };
        let mut wrapped =
            omnipotent_format::pmtiles::wrap("world", &declared, size as u64, terrain).unwrap();
        let payload = wrapped.len();
        wrapped.extend(bytes);
        // Sign the advertised layout, then simulate a lying tile type on disk.
        wrapped[payload + 99] = declared[99];
        let summary = omnipotent_sync::CollectionSummary::from_object("world", &wrapped).unwrap();
        wrapped[payload + 99] = tile_type;
        let bytes = wrapped;
        let size = bytes.len();
        let release = Release {
            proof: None,
            id: "world".into(),
            generation,
            bytes: size as u64,
            sha256: hex(&sha256(&bytes)),
            format: "omnibin".into(),

            summary,
        };
        let index = Index {
            pages: vec![],
            version: 1,
            publisher,
            sequence: generation,
            collections: vec![release],
        };
        let signature = hex(&key.sign(&index.message().unwrap()).to_bytes());
        let root = serde_json::to_vec(&SignedIndex { index, signature }).unwrap();
        Self {
            source,
            root,
            object: Rc::new(bytes),
            cut: size,
            offset: Rc::new(Cell::new(0)),
            corrupt: false,
        }
    }
    fn device(&self, nor: Nor) -> Device<Nor> {
        Device::open(
            nor,
            || Ok([43; 32]),
            [0; 8],
            || {
                use omnipotent_sync::api::*;
                DeviceStatus {
                    wifi: WifiStatus::Connected { dbm: Some(-61) },
                    battery: BatteryStatus::NotPresent,
                }
            },
        )
        .unwrap()
    }
}
struct Body {
    data: Rc<Vec<u8>>,
    cursor: usize,
    cut: usize,
    offset: Rc<Cell<usize>>,
    corrupt: bool,
}
impl Remote for Body {
    async fn open(&mut self, _: &str, offset: u64, _: u64) -> Result<()> {
        self.cursor = offset as usize;
        self.offset.set(self.cursor);
        Ok(())
    }
    async fn read(&mut self, dst: &mut [u8]) -> Result<usize> {
        let n = dst
            .len()
            .min(self.cut.saturating_sub(self.cursor))
            .min(3041);
        dst[..n].copy_from_slice(&self.data[self.cursor..self.cursor + n]);
        self.cursor += n;
        if self.corrupt && n > 0 {
            dst[0] ^= 1;
        }
        Ok(n)
    }
}
impl Network for Net {
    type Body<'a> = Body;
    async fn poll(
        &mut self,
        _: &str,
        publisher: Option<&str>,
        watch: &mut Watch,
    ) -> Result<Verified> {
        watch.observe(publisher, Some((None, self.root.clone())))
    }
    async fn body(&mut self, _: &Source) -> Result<Body> {
        Ok(Body {
            data: self.object.clone(),
            cursor: 0,
            cut: self.cut,
            offset: self.offset.clone(),
            corrupt: self.corrupt,
        })
    }
}
#[test]
fn catalogue_pages_scale_beyond_the_flat_directory_ceiling() {
    use omnipotent_sync::MAX_INDEX;
    let net = Net::new(1, 4096);
    let mut index = serde_json::from_slice::<SignedIndex>(&net.root)
        .unwrap()
        .index;
    let example = index.collections.pop().unwrap();
    let key = SigningKey::from_bytes(&[73; 32]);
    for count in [100, 1000, 10_000, 20_000] {
        index.collections = (0..count)
            .map(|i| Release {
                id: format!("region-{i:05}-terrain"),
                ..example.clone()
            })
            .collect();
        let mut pages = std::collections::BTreeMap::new();
        let signed = index
            .publish(
                |page, bytes| {
                    assert!(pages.insert(page.path(), bytes.to_vec()).is_none());
                    Ok(())
                },
                |message| key.sign(message).to_bytes(),
            )
            .unwrap();
        let root = SignedIndex::verify(&signed, key.verifying_key().as_bytes()).unwrap();
        assert!(signed.len() <= MAX_INDEX);
        assert_eq!(root.pages.len(), pages.len());
        let largest = pages.values().map(Vec::len).max().unwrap_or(0);
        eprintln!(
            "{count} rows: {} root bytes, {} pages, {largest} largest page",
            signed.len(),
            pages.len()
        );
        if count == 20_000 {
            assert!(largest > MAX_INDEX);
        }
        let restored = root
            .hydrate(|page| pages.remove(&page.path()).ok_or(Error::NotFound))
            .unwrap();
        assert_eq!(restored.collections, index.collections);
        assert!(pages.is_empty());
    }
}

#[test]
fn paged_catalogue_survives_reboot_without_materialising_the_entire_index() {
    use omnipotent_sync::{MAX_INDEX, discovery::Member, library::Backend};
    let mut net = Net::new(1, 4096);
    let mut index = serde_json::from_slice::<SignedIndex>(&net.root)
        .unwrap()
        .index;
    let example = index.collections.pop().unwrap();
    index.collections = (0..1000)
        .map(|i| Release {
            id: format!("map-{i:04}"),
            ..example.clone()
        })
        .collect();
    let mut pages = std::collections::VecDeque::new();
    let root = index
        .paginate(|p, bytes| {
            assert_eq!(p.bytes, bytes.len());
            assert!(bytes.len() <= MAX_INDEX);
            pages.push_back(bytes.to_vec());
            Ok(())
        })
        .unwrap();
    let key = SigningKey::from_bytes(&[73; 32]);
    let signature = hex(&key.sign(&root.message().unwrap()).to_bytes());
    net.root = serde_json::to_vec(&SignedIndex {
        index: root,
        signature,
    })
    .unwrap();
    assert!(net.root.len() <= MAX_INDEX);
    let root = SignedIndex::verify(&net.root, key.verifying_key().as_bytes()).unwrap();
    assert!(root.pages.len() > 1);
    assert_eq!(root.page(0, &pages[1]), Err(Error::Integrity));
    struct Pages<'a>(&'a mut Net, std::collections::VecDeque<Vec<u8>>);
    impl Network for Pages<'_> {
        type Body<'a>
            = Body
        where
            Self: 'a;
        async fn poll(
            &mut self,
            url: &str,
            publisher: Option<&str>,
            watch: &mut Watch,
        ) -> Result<Verified> {
            self.0.poll(url, publisher, watch).await
        }
        async fn body(&mut self, s: &Source) -> Result<Body> {
            let mut body = self.0.body(s).await?;
            body.data = Rc::new(self.1.pop_front().unwrap());
            body.cut = body.data.len();
            Ok(body)
        }
    }
    let d = net.device(Nor::blank());
    register(&d, &net);
    http(
        &d,
        "POST /library",
        json!({"action":"refresh","url":net.source.url}),
        200,
    );
    assert!(block_on(d.work(&mut Pages(&mut net, pages))));
    let flash = d.into_flash();
    let reads = flash.reads.clone();
    let d = net.device(flash);
    let mut device = &d;
    let mut count = 0;
    for position in 0..root.pages.len() {
        let page = device.catalog_page(position).unwrap();
        assert_eq!(page.pages, root.pages.len());
        assert!(page.available.len() < 1000);
        count += page.available.len();
    }
    assert_eq!(count, 1000);
    reads.set(0);
    let member = Member {
        publisher: net.source.publisher.clone(),
        id: "map-0999".into(),
    };
    let plan = device
        .selection(core::slice::from_ref(&member))
        .unwrap()
        .plan(vec![member])
        .unwrap();
    assert_eq!(plan.leaves.len(), 1);
    assert!(plan.fits);
    assert_eq!(
        reads.get(),
        2,
        "initial state plus the matching directory range"
    );
    use omnipotent_sync::{catalog::Action, downloads::Target};
    let items: Vec<_> = device
        .catalog_page(1)
        .unwrap()
        .available
        .iter()
        .rev()
        .map(|a| Target::new(&a.publisher, &a.release))
        .collect();
    assert!(items.len() > 5);
    reads.set(0);
    let state = device
        .catalog(Some(Action::Enqueue {
            items: items.clone(),
        }))
        .unwrap();
    assert_eq!(
        state
            .queue
            .items
            .iter()
            .map(|i| &i.target)
            .collect::<Vec<_>>(),
        items.iter().collect::<Vec<_>>()
    );
    // One lookup, two bank readback calls and the response's first page.
    assert_eq!(reads.get(), 4);
}

struct Wire(Vec<u8>, Vec<u8>);
impl ErrorType for Wire {
    type Error = ErrorKind;
}
impl Read for Wire {
    async fn read(&mut self, b: &mut [u8]) -> std::result::Result<usize, ErrorKind> {
        let n = b.len().min(self.0.len());
        b[..n].copy_from_slice(&self.0[..n]);
        self.0.drain(..n);
        Ok(n)
    }
}
impl Write for Wire {
    async fn write(&mut self, b: &[u8]) -> std::result::Result<usize, ErrorKind> {
        self.1.extend(b);
        Ok(b.len())
    }
    async fn flush(&mut self) -> std::result::Result<(), ErrorKind> {
        Ok(())
    }
}
fn http(d: &Device<Nor>, request: &str, body: Value, expect: u16) -> Value {
    request_from(d, request, body, expect, "")
}
fn request_from(d: &Device<Nor>, request: &str, body: Value, expect: u16, headers: &str) -> Value {
    let response = String::from_utf8(wire_request(d, request, body, headers)).unwrap();
    let (head, data) = response.split_once("\r\n\r\n").unwrap();
    assert_eq!(
        head.split_whitespace().nth(1).unwrap(),
        expect.to_string(),
        "{request}: {response}"
    );
    serde_json::from_str(data).unwrap()
}
fn wire_request(d: &Device<Nor>, request: &str, body: Value, headers: &str) -> Vec<u8> {
    let payload = if body.is_null() {
        String::new()
    } else {
        body.to_string()
    };
    wire_payload(d, request, &payload, headers)
}
fn wire_payload(d: &Device<Nor>, request: &str, payload: &str, headers: &str) -> Vec<u8> {
    let mut wire=Wire(format!("{request} HTTP/1.1\r\nHost: localhost\r\n{headers}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{payload}",payload.len()).into_bytes(),vec![]);
    let mut work = Box::new(Work::NEW);
    let mut cache = [0; 16384];
    let mut h = App::new(d, Search::embedded(&mut work, &mut cache, &mut [], || 0), 0);
    block_on(nanofish::handle_http_stream_connection_with_sizes::<
        _,
        _,
        4096,
        1024,
    >(&mut wire, &mut h))
    .unwrap();
    wire.1
}

#[test]
fn terrain_is_explicit_and_mismatched_tile_kinds_never_activate() {
    use omnipotent_format::pmtiles::TERRARIUM;
    let mut net = Net::archive(1, 4096, TERRARIUM, 4);
    let device = net.device(Nor::blank());
    register(&device, &net);
    refresh(&device, &mut net);
    download(&device, &mut net);
    assert_eq!(
        http(&device, "GET /maps", Value::Null, 200)[0]["terrarium"],
        true
    );
    let bytes = wire_request(&device, "GET /tiles/world/1/0/0/0", Value::Null, "");
    let split = bytes.windows(4).position(|s| s == b"\r\n\r\n").unwrap() + 4;
    let headers = std::str::from_utf8(&bytes[..split]).unwrap().to_lowercase();
    assert!(headers.contains("image/webp") && !headers.contains("content-encoding"));
    let map = net.object.len() - 4096;
    assert_eq!(&bytes[split..], &net.object[map + 132..map + 184]);
    for (generation, format, kind) in [(2, TERRARIUM, 1), (3, "pmtiles-v3", 4)] {
        let mut bad = Net::archive(generation, 4096, format, kind);
        refresh(&device, &mut bad);
        download(&device, &mut bad);
        assert_eq!(device.installed()[0].release.generation, 1);
        let state = http(&device, "GET /library", Value::Null, 200);
        assert!(state["queue"]["items"][0]["error"].is_string());
        http(
            &device,
            "POST /library",
            json!({"action":"clear_queue"}),
            200,
        );
        assert_eq!(
            http(&device, "GET /library", Value::Null, 200)["partial"],
            0
        );
    }
}

#[test]
fn map_tiles_only_serve_active_exact_generations() {
    let mut net = Net::new(255, 4096);
    let device = net.device(Nor::blank());
    register(&device, &net);
    refresh(&device, &mut net);
    assert_eq!(http(&device, "GET /maps", Value::Null, 200), json!([]));
    download(&device, &mut net);
    let device = net.device(device.into_flash());
    let maps = http(&device, "GET /maps", Value::Null, 200);
    assert_eq!(maps[0]["generation"], 255);
    assert_eq!(maps[0]["id"], "world");
    let response = wire_request(&device, "GET /tiles/world/255/0/0/0", Value::Null, "");
    let body = response.windows(4).position(|s| s == b"\r\n\r\n").unwrap() + 4;
    let head = std::str::from_utf8(&response[..body]).unwrap();
    assert!(head.contains("application/vnd.mapbox-vector-tile"));
    assert_eq!(&response[body..], &[255]);
    for path in [
        "world/254/0/0/0",
        "world/255/0/1/0",
        "other/255/0/0/0",
        "world/255/1/0/0",
        "world/255/255/0/0",
    ] {
        http(&device, &format!("GET /tiles/{path}"), Value::Null, 404);
    }
}
#[test]
fn offline_peer_preserves_publisher_and_obeys_persistent_sharing_switch() {
    let mut net = Net::new(1, 8192);
    let key = SigningKey::from_bytes(&[73; 32]);
    let mut root = serde_json::from_slice::<SignedIndex>(&net.root)
        .unwrap()
        .index;
    let publisher = root.publisher.clone();
    let r = &mut root.collections[0];
    let path = format!("GET /{}", r.path().unwrap());
    r.proof = Some(omnipotent_sync::inventory::Proof {
        publisher: publisher.clone(),
        redistributable: true,
        signature: hex(&key
            .sign(&r.signing_message(&publisher, true).unwrap())
            .to_bytes()),
    });
    net.root = root
        .publish(|_, _| Ok(()), |msg| key.sign(msg).to_bytes())
        .unwrap();
    let a = net.device(Nor::blank());
    register(&a, &net);
    refresh(&a, &mut net);
    download(&a, &mut net);
    let a = net.device(a.into_flash());
    let body = |path: &str, headers: &str| {
        let raw = wire_request(&a, path, Value::Null, headers);
        let start = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        raw[start..].to_vec()
    };
    net.root = body("GET /index.json", "");
    net.source.publisher = hex(SigningKey::from_bytes(&[43; 32]).verifying_key().as_bytes());
    assert_ne!(net.source.publisher, publisher);
    assert_eq!(body(&path, "Range: bytes=19-31\r\n"), net.object[19..32]);
    net.object = Rc::new(body(&path, ""));
    let b = Device::open(Nor::blank(), || Ok([44; 32]), [0; 8], || unreachable!()).unwrap();
    register(&b, &net);
    refresh(&b, &mut net);
    download(&b, &mut net);
    assert_eq!(b.installed()[0].publisher, publisher);
    assert_eq!(b.installed()[0].release, root.collections[0]);
    let res = http(
        &a,
        "POST /library",
        json!({"action":"sharing","enabled":false}),
        200,
    );
    assert_eq!(res["sharing"], false);
    let a = net.device(a.into_flash());
    for route in [
        "GET /index.json",
        &path,
        &format!("GET /pages/{}.json", "0".repeat(64)),
    ] {
        http(&a, route, Value::Null, 404);
    }
    assert_eq!(a.installed()[0].release, root.collections[0]);
    http(
        &a,
        "POST /library",
        json!({"action":"sharing","enabled":true}),
        200,
    );
    assert_eq!(
        http(&a, "GET /index.json", Value::Null, 200)["index"]["publisher"],
        net.source.publisher
    );
}
fn register(d: &Device<Nor>, net: &Net) {
    http(d, "POST /indexes", json!(net.source), 201);
}
fn refresh(d: &Device<Nor>, net: &mut Net) {
    http(d, "POST /indexes/test/refresh", Value::Null, 202);
    assert!(block_on(d.work(net)));
}
fn download(d: &Device<Nor>, net: &mut Net) {
    http(d, "POST /bundles/world/download", Value::Null, 202);
    assert!(block_on(d.work(net)));
}
#[test]
fn historical_installation_survives_reboot_and_upgrade_without_relaying_old_proofs() {
    let mut net = Net::new(1, 8192);
    let d = net.device(Nor::blank());
    register(&d, &net);
    refresh(&d, &mut net);
    download(&d, &mut net);
    let mut nor = d.into_flash();
    let mut converted = 0;
    for bank in nor.data[..32768].chunks_exact_mut(16384) {
        let n = u32::from_le_bytes(bank[12..16].try_into().unwrap()) as usize;
        let mut root: Value = serde_json::from_slice(&bank[48..48 + n]).unwrap();
        for item in root["active"].as_array_mut().unwrap() {
            item["release"]["model_tag"] = Value::Null;
            converted += 1;
        }
        let body = serde_json::to_vec(&root).unwrap();
        bank[12..16].copy_from_slice(&(body.len() as u32).to_le_bytes());
        bank[48..48 + body.len()].copy_from_slice(&body);
        let digest = sha256(&[&bank[..16], &body].concat());
        bank[16..48].copy_from_slice(&digest);
    }
    assert!(converted > 0);
    let d = net.device(nor);
    assert_eq!(d.installed()[0].release.generation, 1);
    assert!(!d.installed()[0].release.shareable());
    let mut next = Net::new(2, 8192);
    refresh(&d, &mut next);
    download(&d, &mut next);
    assert_eq!(
        next.device(d.into_flash()).installed()[0]
            .release
            .generation,
        2
    );
}
fn areas(count: usize, size: usize) -> (Net, Vec<Rc<Vec<u8>>>) {
    use omnipotent_sync::CollectionSummary;
    let mut net = Net::new(1, size);
    let mut index = serde_json::from_slice::<SignedIndex>(&net.root)
        .unwrap()
        .index;
    let template = index.collections.pop().unwrap();
    let key = SigningKey::from_bytes(&[73; 32]);
    let mut files = Vec::new();
    for n in 0..count {
        let mut bytes = net.object.as_ref().clone();
        let mut m = omnipotent_format::Manifest::read(&bytes).unwrap().unwrap();
        m.id = format!("area-{n}");
        m.title = m.id.clone();
        m.write(&mut bytes).unwrap();
        index.collections.push(Release {
            sha256: hex(&sha256(&bytes)),
            summary: CollectionSummary::from_object(&m.id, &bytes).unwrap(),
            id: m.id,
            ..template.clone()
        });
        files.push(Rc::new(bytes));
    }
    let signature = hex(&key.sign(&index.message().unwrap()).to_bytes());
    net.root = serde_json::to_vec(&SignedIndex { index, signature }).unwrap();
    (net, files)
}
#[test]
fn durable_queue_deduplicates_reorders_and_continues_past_interrupted_transfers() {
    let (mut net, files) = areas(4, 40000);
    let d = net.device(Nor::blank());
    register(&d, &net);
    refresh(&d, &mut net);
    let targets:Vec<_>=serde_json::from_slice::<SignedIndex>(&net.root).unwrap().index.collections.into_iter().map(|r|json!({"id":r.id,"publisher":net.source.publisher,"generation":r.generation,"sha256":r.sha256})).collect();
    let post = |device: &Device<Nor>, action: Value| http(device, "POST /library", action, 200);
    let mut stale = targets[1].clone();
    stale["generation"] = json!(2);
    http(
        &d,
        "POST /library",
        json!({"action":"enqueue","items":[targets[0],stale]}),
        409,
    );
    let paused = post(&d, json!({"action":"pause_queue","paused":true}));
    assert_eq!(paused["queue"]["items"], json!([]));
    post(&d, json!({"action":"enqueue","items":targets}));
    let s = post(
        &d,
        json!({"action":"enqueue","items":[targets[1],targets[0]]}),
    );
    assert_eq!(s["queue"]["items"].as_array().unwrap().len(), 4);
    assert_eq!(
        s["queue"]["reserved"],
        4 * files[0].len().next_multiple_of(SECTOR)
    );
    post(
        &d,
        json!({"action":"edit_download","target":targets[1],"operation":"earlier"}),
    );
    post(
        &d,
        json!({"action":"edit_download","target":targets[3],"operation":"remove"}),
    );
    let d = net.device(d.into_flash());
    assert!(!block_on(d.work(&mut net)));
    let s = post(&d, json!({"action":"pause_queue","paused":false}));
    assert_eq!(s["busy"], "area-1");
    net.object = files[1].clone();
    net.cut = 10000;
    assert!(block_on(d.work(&mut net)));
    let d = net.device(d.into_flash());
    net.object = files[0].clone();
    net.cut = net.object.len();
    assert!(block_on(d.work(&mut net)));
    assert_eq!(d.installed()[0].release.id, "area-0");
    let s = http(&d, "GET /library", Value::Null, 200);
    assert_eq!(s["partial"], 8192);
    assert_eq!(s["queue"]["items"][0]["progress"], 8192);
    assert!(s["queue"]["items"][0]["error"].is_string());
    net.object = files[2].clone();
    assert!(block_on(d.work(&mut net)));
    assert!(!block_on(d.work(&mut net)));
    let d = net.device(d.into_flash());
    post(
        &d,
        json!({"action":"edit_download","target":targets[1],"operation":"retry"}),
    );
    net.object = files[1].clone();
    assert!(block_on(d.work(&mut net)));
    assert_eq!(net.offset.get(), 8192);
    assert_eq!(d.installed().len(), 3);
    assert_eq!(
        http(&d, "GET /library", Value::Null, 200)["queue"]["items"],
        json!([])
    );
}
#[test]
fn queue_rejects_combined_space_and_never_substitutes_a_replacement() {
    let (mut net, _) = areas(2, 40000);
    let mut flash = Nor::blank();
    flash.data.truncate(24 * SECTOR);
    let d = net.device(flash);
    register(&d, &net);
    refresh(&d, &mut net);
    let state = http(&d, "GET /library", Value::Null, 200);
    let required = state["available"][0]["required"].as_u64().unwrap();
    assert!(
        required <= state["free"].as_u64().unwrap()
            && 2 * required > state["free"].as_u64().unwrap()
    );
    let targets:Vec<_>=state["available"].as_array().unwrap().iter().map(|a|json!({"publisher":a["publisher"],"id":a["release"]["id"],"generation":1,"sha256":a["release"]["sha256"]})).collect();
    http(
        &d,
        "POST /library",
        json!({"action":"enqueue","items":targets}),
        507,
    );
    assert!(
        http(&d, "GET /library", Value::Null, 200)["queue"]["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    http(
        &d,
        "POST /library",
        json!({"action":"pause_queue","paused":true}),
        200,
    );
    http(
        &d,
        "POST /library",
        json!({"action":"enqueue","items":[targets[0]]}),
        200,
    );
    let mut index = serde_json::from_slice::<SignedIndex>(&net.root)
        .unwrap()
        .index;
    index.sequence += 1;
    index.collections[0].generation += 1;
    let signature = hex(&SigningKey::from_bytes(&[73; 32])
        .sign(&index.message().unwrap())
        .to_bytes());
    net.root = serde_json::to_vec(&SignedIndex { index, signature }).unwrap();
    refresh(&d, &mut net);
    http(
        &d,
        "POST /library",
        json!({"action":"pause_queue","paused":false}),
        200,
    );
    assert!(block_on(d.work(&mut net)));
    assert!(d.installed().is_empty());
    let state = http(&d, "GET /library", Value::Null, 200);
    assert!(state["queue"]["items"][0]["error"].is_string());
    assert_eq!(state["queue"]["items"][0]["target"], targets[0]);
    assert_eq!(state["partial"], 0);
}
#[test]
fn enqueue_while_writing_preserves_durable_sector_and_active_transfer() {
    use std::task::{Context, Waker};
    let (mut net, files) = areas(2, 40000);
    let d = net.device(Nor::blank());
    register(&d, &net);
    refresh(&d, &mut net);
    let publisher = net.source.publisher.clone();
    let add = |n| {
        http(
            &d,
            "POST /library",
            json!({"action":"download","publisher":publisher,"id":format!("area-{n}")}),
            200,
        )
    };
    add(0);
    net.object = files[0].clone();
    {
        let mut worker = std::pin::pin!(d.work(&mut net));
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            assert!(worker.as_mut().poll(&mut cx).is_pending());
            let state = http(&d, "GET /library", Value::Null, 200);
            if state["transfer"]["bytes"]
                .as_u64()
                .is_some_and(|n| n > 8192)
            {
                break;
            }
        }
        let s = add(1);
        assert_eq!(s["queue"]["items"].as_array().unwrap().len(), 2);
    }
    let d = net.device(d.into_flash());
    assert!(block_on(d.work(&mut net)));
    assert_eq!(net.offset.get(), 8192);
    net.object = files[1].clone();
    assert!(block_on(d.work(&mut net)));
    assert_eq!(d.installed().len(), 2);
}
#[test]
fn external_queue_metadata_survives_torn_switch_growth_and_reclamation() {
    use omnipotent_sync::device::{Settings, flash::Volume};
    let settings = |count: usize| -> Settings {
        let items: Vec<_> = (0..count).map(|i| json!({
            "target":{"publisher":hex(&[42;32]),"id":format!("area-{i}"),"generation":1,"sha256":hex(&[5;32])},
            "bytes":4096,"paused":false,"error":null
        })).collect();
        serde_json::from_value(json!({"indexes":[],"subscriptions":[],"observed":[],
            "downloads":{"paused":true,"items":items}}))
        .unwrap()
    };
    let mut v = Volume::open(Nor::blank()).unwrap();
    let free = v.free().unwrap().0;
    v.configure(settings(1284)).unwrap();
    let remaining = v.free().unwrap().0;
    assert!(free - remaining > 2 * 16384);
    let mut v = Volume::open(v.into_flash()).unwrap();
    assert_eq!(
        serde_json::to_value(v.settings()).unwrap()["downloads"]["items"]
            .as_array()
            .unwrap()
            .len(),
        1284
    );
    v.configure(settings(1283)).unwrap();
    let nor = v.into_flash();
    nor.tear.set(true);
    let mut v = Volume::open(nor).unwrap();
    assert_eq!(v.configure(settings(2000)), Err(Error::Io));
    let mut v = Volume::open(v.into_flash()).unwrap();
    assert_eq!(
        serde_json::to_value(v.settings()).unwrap()["downloads"]["items"]
            .as_array()
            .unwrap()
            .len(),
        1283
    );
    v.configure(settings(2000)).unwrap();
    assert!(v.free().unwrap().0 < remaining);
    v.configure(settings(1)).unwrap();
    let v = Volume::open(v.into_flash()).unwrap();
    assert_eq!(v.free().unwrap().0, free);
}

#[test]
fn installation_and_subscriptions_are_limited_by_storage_not_count() {
    use omnipotent_sync::{catalog::Action, library::Backend};
    let (mut net, files) = areas(17, 4096);
    let d = net.device(Nor::blank());
    let mut device = &d;
    register(&d, &net);
    refresh(&d, &mut net);
    for (n, file) in files.into_iter().enumerate() {
        net.object = file;
        let id = format!("area-{n}");
        let publisher = net.source.publisher.clone();
        device
            .catalog(Some(Action::Download {
                publisher: publisher.clone(),
                id: id.clone(),
            }))
            .unwrap();
        assert!(block_on(d.work(&mut net)));
        let state = device.catalog(None).unwrap();
        assert_eq!(state.error, None, "installing {id}");
        device
            .catalog(Some(Action::AutoUpdate {
                publisher,
                id,
                enabled: true,
            }))
            .unwrap();
    }
    let d = net.device(d.into_flash());
    let state = (&d).catalog(None).unwrap();
    assert_eq!(state.installed.iter().filter(|i| i.auto).count(), 17);
}

#[test]
fn library_wire_contract() {
    let d = Net::new(1, 8093).device(Nor::blank());
    assert_eq!(
        http(&d, "GET /preview", Value::Null, 200)["management"],
        true
    );
    request_from(
        &d,
        "GET /status",
        Value::Null,
        200,
        "Sec-Fetch-Site: same-origin\r\n",
    );
    request_from(
        &d,
        "POST /library",
        json!({"action":"clear_partial"}),
        200,
        "Origin: https://unrelated.example\r\nSec-Fetch-Site: cross-site\r\n",
    );
    let status = http(&d, "GET /status", Value::Null, 200);
    assert_eq!(status["wifi"], json!({"state":"connected","dbm":-61}));
    assert_eq!(status["battery"], json!({"state":"not_present"}));
    for path in [
        "/resources/0",
        "/resources/wiki/0/0",
        "/resources/wiki/2/0/1",
        "/resources/wiki/2/4294967296",
        "/resources/wiki/2/0",
    ] {
        http(&d, &format!("GET {path}"), Value::Null, 404);
    }
    let usage = http(&d, "GET /library/usage", Value::Null, 200);
    assert_eq!(usage["bundles"], json!([]));
    assert_eq!(usage["format_version"], 1);
    assert!(usage["device"].is_null());
    assert_eq!(usage["decoder_bytes"], 0);
    assert!(usage["workspace_bytes"].as_u64().unwrap() > 0);
    let storage = http(&d, "GET /storage", Value::Null, 200);
    let library = http(&d, "GET /library", Value::Null, 200);
    let seed = http(&d, "GET /bootstrap", Value::Null, 200);
    assert_eq!(seed["catalog"], library);
    assert_eq!(seed["status"], status);
    assert_eq!(seed["preview"], http(&d, "GET /preview", Value::Null, 200));
    assert!(seed.get("hosting").is_none());
    assert_eq!(library["flash"], storage["flash"]);
    assert_eq!(
        library["flash"],
        json!({"total":33554432,"firmware":921600,"reserved":159744})
    );
    assert_eq!(library["free"], CAP - 32768);
    http(&d, "GET /bundles", Value::Null, 200);
    http(&d, "POST /search", json!({"embedding":vec![1;256]}), 200);
    http(&d, "POST /search", json!({"embedding":vec![1;255]}), 400);
    http(
        &d,
        "POST /library",
        json!({"action":"download","id":"x"}),
        400,
    );
}

#[test]
fn new_url_learns_only_a_verified_key_and_rejects_replacement_after_reboot() {
    let mut net = Net::new(1, 8093);
    let d = net.device(Nor::blank());
    let url = "https://mirror.example/books";
    let add = json!({"action":"add","url":format!("{url}/index.json")});
    let original = net.root.clone();
    let mut signed: SignedIndex = serde_json::from_slice(&original).unwrap();
    signed.index.sequence += 1;
    net.root = serde_json::to_vec(&signed).unwrap();
    http(&d, "POST /library", add.clone(), 200);
    assert!(block_on(d.work(&mut net)));
    let state = http(&d, "GET /library", Value::Null, 200);
    assert_eq!(state["error"], "Signature");
    assert_eq!(state["sources"], json!([]));
    net.root = original;
    http(&d, "POST /library", add.clone(), 200);
    assert!(block_on(d.work(&mut net)));
    let d = net.device(d.into_flash());
    http(&d, "POST /library", add, 409);
    let other = SigningKey::from_bytes(&[74; 32]);
    signed.index.publisher = hex(other.verifying_key().as_bytes());
    signed.signature = hex(&other.sign(&signed.index.message().unwrap()).to_bytes());
    net.root = serde_json::to_vec(&signed).unwrap();
    http(
        &d,
        "POST /library",
        json!({"action":"refresh","url":url}),
        200,
    );
    assert!(block_on(d.work(&mut net)));
    let state = http(&d, "GET /library", Value::Null, 200);
    assert_eq!(state["error"], "Signature");
    assert_eq!(state["sources"][0]["publisher"], net.source.publisher);
    assert_eq!(state["sources"][0]["url"], url);
    // A failed refresh must leave the authenticated cached snapshot available.
    assert_eq!(state["available"].as_array().unwrap().len(), 1);
    assert_eq!(state["available"][0]["publisher"], net.source.publisher);
    assert_eq!(state["available"][0]["release"]["id"], "world");
}

#[test]
fn shared_catalog_enforces_trust_and_survives_reboot() {
    let mut net = Net::new(1, 8093);
    let device = net.device(Nor::blank());
    http(&device, "GET /library", Value::Null, 200);
    http(
        &device,
        "POST /library",
        json!({"action":"add","url":"https://bad@other.invalid"}),
        400,
    );
    http(
        &device,
        "POST /library",
        json!({"action":"add","url":net.source.url}),
        200,
    );
    assert!(block_on(device.work(&mut net)));
    let state = http(&device, "GET /library", Value::Null, 200);
    assert_eq!(state["available"][0]["compatible"], true);
    let action = json!({"action":"download","publisher":net.source.publisher,"id":"world"});
    http(&device, "POST /library", action.clone(), 200);
    let again = http(&device, "POST /library", action, 200);
    assert_eq!(again["queue"]["items"].as_array().unwrap().len(), 1);
    assert!(block_on(device.work(&mut net)));
    let device = net.device(device.into_flash());
    let state = http(&device, "GET /library", Value::Null, 200);
    assert_eq!(state["installed"][0]["release"]["id"], "world");
    http(
        &device,
        "POST /library",
        json!({"action":"forget","url":net.source.url}),
        200,
    );
    assert_eq!(device.installed().len(), 1);
    http(
        &device,
        "POST /library",
        json!({"action":"remove","publisher":net.source.publisher,"id":"world"}),
        200,
    );
    assert!(device.installed().is_empty());
}

#[test]
fn management_routes_and_policy() {
    let mut net = Net::new(1, 8093);
    let d = net.device(Nor::blank());
    http(&d, "GET /indexes", Value::Null, 200);
    let mut invalid = net.source.clone();
    invalid.url = "https://bad.invalid/\r\nHeader".into();
    http(&d, "POST /indexes", json!(invalid), 400);
    register(&d, &net);
    refresh(&d, &mut net);
    let job = http(&d, "POST /bundles/world/download", Value::Null, 202)["job"]
        .as_u64()
        .unwrap();
    http(&d, &format!("DELETE /jobs/{job}"), Value::Null, 202);
    assert!(!block_on(d.work(&mut net)));
    http(
        &d,
        "PUT /subscriptions/world",
        json!({"publisher":net.source.publisher,"auto":true}),
        200,
    );
    assert!(block_on(d.work(&mut net)));
    assert_eq!(
        http(&d, "GET /jobs", Value::Null, 200)
            .as_array()
            .unwrap()
            .last()
            .unwrap()["state"],
        "complete"
    );
    assert_eq!(d.installed().len(), 1);
    let d = net.device(d.into_flash());
    assert_eq!(
        http(&d, "GET /subscriptions", Value::Null, 200)[0]["auto"],
        true
    );
    assert_eq!(http(&d, "GET /indexes", Value::Null, 200)[0]["id"], "test");
    assert_eq!(
        http(&d, "GET /bundles/world", Value::Null, 200)["installed"][0]["release"]["generation"],
        1
    );
    // Skipped generations must not determine which pointer slot to write.
    let mut next = Net::new(3, 8168);
    d.refresh_all().unwrap();
    while block_on(d.work(&mut next)) {}
    assert_eq!(
        http(&d, "GET /jobs", Value::Null, 200)[1]["state"],
        "complete"
    );
    assert_eq!(d.installed()[0].release.generation, 3);
    let d = net.device(d.into_flash());
    refresh(&d, &mut net);
    assert_eq!(
        http(&d, "GET /jobs", Value::Null, 200)[0]["error"],
        "Rollback"
    );
    http(&d, "DELETE /bundles/world", Value::Null, 409);
    http(&d, "DELETE /subscriptions/world", Value::Null, 200);
    http(&d, "DELETE /indexes/test", Value::Null, 200);
    http(&d, "DELETE /bundles/world", Value::Null, 200);
    assert!(net.device(d.into_flash()).installed().is_empty());
}
#[test]
fn managed_pause_reboot_resume_and_cancel_protect_the_installed_release() {
    use std::task::{Context, Waker};
    let mut net = Net::new(1, 40_000);
    let d = net.device(Nor::blank());
    register(&d, &net);
    refresh(&d, &mut net);
    download(&d, &mut net);
    let auto = json!({"action":"auto_update", "id":"world", "publisher":net.source.publisher,"enabled":true});
    let state = http(&d, "POST /library", auto.clone(), 200);
    assert_eq!(state["installed"][0]["auto"], true);
    let d = net.device(d.into_flash());
    let mut next = Net::new(2, 100_001);
    refresh(&d, &mut next);
    let state = http(&d, "GET /library", Value::Null, 200);
    assert_eq!(
        state["available"][0]["required"],
        next.object.len().div_ceil(SECTOR) * SECTOR
    );
    assert_eq!(state["busy"], "world");
    // Poll real worker futures between network reads and during verification.
    let interrupt = |device: &Device<Nor>, net: &mut Net, phase: &str, action: &str| {
        let expected = net.object.len();
        let mut job = std::pin::pin!(device.work(net));
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            assert!(job.as_mut().poll(&mut cx).is_pending());
            let state = http(device, "GET /library", Value::Null, 200);
            let t = &state["transfer"];
            assert_eq!(state["installed"][0]["release"]["generation"], 1);
            assert_eq!(t["total"], expected);
            assert_eq!(t["generation"], 2);
            if t["phase"] == phase && t["bytes"].as_u64().unwrap() > 8192 {
                http(
                    device,
                    "POST /library",
                    json!({"action":action,"job":999}),
                    409,
                );
                let stopping = http(
                    device,
                    "POST /library",
                    json!({"action":action,"job":t["job"]}),
                    200,
                );
                assert_eq!(
                    stopping["transfer"]["phase"],
                    if action == "pause" {
                        "pausing"
                    } else {
                        "cancelling"
                    }
                );
                break;
            }
        }
        assert!(block_on(job));
    };
    interrupt(&d, &mut next, "downloading", "pause");
    let d = next.device(d.into_flash());
    refresh(&d, &mut next);
    let paused = http(&d, "GET /library", Value::Null, 200);
    assert!(paused["busy"].is_null());
    assert_eq!(paused["installed"][0]["auto"], false);
    assert_eq!(paused["partial"], 8192);
    assert_eq!(paused["available"][0]["staged"], 8192);
    assert_eq!(paused["available"][0]["required"], 0);
    let resume = json!({"action":"download","publisher":net.source.publisher,"id":"world"});
    http(&d, "POST /library", resume.clone(), 200);
    interrupt(&d, &mut next, "verifying", "cancel");
    assert_eq!(next.offset.get(), 8192);
    let state = http(&d, "GET /library", Value::Null, 200);
    assert_eq!(state["partial"], 0);
    assert!(state["error"].is_null() && state["transfer"].is_null());
    assert_eq!(d.installed()[0].release.generation, 1);
    http(&d, "POST /library", auto, 200);
    assert!(block_on(d.work(&mut next)));
    assert_eq!(next.offset.get(), 0);
    assert_eq!(d.installed()[0].release.generation, 2);
}

#[test]
fn large_resume_across_flash_boundary_and_capacity() {
    let mut net = Net::new(1, 19_959_868);
    let d = net.device(Nor::blank());
    register(&d, &net);
    refresh(&d, &mut net);
    net.cut = 17_000_015;
    download(&d, &mut net);
    assert!(d.installed().is_empty());
    let d = net.device(d.into_flash());
    net.cut = net.object.len();
    refresh(&d, &mut net);
    download(&d, &mut net);
    // Recording the failed item also checkpoints all complete sectors.
    assert_eq!(net.offset.get(), 17_000_015 / SECTOR * SECTOR);
    let item = d.installed()[0].clone();
    let mut next = Net::new(2, 19_959_868);
    refresh(&d, &mut next);
    let state = http(&d, "GET /library", Value::Null, 200);
    assert!(
        state["available"][0]["required"].as_u64().unwrap() > state["largest"].as_u64().unwrap()
    );
    http(
        &d,
        "POST /library",
        json!({"action":"download","publisher":next.source.publisher,"id":"world"}),
        507,
    );
    download(&d, &mut next);
    let jobs = http(&d, "GET /jobs", Value::Null, 200);
    assert_eq!(jobs.as_array().unwrap().last().unwrap()["error"], "Space");
    let flash = d.into_flash();
    assert_eq!(
        &flash.data[item.offset..item.offset + net.object.len()],
        net.object.as_slice()
    );
    assert_eq!(net.device(flash).installed()[0].release.generation, 1);
}
#[test]
fn torn_metadata_and_corrupt_objects_never_replace_active() {
    let mut n = Net::new(1, 1289);
    let flash = Nor::blank();
    let tear = flash.tear.clone();
    let d = n.device(flash);
    register(&d, &n);
    refresh(&d, &mut n);
    download(&d, &mut n);
    let mut next = Net::new(2, 1250);
    next.corrupt = true;
    refresh(&d, &mut next);
    download(&d, &mut next);
    assert_eq!(d.installed()[0].release.generation, 1);
    http(&d, "POST /library", json!({"action":"clear_queue"}), 200);
    tear.set(true);
    http(&d, "DELETE /bundles/world", Value::Null, 500);
    let d = n.device(d.into_flash());
    assert_eq!(d.installed()[0].release.generation, 1);
}

#[test]
fn mcp_stateless_read_only_wire_contract() {
    let net = Net::new(255, 4096);
    let device = net.device(Nor::blank());
    let rpc = |method: &str, params: Value| {
        http(
            &device,
            "POST /mcp",
            json!({"jsonrpc":"2.0","id":"test","method":method,"params":params}),
            200,
        )
    };
    let initialized = rpc(
        "initialize",
        json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}),
    );
    assert_eq!(initialized["id"], "test");
    assert_eq!(initialized["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(
        initialized["result"]["capabilities"],
        json!({"tools":{"listChanged":false}})
    );
    let wire = String::from_utf8(wire_request(
        &device,
        "POST /mcp",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        "",
    ))
    .unwrap();
    let (head, body) = wire.split_once("\r\n\r\n").unwrap();
    assert_eq!(head.split_whitespace().nth(1), Some("202"));
    assert!(body.is_empty());
    // Each helper call constructs a fresh App: no initialize/session state is needed.
    let tools = rpc("tools/list", json!({}));
    let tools = tools["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 11);
    for name in [
        "list_sources",
        "get_storage",
        "list_installed",
        "list_updates",
        "search_catalog",
    ] {
        let reply = rpc("tools/call", json!({"name":name,"arguments":{}}));
        assert_eq!(reply["result"]["isError"], false, "{reply}");
    }
    assert_eq!(tools[0]["name"], "search_library");
    assert_eq!(tools[1]["name"], "read_article");
    assert!(
        tools
            .iter()
            .all(|tool| tool["annotations"]["readOnlyHint"] == true)
    );
    let query = json!({"embedding":vec![1;256]});
    let rest = http(&device, "POST /search", query.clone(), 200);
    let searched = rpc(
        "tools/call",
        json!({"name":"search_library","arguments":query}),
    );
    assert_eq!(searched["result"]["structuredContent"], rest);
    assert_eq!(searched["result"]["isError"], false);
    assert!(
        searched["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .len()
            < 100
    );
    let missing = rpc(
        "tools/call",
        json!({"name":"read_article","arguments":{"collection":"missing","generation":1,"id":0}}),
    );
    assert_eq!(missing["result"]["isError"], true);
    assert!(missing["result"].get("structuredContent").is_none());
    for args in [
        json!({"embedding":vec![0;256]}),
        json!({"embedding":vec![1;255]}),
        json!({"embedding":vec![-128;256]}),
        json!({"embedding":vec![1;256],"extra":true}),
        json!({"embedding":[1.5]}),
    ] {
        assert_eq!(
            rpc(
                "tools/call",
                json!({"name":"search_library","arguments":args})
            )["error"]["code"],
            -32602
        );
    }
    for args in [
        json!({"collection":"../x","generation":1,"id":0}),
        json!({"collection":"x","generation":0,"id":0}),
        json!({"collection":"x","generation":1,"id":-1}),
        json!({"collection":"x","generation":1,"id":4294967296u64}),
        json!({"collection":"x","generation":1,"id":0,"extra":true}),
    ] {
        assert_eq!(
            rpc(
                "tools/call",
                json!({"name":"read_article","arguments":args})
            )["error"]["code"],
            -32602
        );
    }
    assert_eq!(
        rpc(
            "tools/call",
            json!({"name":"/library","arguments":{"action":"download"}})
        )["error"]["code"],
        -32602
    );
    assert_eq!(rpc("library/update", json!({}))["error"]["code"], -32601);
    assert_eq!(rpc("initialize", json!({}))["error"]["code"], -32602);
    assert_eq!(
        rpc("tools/list", json!({"cursor":"unbounded"}))["error"]["code"],
        -32602
    );
    for invalid in [
        json!([]),
        json!({"jsonrpc":"1.0","id":1,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":{},"method":"tools/list"}),
    ] {
        assert_eq!(
            http(&device, "POST /mcp", invalid, 200)["error"]["code"],
            -32600
        );
    }
    let ignored = String::from_utf8(wire_request(
        &device,
        "POST /mcp",
        json!({"jsonrpc":"2.0","method":"tools/call","params":{"name":"/library","arguments":{}}}),
        "",
    ))
    .unwrap();
    assert!(ignored.ends_with("\r\n\r\n"));
    let malformed = String::from_utf8(wire_payload(&device, "POST /mcp", "{", "")).unwrap();
    let malformed: Value =
        serde_json::from_str(malformed.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(malformed["error"]["code"], -32700);
    assert!(malformed["id"].is_null());
    http(&device, "GET /mcp", Value::Null, 404);
    http(
        &device,
        "POST /mcp",
        json!({"padding":"x".repeat(2048)}),
        400,
    );
}
