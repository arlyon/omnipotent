//! Localhost-only S31 library emulator. Keep the first MiB of the 32 MiB image reserved.
use omnipotent_index::Work;
use omnipotent_sync::{
    Error, MAX_INDEX, Remote, Result, Verified, Watch,
    device::{
        Device, Network, Source,
        flash::{Flash, SECTOR},
    },
    library::{App, Search},
};
use std::{
    env,
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::FileExt,
    path::Path,
    sync::OnceLock,
    time::{Duration, Instant},
};
use tokio::{net::TcpListener, task::spawn_blocking};

const BASE: usize = 1024 * 1024;
const SIZE: usize = 32 * BASE;
struct Image(File);
impl Image {
    fn open(path: &Path) -> std::io::Result<Self> {
        let new = !path.try_exists()?;
        let mut f = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(new)
            .open(path)?;
        f.try_lock()?;
        if new {
            for _ in 0..SIZE / SECTOR {
                f.write_all(&[255; SECTOR])?;
            }
            f.sync_all()?;
        }
        if f.metadata()?.len() != SIZE as u64 {
            return Err(std::io::Error::other("expected a 32 MiB image"));
        }
        Ok(Self(f))
    }
}
impl Flash for Image {
    fn device_info(&self) -> Option<omnipotent_sync::api::DeviceInfo> {
        Some(omnipotent_sync::api::DeviceInfo {
            platform: "Flash simulator",
            software: env!("CARGO_PKG_NAME"),
            version: env!("CARGO_PKG_VERSION"),
            image_sha256: None,
        })
    }
    fn chip_and_firmware_bytes(&self) -> Option<(usize, usize)> {
        None
    }
    fn capacity(&self) -> usize {
        SIZE - BASE
    }
    fn read(&mut self, offset: usize, dst: &mut [u8]) -> Result<()> {
        if offset > self.capacity() || dst.len() > self.capacity() - offset {
            return Err(Error::Space);
        }
        self.0
            .read_exact_at(dst, (BASE + offset) as u64)
            .map_err(|_| Error::Io)
    }
    fn replace(&mut self, offset: usize, data: &[u8; SECTOR]) -> Result<()> {
        if offset % SECTOR != 0 || offset > self.capacity() - SECTOR {
            return Err(Error::Space);
        }
        let at = (BASE + offset) as u64;
        self.0
            .write_all_at(&[255; SECTOR], at)
            .and_then(|_| self.0.write_all_at(data, at))
            .and_then(|_| self.0.sync_data())
            .map_err(|_| Error::Io)
    }
}
struct Web(ureq::Agent);
struct Body {
    agent: ureq::Agent,
    url: String,
    reader: Option<Box<dyn Read + Send>>,
}
fn io<T>(_: T) -> Error {
    Error::Io
}
impl Network for Web {
    type Body<'a> = Body;
    async fn poll(
        &mut self,
        url: &str,
        publisher: Option<&str>,
        watch: &mut Watch,
    ) -> Result<Verified> {
        if let Some(dir) = env::var_os("OMNIPOTENT_TEST_REPLAY") {
            let data = std::fs::read(Path::new(&dir).join("index.json")).map_err(io)?;
            return watch.observe(publisher, Some((None, data)));
        }
        let mut req = self
            .0
            .get(format!("{url}/index.json"))
            .header("Accept-Encoding", "identity");
        if let Some(t) = &watch.etag {
            req = req.header("If-None-Match", t);
        }
        let response = spawn_blocking(move || {
            let res = req.call().map_err(|error| {
                eprintln!("index request: {error}");
                Error::Io
            })?;
            if res.status() == 304 {
                return Ok(None);
            }
            if res.status() != 200 {
                return Err(Error::Invalid);
            }
            let tag = res
                .headers()
                .get("etag")
                .and_then(|v| v.to_str().ok())
                .map(String::from);
            let mut data = Vec::new();
            res.into_body()
                .into_reader()
                .take(MAX_INDEX as u64 + 1)
                .read_to_end(&mut data)
                .map_err(io)?;
            if data.len() > MAX_INDEX {
                return Err(Error::TooLarge);
            }
            Ok(Some((tag, data)))
        })
        .await
        .map_err(io)??;
        watch.observe(publisher, response)
    }
    async fn body(&mut self, s: &Source) -> Result<Body> {
        Ok(Body {
            agent: self.0.clone(),
            url: s.url.clone(),
            reader: None,
        })
    }
}
impl Remote for Body {
    async fn open(&mut self, path: &str, offset: u64, size: u64) -> Result<()> {
        if let Some(dir) = env::var_os("OMNIPOTENT_TEST_REPLAY") {
            use std::io::{Seek, SeekFrom};
            let mut f = File::open(Path::new(&dir).join(path)).map_err(io)?;
            if f.metadata().map_err(io)?.len() != size {
                return Err(Error::Invalid);
            }
            f.seek(SeekFrom::Start(offset)).map_err(io)?;
            self.reader = Some(Box::new(f));
            return Ok(());
        }
        let mut req = self
            .agent
            .get(format!("{}/{path}", self.url))
            .header("Accept-Encoding", "identity");
        if offset != 0 {
            req = req.header("Range", format!("bytes={offset}-"));
        }
        let response = spawn_blocking(move || req.call())
            .await
            .map_err(io)?
            .map_err(io)?;
        if (offset == 0 && response.status() != 200)
            || (offset != 0
                && (response.status() != 206
                    || response
                        .headers()
                        .get("content-range")
                        .and_then(|v| v.to_str().ok())
                        != Some(&format!("bytes {offset}-{}/{size}", size - 1))))
        {
            return Err(Error::Invalid);
        }
        self.reader = Some(Box::new(response.into_body().into_reader()));
        Ok(())
    }
    async fn read(&mut self, dst: &mut [u8]) -> Result<usize> {
        let mut reader = self.reader.take().ok_or(Error::Io)?;
        let size = dst.len();
        let (reader, data, n) = spawn_blocking(move || {
            let mut buf = vec![0; size];
            let n = reader.read(&mut buf);
            (reader, buf, n)
        })
        .await
        .map_err(io)?;
        self.reader = Some(reader);
        let n = n.map_err(io)?;
        dst[..n].copy_from_slice(&data[..n]);
        Ok(n)
    }
}
fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let args = env::args().collect::<Vec<_>>();
    let [_, image, port] = args.as_slice() else {
        return Err("usage: flash_device IMAGE PORT".into());
    };
    let device = Device::open(
        Image::open(Path::new(image))?,
        || {
            let mut seed = [0; 32];
            std::io::Read::read_exact(&mut File::open("/dev/urandom").map_err(io)?, &mut seed)
                .map_err(io)?;
            Ok(seed)
        },
        [164, 20, 90, 10, 230, 157, 169, 55],
        || {
            use omnipotent_sync::api::*;
            DeviceStatus {
                wifi: WifiStatus::Unsupported,
                battery: BatteryStatus::Unsupported,
            }
        },
    )?;
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port.parse::<u16>()?)).await?;
    println!("http://{}", listener.local_addr()?);
    let mut web = Web(ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .build()
        .into());
    let serve = async {
        let mut work = Box::new(Work::NEW);
        let mut cache = vec![0; 512 * 1024];
        let mut arena = vec![0; 2 * 1024 * 1024];
        let mut handler = App::new(
            &device,
            Search::embedded(&mut work, &mut cache, &mut arena, now),
            1024 * 1024,
        );
        loop {
            let (socket, _) = match listener.accept().await {
                Ok(v) => v,
                Err(e) => break Err::<(), _>(e),
            };
            if let Err(e) =
                omnipotent_linux::serve_handler(socket, &mut handler, Duration::from_secs(30)).await
            {
                eprintln!("{e}");
            }
        }
    };
    let worker = async {
        let mut next = Instant::now();
        loop {
            if Instant::now() >= next {
                if let Err(e) = device.refresh_all() {
                    eprintln!("{e}");
                }
                next = Instant::now() + Duration::from_secs(900);
            }
            if !device.work(&mut web).await {
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        }
    };
    tokio::select! {result=serve=>result?, _=worker=>{},_ = tokio::signal::ctrl_c()=>{}}
    Ok(())
}
