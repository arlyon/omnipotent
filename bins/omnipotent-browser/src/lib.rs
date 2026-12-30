//! Single-threaded browser host. The worker owns the flash handle and every
//! call into this instance. Only signed registry transfers leave the device.
#![cfg(target_arch = "wasm32")]
use embedded_io_async::{ErrorKind, ErrorType, Read, Write};
use omnipotent_index::Work;
use omnipotent_sync::{
    Error, MAX_INDEX, Remote, Result, Verified, Watch,
    api::{BatteryStatus, Capabilities, DeviceStatus, WifiStatus},
    catalog::{Action, LibraryState, TransferPhase},
    device::{
        Device, Extent, ManagementApi, Network, Source,
        flash::{Flash, SECTOR},
    },
    library::{App, Backend, Mount, Search},
};
use std::{
    cell::RefCell,
    future::poll_fn,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

// Imports must use the supplied slice synchronously, never retain its pointer.
#[link(wasm_import_module = "browser")]
unsafe extern "C" {
    fn random_seed(dst: *mut u8);
    fn flash_read(slot: usize, at: usize, dst: *mut u8, n: usize) -> i32;
    fn flash_write(slot: usize, at: usize, src: *const u8, n: usize, durable: bool) -> i32;
    fn reply(src: *const u8, n: usize);
    fn schedule(slot: usize);
    fn release(slot: usize);
    fn acquire(slot: usize, url: *const u8, len: usize, offset: usize, total: usize);
}
struct Storage {
    slot: usize,
    capacity: usize,
}
impl Storage {
    fn write(&self, at: usize, src: &[u8; SECTOR], durable: bool) -> Result<()> {
        // SAFETY: the worker copies the sector synchronously and orders payload
        // writes before the durable metadata bank that points at them.
        match unsafe { flash_write(self.slot, at, src.as_ptr(), SECTOR, durable) } {
            0 => Ok(()),
            1 => Err(Error::Space),
            _ => Err(Error::Io),
        }
    }
}
impl Flash for Storage {
    fn chip_and_firmware_bytes(&self) -> Option<(usize, usize)> {
        None
    }
    fn capacity(&self) -> usize {
        self.capacity
    }
    fn read(&mut self, at: usize, dst: &mut [u8]) -> Result<()> {
        // SAFETY: worker writes at most dst.len() bytes before returning.
        match unsafe { flash_read(self.slot, at, dst.as_mut_ptr(), dst.len()) } {
            0 => Ok(()),
            _ => Err(Error::Io),
        }
    }
    fn replace(&mut self, at: usize, src: &[u8; SECTOR]) -> Result<()> {
        self.write(at, src, true)
    }
    fn stage(&mut self, at: usize, src: &[u8; SECTOR]) -> Result<()> {
        self.write(at, src, false)
    }
}
struct Wire(std::io::Cursor<Vec<u8>>, Vec<u8>);
impl ErrorType for Wire {
    type Error = ErrorKind;
}
impl Read for Wire {
    async fn read(&mut self, buf: &mut [u8]) -> std::result::Result<usize, ErrorKind> {
        std::io::Read::read(&mut self.0, buf).map_err(|_| ErrorKind::Other)
    }
}
impl Write for Wire {
    async fn write(&mut self, buf: &[u8]) -> std::result::Result<usize, ErrorKind> {
        self.1.extend_from_slice(buf);
        Ok(buf.len())
    }
    async fn flush(&mut self) -> std::result::Result<(), ErrorKind> {
        Ok(())
    }
}

// Search, maps and article reads see both volumes. Settings and mutations are
// scoped to the selected volume. Internal storage wins duplicate collection IDs.
struct Library<'a> {
    selected: &'a Device<Storage>,
    volumes: [Option<&'a Device<Storage>>; 2],
    slot: usize,
}
impl Backend for Library<'_> {
    type Source<'a>
        = Extent<'a, Storage>
    where
        Self: 'a;
    fn mounts(&self, format: &str) -> Result<Vec<Mount<Self::Source<'_>>>> {
        let mut mounts = Vec::new();
        for volume in self.volumes.iter().flatten() {
            for mount in volume.mounts(format)? {
                if !mounts.iter().any(|m: &Mount<_>| m.id == mount.id) {
                    mounts.push(mount);
                }
            }
        }
        Ok(mounts)
    }
    fn model(&self) -> [u8; 8] {
        self.selected.model()
    }
    fn registry(&self, page: Option<&str>) -> Result<Vec<u8>> {
        self.selected.registry(page)
    }
    fn shared_object(&self, digest: &str) -> Result<Mount<Self::Source<'_>>> {
        self.selected.shared_object(digest)
    }
    fn device_info(&self) -> Option<omnipotent_sync::api::DeviceInfo> {
        Some(omnipotent_sync::api::DeviceInfo {
            platform: "Studio simulator · WebAssembly",
            software: env!("CARGO_PKG_NAME"),
            version: env!("CARGO_PKG_VERSION"),
            image_sha256: None,
        })
    }
    fn status(&self) -> DeviceStatus {
        self.selected.status()
    }
    fn metadata(&self) -> Capabilities {
        self.selected.metadata()
    }
    fn management(&self) -> Result<&dyn ManagementApi> {
        Ok(self.selected)
    }
    fn page_may_contain(&self, page: usize, id: &str) -> bool {
        self.selected.page_may_contain(page, id)
    }
    fn catalog_page(&mut self, page: usize) -> Result<LibraryState> {
        self.selected.catalog_page(page)
    }
    fn catalog(&mut self, action: Option<Action>) -> Result<LibraryState> {
        let state = self.selected.catalog(action)?;
        if state
            .transfer
            .as_ref()
            .is_some_and(|t| matches!(t.phase, TransferPhase::Pausing | TransferPhase::Cancelling))
        {
            // SAFETY: cancelling the reader queues a later resume, never a nested call.
            unsafe { release(self.slot) };
        }
        Ok(state)
    }
}

