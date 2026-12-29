#![cfg(feature = "library")]
use embassy_futures::block_on;
use embedded_io_async::{ErrorKind, ErrorType, Read, Write};
use omnipotent_format::{Manifest, Provenance, Revision, RevisionId, resources};
use omnipotent_index::Work;
use omnipotent_sync::{
    Error, Result,
    api::*,
    catalog::{Action, LibraryState},
    library::{App, Backend, Mount, ReadAt, Search},
};
use serde_json::{Value, json};
use std::cell::RefCell;

const LENGTH: u64 = (1u64 << 33) + 17;
struct Library {
    prefix: Vec<u8>,
    reads: RefCell<Vec<(u64, usize)>>,
}
impl Library {
    fn new(kind: &str) -> Self {
        let objects = [
            json!({"id":["hf","tokenizer.json"],"kind":"data","title":"Tokenizer","media_type":"application/json","provenance":{"origin_uri":null,"language":null,"revision":null,"licenses":[],"extra":{}},"payload":{"object":"tokenizer","length":4}}),
            json!({"id":["hf","onnx/model_q4.onnx_data"],"kind":"data","title":"Weights","media_type":"application/octet-stream","provenance":{"origin_uri":null,"language":null,"revision":null,"licenses":[],"extra":{}},"payload":{"object":"weights","length":LENGTH}}),
        ].map(|v| serde_json::from_value(v).unwrap());
        let mut prefix = resources::encode_directory(&objects).unwrap();
        Manifest {
            id: "embedding".into(), title: "Embedding".into(), description: None,
            kind: kind.into(), creator: None, tags: vec![],
            provenance: Provenance {
                origin_uri: Some("https://huggingface.co/test/model/tree/0123456789012345678901234567890123456789".into()),
                revision: Some(Revision { id: RevisionId::new("0123456789012345678901234567890123456789").unwrap(), modified: None }),
                ..Provenance::default()
            },
            subjects: Vec::new(),
            geography: Vec::new(),
            search: None,
        }.write(&mut prefix).unwrap();
        Self {
            prefix,
            reads: RefCell::new(vec![]),
        }
    }
}
impl ReadAt for &Library {
    fn read_at(&self, at: u64, bytes: &mut [u8]) -> Result<()> {
        self.reads.borrow_mut().push((at, bytes.len()));
        if at < self.prefix.len() as u64 {
            let start = at as usize;
            bytes.copy_from_slice(
                self.prefix
                    .get(start..start + bytes.len())
                    .ok_or(Error::Io)?,
            );
        } else {
            for (i, byte) in bytes.iter_mut().enumerate() {
                *byte = at.wrapping_add(i as u64) as u8;
            }
        }
        Ok(())
    }
}
impl Backend for &Library {
    type Source<'a>
        = &'a Library
    where
        Self: 'a;
    fn mounts(&self, format: &str) -> Result<Vec<Mount<Self::Source<'_>>>> {
        assert_eq!(format, "omnibin");
        Ok(vec![Mount {
            id: "embedding".into(),
            generation: 7,
            bytes: self.prefix.len() as u64 + 4 + LENGTH,
            source: *self,
        }])
    }
    fn model(&self) -> [u8; 8] {
        [0; 8]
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
struct Wire(Vec<u8>, Vec<u8>);
impl ErrorType for Wire {
    type Error = ErrorKind;
}
impl Read for Wire {
    async fn read(&mut self, bytes: &mut [u8]) -> core::result::Result<usize, ErrorKind> {
        let n = bytes.len().min(self.0.len());
        bytes[..n].copy_from_slice(&self.0[..n]);
        self.0.drain(..n);
        Ok(n)
    }
}
impl Write for Wire {
    async fn write(&mut self, bytes: &[u8]) -> core::result::Result<usize, ErrorKind> {
        self.1.extend(bytes);
        Ok(bytes.len())
    }
    async fn flush(&mut self) -> core::result::Result<(), ErrorKind> {
        Ok(())
    }
}
fn request(
    library: &Library,
    method: &str,
    path: &str,
    headers: &str,
    body: &str,
    status: u16,
) -> (String, Vec<u8>) {
    let mut wire = Wire(format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\n{headers}Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes(), vec![]);
    let mut work = Box::new(Work::NEW);
    let mut app = App::new(
        library,
        Search::embedded(&mut work, &mut [], &mut [], || 0),
        0,
    );
    block_on(nanofish::handle_http_stream_connection_with_sizes::<
        _,
        _,
        4096,
        1024,
    >(&mut wire, &mut app))
    .unwrap();
    let split = wire.1.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8(wire.1[..split].to_vec()).unwrap();
    assert_eq!(
        head.split_whitespace().nth(1).unwrap(),
        status.to_string(),
        "{head}"
    );
    (head, wire.1[split + 4..].to_vec())
}
#[test]
fn mounted_models_list_paths_provenance_and_directory_indices_without_payload_reads() {
    let library = Library::new("model");
    let (_, body) = request(&library, "GET", "/models", "", "", 200);
    let models: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(models[0]["collection"], "embedding");
    assert_eq!(models[0]["generation"], 7);
    assert_eq!(
        models[0]["revision"],
        "0123456789012345678901234567890123456789"
    );
    assert_eq!(
        models[0]["origin_uri"],
        "https://huggingface.co/test/model/tree/0123456789012345678901234567890123456789"
    );
    assert_eq!(
        models[0]["files"],
        json!([{"id":0,"path":"tokenizer.json","bytes":4},{"id":1,"path":"onnx/model_q4.onnx_data","bytes":LENGTH}])
    );
    assert!(
        library
            .reads
            .borrow()
            .iter()
            .all(|(at, n)| at + *n as u64 <= library.prefix.len() as u64)
    );
    let other = Library::new("data");
    let (_, body) = request(&other, "GET", "/models", "", "", 200);
    assert_eq!(body, b"[]");
    request(
        &other,
        "GET",
        "/models/embedding/7/0",
        "Range: bytes=0-1\r\n",
        "",
        404,
    );
}
#[test]
fn full_model_and_resume_stream_without_a_response_sized_read() {
    let library = Library::new("model");
    let path = "/models/embedding/7/0";
    let (head, full) = request(&library, "GET", path, "", "", 200);
    assert_eq!(full.len(), 4);
    assert!(head.contains("Accept-Ranges: bytes"));
    assert!(!head.contains("Content-Range"));
    for range in ["bytes=2-", "bytes=-2", "bytes=2-99"] {
        let (head, part) = request(
            &library,
            "GET",
            path,
            &format!("Range: {range}\r\n"),
            "",
            206,
        );
        assert_eq!(part, full[2..]);
        assert!(head.contains("bytes 2-3/4"));
    }
    let (head, body) = request(&library, "GET", path, "Range: bytes=4-\r\n", "", 416);
    assert!(head.contains("bytes */4"));
    assert!(body.is_empty());
}
#[test]
fn explicit_model_ranges_stream_and_keep_u64_offsets() {
    let library = Library::new("model");
    let start = (1u64 << 32) + 3;
    let end = start + 524288;
    let (head, body) = request(
        &library,
        "GET",
        "/models/embedding/7/1",
        &format!("Range: bytes={start}-{end}\r\n"),
        "",
        206,
    );
    assert!(head.contains("application/octet-stream"));
    assert!(head.contains(&format!("bytes {start}-{end}/{LENGTH}")));
    assert_eq!(body.len(), 524289);
    let absolute = library.prefix.len() as u64 + 4 + start;
    assert!(
        body.iter()
            .enumerate()
            .all(|(i, b)| *b == (absolute + i as u64) as u8)
    );
    assert!(
        library
            .reads
            .borrow()
            .iter()
            .all(|(_, n)| *n <= library.prefix.len())
    );
    let (_, body) = request(
        &library,
        "GET",
        "/models/embedding/7/1",
        &format!("Range: bytes={}-{}\r\n", LENGTH - 1, LENGTH - 1),
        "",
        206,
    );
    assert_eq!(body.len(), 1);
    for range in [
        "Range: bytes=-\r\n",
        "Range: bytes=1-0\r\n",
        "Range: bytes=-0\r\n",
        "Range: bytes=+0-1\r\n",
        "Range: bytes=0-1,2-3\r\n",
        "Range: bytes=0-18446744073709551616\r\n",
        "Range: bytes=18446744073709551616-18446744073709551617\r\n",
        "Range: bytes=0-1\r\nRange: bytes=2-3\r\n",
    ] {
        request(&library, "GET", "/models/embedding/7/1", range, "", 416);
    }
    request(
        &library,
        "GET",
        "/models/embedding/7/0",
        "Range: bytes=4-5\r\n",
        "",
        416,
    );
    request(&library, "GET", "/models/embedding/6/1", "", "", 404);
    request(&library, "GET", "/models/missing/7/1", "", "", 404);
    request(&library, "GET", "/models/embedding/7/2", "", "", 404);
}
#[test]
fn models_use_canonical_dispatch_and_existing_request_validation() {
    let library = Library::new("model");
    request(&library, "POST", "/models", "", "", 404);
    request(
        &library,
        "GET",
        "/models/embedding/7/0",
        "Range: bytes=0-1\r\n",
        "x",
        400,
    );
    request(&library, "GET", "/status", "", "", 200);
    request(&library, "GET", "/preview", "", "", 200);
}
#[cfg(feature = "schema")]
#[test]
fn model_openapi_describes_range_binary_and_error_contract() {
    let doc = omnipotent_sync::api::openapi();
    let op = &doc["paths"]["/models/{collection}/{generation}/{id}"]["get"];
    assert_eq!(op["parameters"][3]["name"], "Range");
    assert_eq!(op["parameters"][3]["required"], false);
    assert_eq!(
        op["responses"]["200"]["content"]["application/octet-stream"]["schema"]["format"],
        "binary"
    );
    assert_eq!(
        op["responses"]["206"]["content"]["application/octet-stream"]["schema"]["format"],
        "binary"
    );
    assert!(op["responses"]["206"]["headers"]["Content-Range"].is_object());
    assert!(op["responses"]["404"].is_object());
    assert!(op["responses"]["416"].is_object());
    assert!(doc["paths"]["/models"]["get"]["responses"]["200"].is_object());
    assert!(doc["paths"]["/status"]["get"].is_object());
}

#[test]
fn optional_provenance_is_null_and_corrupt_directory_never_reads_weights() {
    let mut library = Library::new("model");
    let mut manifest = Manifest::read(&library.prefix).unwrap().unwrap();
    manifest.provenance = Provenance::default();
    manifest.write(&mut library.prefix).unwrap();
    let (_, body) = request(&library, "GET", "/models", "", "", 200);
    let models: Value = serde_json::from_slice(&body).unwrap();
    assert!(models[0]["origin_uri"].is_null());
    assert!(models[0]["revision"].is_null());
    // Last directory entry ends beyond the mounted file: reject its bounds.
    let length = library.prefix.len();
    library.prefix[length - 8..].copy_from_slice(&u64::MAX.to_le_bytes());
    library.reads.borrow_mut().clear();
    request(
        &library,
        "GET",
        "/models/embedding/7/1",
        "Range: bytes=0-1\r\n",
        "",
        500,
    );
    assert!(
        library
            .reads
            .borrow()
            .iter()
            .all(|(at, n)| at + *n as u64 <= length as u64)
    );
}
