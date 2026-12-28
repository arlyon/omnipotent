//! Linux adapters for the shared OMNIBIN library. Registry mode requires no fixture.
use anyhow::{Result, ensure};
use omnipotent_embed::{MODEL, MODEL_REVISION};
use omnipotent_format::{bundle, v1};
use omnipotent_index::{Budget, Work};
use omnipotent_pack::registry::desktop::Desktop;
use omnipotent_sync::{
    Error, Result as CoreResult,
    api::{BatteryStatus, Capabilities, DeviceStatus, LocalPreview, WifiStatus},
    catalog::{Action, LibraryState},
    library::{App, Backend, Mount, ReadAt, Search},
};
use std::{
    fs::File,
    os::unix::fs::FileExt,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
use tokio::net::TcpListener;

const COLLECTION: &str = "wikipedia-en-preview";
struct DiskFile(Arc<File>);
impl ReadAt for DiskFile {
    fn read_at(&self, at: u64, bytes: &mut [u8]) -> CoreResult<()> {
        self.0.read_exact_at(bytes, at).map_err(|_| Error::Io)
    }
}
struct Local {
    file: Arc<File>,
    bytes: u64,
    articles: u32,
}
struct Linux {
    desktop: Option<Desktop>,
    local: Option<Local>,
    model: [u8; 8],
}
impl Backend for Linux {
    type Source<'a> = DiskFile;
    fn registry(&self, page: Option<&str>) -> CoreResult<Vec<u8>> {
        self.desktop.as_ref().ok_or(Error::NotFound)?.registry(page)
    }
    fn shared_object(&self, digest: &str) -> CoreResult<Mount<DiskFile>> {
        let (r, f) = self
            .desktop
            .as_ref()
            .ok_or(Error::NotFound)?
            .shared_object(digest)?;
        Ok(Mount {
            id: r.id.clone(),
            generation: r.generation,
            bytes: r.bytes,
            source: DiskFile(Arc::new(f)),
        })
    }
    fn mounts(&self, format: &str) -> CoreResult<Vec<Mount<DiskFile>>> {
        let mut result = Vec::new();
        if format == "omnibin"
            && let Some(local) = &self.local
            && self.desktop.as_ref().is_none_or(Desktop::local_visible)
        {
            result.push(Mount {
                id: COLLECTION.into(),
                generation: 1,
                bytes: local.bytes,
                source: DiskFile(local.file.clone()),
            });
        }
        if let Some(store) = &self.desktop {
            for (id, generation, path) in store.collections(format) {
                let file = File::open(path).map_err(|_| Error::Io)?;
                let bytes = file.metadata().map_err(|_| Error::Io)?.len();
                result.push(Mount {
                    id: id.into(),
                    generation,
                    bytes,
                    source: DiskFile(Arc::new(file)),
                });
            }
        }
        Ok(result)
    }
    fn model(&self) -> [u8; 8] {
        self.model
    }
    fn poll(&mut self) {
        if let Some(d) = &mut self.desktop {
            d.finish();
        }
    }
    fn catalog(&mut self, action: Option<Action>) -> CoreResult<LibraryState> {
        let store = self.desktop.as_mut().ok_or(Error::Unsupported)?;
        if let Some(action) = action {
            store.start(action).map_err(|_| Error::Conflict)?;
        }
        store.status().map_err(|_| Error::Io)
    }
    fn metadata(&self) -> Capabilities {
        Capabilities {
            management: self.desktop.is_some(),
            registry_only: self.local.is_none(),
            preview: self.local.as_ref().map(|local| LocalPreview {
                id: COLLECTION.into(),
                generation: 1,
                title: "English Wikipedia".into(),
                articles: local.articles,
                bytes: local.bytes,
            }),
        }
    }
    fn management(&self) -> CoreResult<&dyn omnipotent_sync::device::ManagementApi> {
        Err(Error::NotFound)
    }
    fn device_info(&self) -> Option<omnipotent_sync::api::DeviceInfo> {
        Some(omnipotent_sync::api::DeviceInfo {
            platform: std::env::consts::ARCH,
            software: env!("CARGO_PKG_NAME"),
            version: env!("CARGO_PKG_VERSION"),
            image_sha256: None,
        })
    }
    fn status(&self) -> DeviceStatus {
        device_status()
    }
}

fn device_status() -> DeviceStatus {
    let mut status = DeviceStatus {
        wifi: WifiStatus::Unsupported,
        battery: BatteryStatus::Unsupported,
    };
    for supply in std::fs::read_dir("/sys/class/power_supply")
        .into_iter()
        .flatten()
        .flatten()
    {
        let read = |field: &str| {
            std::fs::read_to_string(supply.path().join(field))
                .ok()
                .map(|v| v.trim().to_owned())
        };
        if read("type").as_deref() != Some("Battery") || read("scope").as_deref() == Some("Device")
        {
            continue;
        }
        if read("present").as_deref() == Some("0") {
            status.battery = BatteryStatus::NotPresent;
            continue;
        }
        if let Some(percent) = read("capacity")
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|n| *n <= 100)
        {
            let seconds = read("time_to_empty_now").and_then(|s| s.parse::<u32>().ok());
            status.battery = match read("status").as_deref() {
                Some("Charging") => BatteryStatus::Charging { percent },
                Some("Discharging") => BatteryStatus::Discharging { percent, seconds },
                Some("Full") => BatteryStatus::Full,
                Some("Not charging") => BatteryStatus::Idle { percent },
                _ => BatteryStatus::Unknown { percent },
            };
            break;
        }
    }
    // Read the current association only. Never scan or expose the network name or BSSID.
    for net in std::fs::read_dir("/sys/class/net")
        .into_iter()
        .flatten()
        .flatten()
    {
        if !net.path().join("wireless").is_dir() {
            continue;
        }
        let up =
            std::fs::read_to_string(net.path().join("operstate")).is_ok_and(|s| s.trim() == "up");
        let dbm = if up {
            std::process::Command::new("/usr/bin/iw")
                .arg("dev")
                .arg(net.file_name())
                .arg("link")
                .output()
                .ok()
                .filter(|out| out.status.success())
                .and_then(|out| {
                    String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .find_map(|line| {
                            line.trim()
                                .strip_prefix("signal:")?
                                .split_whitespace()
                                .next()?
                                .parse::<i16>()
                                .ok()
                        })
                })
        } else {
            None
        };
        status.wifi = if up {
            WifiStatus::Connected { dbm }
        } else {
            WifiStatus::Disconnected
        };
        if up {
            break;
        }
    }
    status
}
fn micros() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}
#[cfg(test)]
#[tokio::test(flavor = "current_thread")]
async fn desktop_contract_over_loopback() -> Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let dir = tempfile::tempdir()?;
    // A previously emptied store must not contact the official publisher.
    std::fs::write(
        dir.path().join("library.json"),
        br#"{"sources":[],"installed":[],"hidden":false}"#,
    )?;
    let desktop = Desktop::open(dir.path().into(), "")?;
    let mut work = Box::new(Work::NEW);
    let mut app = App::new(
        Linux {
            desktop: Some(desktop),
            local: None,
            model: [0; 8],
        },
        Search::embedded(&mut work, &mut [], &mut [], micros),
        0,
    );
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    for (path, status) in [
        ("bootstrap", 200),
        ("preview", 200),
        ("status", 200),
        ("library", 200),
        ("library/usage", 200),
        ("resources/missing/1/0", 404),
        ("jobs", 404),
    ] {
        let mut client = tokio::net::TcpStream::connect(listener.local_addr()?).await?;
        let (server, _) = listener.accept().await?;
        client
            .write_all(format!("GET /{path} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes())
            .await?;
        omnipotent_linux::serve_handler(server, &mut app, Duration::from_secs(5)).await?;
        let mut reply = String::new();
        client.read_to_string(&mut reply).await?;
        assert!(
            reply.starts_with(&format!("HTTP/1.1 {status} ")),
            "{path}: {reply}"
        );
        if path == "status" {
            let data: serde_json::Value =
                serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1)?;
            assert!(data["battery"]["state"].is_string() && data["wifi"]["state"].is_string());
        }
    }
    // The UI can be served on any port, with no custom request headers.
    let mut client = tokio::net::TcpStream::connect(listener.local_addr()?).await?;
    let (server, _) = listener.accept().await?;
    let body = r#"{"action":"clear_partial"}"#;
    client.write_all(format!("POST /library HTTP/1.1\r\nHost: localhost\r\nOrigin: http://127.0.0.1:4197\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).as_bytes()).await?;
    omnipotent_linux::serve_handler(server, &mut app, Duration::from_secs(5)).await?;
    let mut reply = String::new();
    client.read_to_string(&mut reply).await?;
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    ensure!(
        matches!(args.len(), 2 | 3),
        "usage: library_preview --registry PORT STORE | BUNDLE PORT [STORE]"
    );
    let registry = args[0] == "--registry";
    ensure!(
        !registry || args.len() == 3,
        "registry mode requires a store"
    );
    let model = bundle::Header::new(1, 1, &format!("{MODEL}@{MODEL_REVISION}"), 0, 0).model_tag();
    let local = if registry {
        None
    } else {
        let file = Arc::new(File::open(&args[0])?);
        let bytes = file.metadata()?.len();
        let mut prefix = [0; v1::DIRECTORY_PREFIX_BYTES];
        file.read_exact_at(&mut prefix, 0)?;
        let articles = v1::Layout::parse(&prefix, bytes)?.articles();
        ensure!(
            bundle::Header::parse(&prefix[v1::HEADER_BYTES..])?.model_tag() == model,
            "preview and query model disagree"
        );
        Some(Local {
            file,
            bytes,
            articles,
        })
    };
    let desktop = args
        .get(2)
        .map(|root| Desktop::open(root.into(), if registry { "" } else { COLLECTION }))
        .transpose()?;
    let mut work = Box::new(Work::NEW);
    let mut cache = vec![0; 2 * 1024 * 1024];
    let mut arena = vec![0; 36 * 1024 * 1024];
    let mut app = App::new(
        Linux {
            desktop,
            local,
            model,
        },
        Search {
            workspace: &mut work,
            cache: &mut cache,
            arena: &mut arena,
            clock: micros,
            budget: Budget {
                roots: 32,
                lists: 32,
                shortlist: 100,
                scan_bytes: 48 * 1024 * 1024,
                block_bytes: 4096,
            },
        },
        // Bound optional title-based link resolution on large libraries.
        16 * 1024 * 1024,
    );
    let listener = TcpListener::bind((
        std::net::Ipv4Addr::LOCALHOST,
        args[1].to_string_lossy().parse::<u16>()?,
    ))
    .await?;
    println!("http://{}", listener.local_addr()?);
    loop {
        // Background updates must progress even when no browser is connected.
        let (socket, _) =
            match tokio::time::timeout(Duration::from_secs(1), listener.accept()).await {
                Ok(accepted) => accepted?,
                Err(_) => {
                    app.backend.poll();
                    continue;
                }
            };
        if let Err(error) =
            omnipotent_linux::serve_handler(socket, &mut app, Duration::from_secs(90)).await
        {
            eprintln!("connection: {error}");
        }
    }
}