type Job = Pin<Box<dyn Future<Output = ()>>>;
thread_local! {
    static VOLUMES: RefCell<[Option<Rc<Device<Storage>>>;2]> = const { RefCell::new([None,None]) };
    // Match the S31 library host. The worker handles one request at a time,
    // so status polling can reuse the search and decoder buffers too.
    static SCRATCH: RefCell<(Box<Work>, Vec<u8>, Vec<u8>)> =
        RefCell::new((Box::new(Work::NEW), vec![0; 512 * 1024], vec![0; 2 * 1024 * 1024]));
    static JOBS: RefCell<[Option<Job>;2]> = const { RefCell::new([None,None]) };
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static CHUNKS: RefCell<[Option<Result<Vec<u8>>>;2]> = const { RefCell::new([None,None]) };
}
#[unsafe(no_mangle)]
pub extern "C" fn mount(slot: usize, capacity: usize) -> bool {
    if slot > 1 {
        return false;
    }
    JOBS.with_borrow_mut(|jobs| jobs[slot] = None);
    CHUNKS.with_borrow_mut(|chunks| chunks[slot] = None);
    VOLUMES.with_borrow_mut(|volumes| volumes[slot] = None);
    if capacity == 0 {
        return true;
    }
    let Ok(mut device) = Device::open(
        Storage { slot, capacity },
        || {
            let mut seed = [0; 32];
            // SAFETY: the worker writes exactly 32 bytes synchronously.
            unsafe { random_seed(seed.as_mut_ptr()) };
            Ok(seed)
        },
        [164, 20, 90, 10, 230, 157, 169, 55],
        || DeviceStatus {
            wifi: WifiStatus::Unsupported,
            battery: BatteryStatus::Unsupported,
        },
    ) else {
        return false;
    };
    use omnipotent_sync::catalog::CENTRAL_PUBLISHER as PUBLISHER;
    use omnipotent_sync::catalog::ORIGIN;
    if device
        .seed_catalog(ORIGIN, PUBLISHER, include_bytes!("../central.json"))
        .is_err()
    {
        return false;
    }
    // SAFETY: the worker copies the static URL before boot returns.
    unsafe { reply(ORIGIN.as_ptr(), ORIGIN.len()) };
    let device = Rc::new(device);
    VOLUMES.with_borrow_mut(|volumes| volumes[slot] = Some(device.clone()));
    start_jobs(slot, device);
    true
}
const HTTP_WORKSPACE: usize = 4096;

