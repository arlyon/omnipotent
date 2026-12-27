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
}
impl Nor {
    fn blank() -> Self {
        Self {
            data: vec![0xff; CAP],
            tear: Rc::new(Cell::new(false)),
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
        wrapped.extend(bytes);
        let bytes = wrapped;
        let size = bytes.len();
        let release = Release {
            id: "world".into(),
            generation,
            bytes: size as u64,
            sha256: hex(&sha256(&bytes)),
            format: "omnibin".into(),
            model_tag: None,
            summary: omnipotent_sync::CollectionSummary::from_page("world", &bytes).unwrap(),
        };
        let index = Index {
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
        Device::open(nor, [0; 8], || {
            use omnipotent_sync::api::*;
            DeviceStatus {
                wifi: WifiStatus::Connected { dbm: Some(-61) },
                battery: BatteryStatus::NotPresent,
            }
        })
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
    assert_eq!(usage["decoder_bytes"], 0);
    assert!(usage["workspace_bytes"].as_u64().unwrap() > 0);
    let storage = http(&d, "GET /storage", Value::Null, 200);
    let library = http(&d, "GET /library", Value::Null, 200);
    let seed = http(&d, "GET /bootstrap", Value::Null, 200);
    assert_eq!(seed["catalog"], library);
    assert_eq!(seed["status"], status);
    assert_eq!(seed["preview"], http(&d, "GET /preview", Value::Null, 200));
    assert_eq!(
        seed["hosting"],
        json!({"hosted":false,"configurable":false,"bytes":0})
    );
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
    assert_eq!(state["available"], json!([]));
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
    http(&device, "POST /library", action, 409);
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
        http(&d, "GET /jobs", Value::Null, 200)[2]["state"],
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
    assert_eq!(net.offset.get(), 17_000_015 / (256 * 1024) * (256 * 1024));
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
    assert_eq!(tools.len(), 2);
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