#[unsafe(no_mangle)]
pub extern "C" fn input(n: usize) -> *mut u8 {
    INPUT.with_borrow_mut(|v| {
        if n > HTTP_WORKSPACE + omnipotent_sync::MAX_SELECTION_BYTES
            || v.try_reserve_exact(n.saturating_sub(v.len())).is_err()
        {
            return core::ptr::null_mut();
        }
        v.resize(n, 0);
        v.as_mut_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn request(slot: usize) -> bool {
    let volumes = VOLUMES.with_borrow(Clone::clone);
    let Some(Some(device)) = volumes.get(slot) else {
        return false;
    };
    let mut wire = Wire(std::io::Cursor::new(INPUT.take()), Vec::new());
    let served = SCRATCH.with_borrow_mut(|(work, cache, arena)| {
        let mut app = App::new(
            Library {
                selected: device.as_ref(),
                volumes: volumes.each_ref().map(Option::as_deref),
                slot,
            },
            Search::embedded(work, cache, arena, || 0),
            1024 * 1024,
        );
        embassy_futures::block_on(nanofish::handle_http_stream_connection_with_sizes::<
            _,
            _,
            HTTP_WORKSPACE,
            1024,
        >(&mut wire, &mut app))
    });
    if served.is_err() {
        return false;
    }
    // SAFETY: the worker makes a copy before this response drops.
    unsafe { reply(wire.1.as_ptr(), wire.1.len()) };
    start_jobs(slot, device.clone());
    true
}
fn start_jobs(slot: usize, host: Rc<Device<Storage>>) {
    if JOBS.with_borrow(|jobs| jobs[slot].is_none()) {
        JOBS.with_borrow_mut(|jobs| {
            jobs[slot] = Some(Box::pin(async move {
                while host.work(&mut Registry(slot)).await {}
            }))
        });
        drive(slot);
    }
}
// The installer yields between sectors as well as waiting for network data.
// Reschedule on the worker event loop so pause and cancel can run in between.
struct Worker(usize);
impl std::task::Wake for Worker {
    fn wake(self: std::sync::Arc<Self>) {
        // SAFETY: schedule queues a later task without re-entering Rust.
        unsafe { schedule(self.0) };
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn drive(slot: usize) {
    let waker = Waker::from(std::sync::Arc::new(Worker(slot)));
    let Some(mut job) = JOBS.with_borrow_mut(|jobs| jobs[slot].take()) else {
        return;
    };
    if job
        .as_mut()
        .poll(&mut Context::from_waker(&waker))
        .is_pending()
    {
        JOBS.with_borrow_mut(|jobs| jobs[slot] = Some(job));
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn resume(slot: usize, ok: bool) {
    CHUNKS.with_borrow_mut(|chunks| {
        chunks[slot] = Some(if ok { Ok(INPUT.take()) } else { Err(Error::Io) })
    });
    drive(slot);
}
async fn chunk(slot: usize, url: &str, offset: usize, total: usize) -> Result<Vec<u8>> {
    // SAFETY: acquire decodes the URL synchronously; resume runs in a later task.
    unsafe { acquire(slot, url.as_ptr(), url.len(), offset, total) };
    poll_fn(|_| {
        CHUNKS
            .with_borrow_mut(|chunks| chunks[slot].take())
            .map_or(Poll::Pending, Poll::Ready)
    })
    .await
}
struct Registry(usize);
impl Network for Registry {
    type Body<'a> = Download;
    async fn poll(
        &mut self,
        url: &str,
        publisher: Option<&str>,
        watch: &mut Watch,
    ) -> Result<Verified> {
        let bytes = chunk(self.0, &format!("{url}/index.json"), 0, 0).await?;
        if bytes.len() > MAX_INDEX {
            return Err(Error::TooLarge);
        }
        watch.observe(publisher, Some((None, bytes)))
    }
    async fn body(&mut self, source: &Source) -> Result<Download> {
        Ok(Download {
            slot: self.0,
            url: source.url.clone(),
            offset: 0,
            total: 0,
            data: Vec::new(),
            pos: 0,
        })
    }
}
struct Download {
    slot: usize,
    url: String,
    offset: usize,
    total: usize,
    data: Vec<u8>,
    pos: usize,
}
impl Drop for Download {
    fn drop(&mut self) {
        // SAFETY: the worker owns the stream and aborts it without re-entry.
        unsafe { release(self.slot) };
    }
}
impl Remote for Download {
    async fn open(&mut self, path: &str, offset: u64, size: u64) -> Result<()> {
        self.url.push('/');
        self.url.push_str(path);
        self.offset = offset.try_into().map_err(|_| Error::TooLarge)?;
        self.total = size.try_into().map_err(|_| Error::TooLarge)?;
        Ok(())
    }
    async fn read(&mut self, dst: &mut [u8]) -> Result<usize> {
        if self.offset == self.total {
            return Ok(0);
        }
        if self.pos == self.data.len() {
            self.data = chunk(self.slot, &self.url, self.offset, self.total).await?;
            self.pos = 0;
            if self.data.is_empty() || self.data.len() > self.total - self.offset {
                return Err(Error::Integrity);
            }
        }
        let n = dst.len().min(self.data.len() - self.pos);
        dst[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        self.offset += n;
        Ok(n)
    }
}
