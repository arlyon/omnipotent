//! Opt-in, single-client search over a fully cached OMNIPQ8 fixture. USB provisions
//! the station in RAM; no network credentials are part of this image.
extern crate alloc;
use super::{Aligned, Budget, Index, Pie, Vector, now, word};
use alloc::vec::Vec;
use core::{
    arch::asm,
    cell::OnceCell,
    sync::atomic::{AtomicBool, Ordering::SeqCst},
};
use embassy_net::{Stack, StackResources, tcp::TcpSocket};
use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex as Raw},
    channel::Channel,
    signal::Signal,
};
use embassy_time::{Duration, Timer, with_timeout};
use embedded_io_async::{Read, Write};
use esp_hal::{
    Blocking, handler, interrupt::software::SoftwareInterrupt, peripherals::WIFI,
    usb::usb_serial_jtag::UsbSerialJtag,
};
use esp_println::println;
use esp_radio::wifi::{
    AuthenticationMethodConfig, Config, ControllerConfig, Interface, Ssid, WifiController,
    scan::ScanConfig, sta::StationConfig,
};
use nanofish::{
    BodyLength, BodyReader, Error, HttpHeader, HttpMethod, HttpRequest, ResponseWriter, StatusCode,
    StreamingHandler,
};
use omnipotent_core::jobs::{Completion, Jobs, Ticket};
use omnipotent_index::Work;
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    embedding: Vec<i8>,
}

#[derive(serde::Serialize)]
struct Hit {
    row: u32,
    score: i64,
    document: u32,
    node: u32,
    start: u32,
    end: u32,
}
#[derive(serde::Serialize)]
struct Page {
    us: u64,
    hits: [Hit; 10],
}
struct Job {
    q: Vector,
    ticket: Ticket<'static>,
}
static JOBS: Jobs<1> = Jobs::new();
static REQUEST: Channel<Raw, Job, 1> = Channel::new();
static REPLY: Signal<Raw, Completion<'static, Option<Page>>> = Signal::new();
static TO_HOST: Mutex<Raw, OnceCell<SoftwareInterrupt<'static, 3>>> = Mutex::new(OnceCell::new());
static TO_WORKER: Mutex<Raw, OnceCell<SoftwareInterrupt<'static, 2>>> = Mutex::new(OnceCell::new());
static NOTICE: Signal<Raw, ()> = Signal::new();
static READY: AtomicBool = AtomicBool::new(false);
#[handler]
fn to_worker() {
    TO_WORKER.lock(|line| line.get().unwrap().reset());
    READY.store(true, SeqCst);
}
#[handler]
fn to_host() {
    TO_HOST.lock(|line| line.get().unwrap().reset());
    NOTICE.signal(());
}
pub fn host_irq(mut line: SoftwareInterrupt<'static, 3>) {
    TO_HOST.lock(|s| {
        line.set_interrupt_handler(to_host);
        assert!(s.set(line).is_ok())
    });
}
pub fn worker_irq(mut line: SoftwareInterrupt<'static, 2>) {
    TO_WORKER.lock(|s| {
        line.set_interrupt_handler(to_worker);
        assert!(s.set(line).is_ok())
    });
}
fn job() -> Job {
    loop {
        if let Ok(j) = REQUEST.try_receive() {
            return j;
        }
        // SAFETY: only the bare-metal worker, initially interruptible. Mask
        // across the flag check and WFI so a submission leaves a pending IRQ.
        unsafe {
            asm!("csrci mstatus,8");
            if !READY.swap(false, SeqCst) {
                asm!("wfi");
            }
            asm!("csrsi mstatus,8");
        }
    }
}
pub(super) async fn compute(idx: &Index<'_>, work: &mut Work, budget: Budget, refs: &[u8]) -> ! {
    TO_HOST.lock(|s| s.get().unwrap().raise());
    loop {
        let Job { ticket, q } = job();
        let Some(w) = ticket.start() else { continue };
        let token = w.token();
        let q = Aligned(q);
        let mut pie = Pie::new(false);
        pie.gather = true;
        // Use the buffered &mut R adapter: a Cursor by value advertises an
        // empty mapping that would take precedence over cached PQ codes.
        // A cache miss fails without accessing ROM flash after Wi-Fi starts.
        let mut empty = omnipotent_index::Cursor::new(&[]);
        let mut io = [&mut empty];
        let start = now();
        pie.start = start;
        let result = idx
            .search_cancellable(&mut io, work, &mut pie, &q.0, budget, || {
                token.is_cancelled()
            })
            .await;
        let page = result.ok().filter(|r| r.hits.len() == 10).map(|r| Page {
            us: now() - start,
            hits: core::array::from_fn(|i| {
                let h = &r.hits[i];
                let b = &refs[h.row as usize * 16..];
                Hit {
                    row: h.row,
                    score: h.score,
                    document: word(b, 0) as u32,
                    node: word(b, 4) as u32,
                    start: word(b, 8) as u32,
                    end: word(b, 12) as u32,
                }
            }),
        });
        if let Some(done) = w.finish(page) {
            REPLY.signal(done);
            TO_HOST.lock(|s| s.get().unwrap().raise());
        }
    }
}
async fn search(bytes: &[u8]) -> Result<Vec<u8>, StatusCode> {
    let q = serde_json::from_slice::<Query>(bytes).map_err(|_| StatusCode::BadRequest)?;
    if q.embedding.contains(&-128) || q.embedding.iter().all(|v| *v == 0) {
        return Err(StatusCode::BadRequest);
    }
    let q: Vector = q.embedding.try_into().map_err(|_| StatusCode::BadRequest)?;
    let (owner, ticket) = JOBS.submit().ok_or(StatusCode::ServiceUnavailable)?;
    REQUEST
        .try_send(Job { q, ticket })
        .map_err(|_| StatusCode::ServiceUnavailable)?;
    TO_WORKER.lock(|s| s.get().unwrap().raise());
    loop {
        // A disconnected owner can leave a reply behind. Only consume the
        // result matching this request's slot and generation.
        if let Some(done) = REPLY.try_take()
            && let Ok(result) = owner.accept(done)
        {
            let page = result.ok_or(StatusCode::InternalServerError)?;
            return serde_json::to_vec(&page).map_err(|_| StatusCode::InternalServerError);
        }
        NOTICE.wait().await;
    }
}
struct Host;
impl StreamingHandler for Host {
    async fn handle<S: Read + Write, const N: usize>(
        &mut self,
        req: &HttpRequest<'_>,
        body: &mut BodyReader<'_>,
        out: &mut ResponseWriter<'_, S, N>,
    ) -> Result<(), Error> {
        let reply = if req.route_path() != "/search" {
            Err(StatusCode::NotFound)
        } else if req.method != HttpMethod::POST {
            Err(StatusCode::MethodNotAllowed)
        } else if req
            .header("Content-Type")
            .is_none_or(|s| !s.eq_ignore_ascii_case("application/json"))
        {
            Err(StatusCode::UnsupportedMediaType)
        } else if !matches!(req.content_length(), Some(1..=2048)) {
            Err(StatusCode::BadRequest)
        } else {
            let bytes = body.all(out).await?;
            search(bytes).await
        };
        let (status, data) = match reply {
            Ok(d) => (StatusCode::Ok, d),
            Err(s) => (s, b"{}".to_vec()),
        };
        out.send_head(
            status,
            &[HttpHeader::content_type("application/json")],
            BodyLength::Known(data.len()),
        )
        .await?;
        out.write(&data).await
    }
}
type Usb = UsbSerialJtag<'static, Blocking>;
pub fn start(wifi: WIFI<'static>, usb: Usb) -> ! {
    static EXEC: static_cell::StaticCell<esp_rtos::embassy::Executor> =
        static_cell::StaticCell::new();
    EXEC.init(esp_rtos::embassy::Executor::new())
        .run(|sp| sp.spawn(run(sp, wifi, usb).unwrap()))
}
#[embassy_executor::task]
async fn network(mut runner: embassy_net::Runner<'static, Interface>) {
    runner.run().await;
}
#[embassy_executor::task]
async fn server(stack: Stack<'static>) {
    let mut rx = [0; 4096];
    let mut tx = [0; 4096];
    let mut socket = TcpSocket::new(stack, &mut rx, &mut tx);
    loop {
        stack.wait_config_up().await;
        if socket.accept(80).await.is_err() {
            Timer::after_millis(100).await;
            continue;
        }
        if crate::http::serve_handler(&mut socket, &mut Host, Duration::from_secs(5))
            .await
            .is_ok()
        {
            socket.close();
            let _ = with_timeout(Duration::from_secs(1), socket.flush()).await;
        }
        socket.abort();
        let _ = with_timeout(Duration::from_secs(1), socket.flush()).await;
    }
}
async fn packet(usb: &mut Usb, buf: &mut [u8]) -> usize {
    let mut n = 0;
    loop {
        let mut b = [0];
        if usb.read_buffered(&mut b).unwrap_or_default() == 0 {
            Timer::after_millis(2).await;
            continue;
        }
        if b[0] == b'\n' {
            return if n <= buf.len() { n } else { 0 };
        }
        if let Some(slot) = buf.get_mut(n) {
            *slot = b[0];
        }
        n = n.saturating_add(1);
    }
}
#[embassy_executor::task]
async fn run(sp: embassy_executor::Spawner, wifi: WIFI<'static>, mut usb: Usb) -> ! {
    NOTICE.wait().await;
    println!("READY USB");
    let mut buf = [0; 2048];
    loop {
        let len = packet(&mut usb, &mut buf).await;
        if buf[..len] == *b"WIFI" {
            break;
        }
        match search(&buf[..len]).await {
            Ok(d) => println!("RESULT {}", core::str::from_utf8(&d).unwrap()),
            Err(s) => println!("ERROR {:?}", s),
        }
    }
    println!("SSID READY");
    let len = packet(&mut usb, &mut buf).await;
    let ssid = Ssid::try_from(&buf[..len]).unwrap();
    let interface = Interface::station();
    let station = StationConfig::default().with_ssid(ssid);
    let mut controller = WifiController::new(
        wifi,
        ControllerConfig::default().with_initial_config(Config::Station(station.clone())),
    )
    .unwrap_or_else(|_| panic!("radio init"));
    for i in 0..3 {
        let found = controller
            .scan_async(&ScanConfig::default().with_max(64))
            .await
            .unwrap_or_else(|_| panic!("scan"));
        println!(
            "SCAN {} count={} matches={}",
            i,
            found.len(),
            found.iter().filter(|a| a.ssid == ssid).count()
        );
        if let Some(a) = found.iter().find(|a| a.ssid == ssid) {
            println!("MATCH channel={} rssi={}", a.channel, a.signal_strength);
            break;
        }
        if i == 2 {
            println!("NO MATCH");
            core::future::pending::<()>().await;
        }
        Timer::after_millis(750).await;
    }
    let len = packet(&mut usb, &mut buf).await;
    let pass = core::str::from_utf8(&buf[..len])
        .ok()
        .and_then(|s| s.try_into().ok())
        .unwrap_or_else(|| panic!("invalid key"));
    buf.fill(0);
    controller
        .set_config(&Config::Station(station.with_authentication(
            AuthenticationMethodConfig::Wpa2Personal(pass),
        )))
        .unwrap_or_else(|_| panic!("config"));
    let rng = esp_hal::rng::Rng::new();
    let seed = (u64::from(rng.random()) << 32) | u64::from(rng.random());
    static RES: static_cell::StaticCell<StackResources<4>> = static_cell::StaticCell::new();
    let (stack, runner) = embassy_net::new(
        interface,
        embassy_net::Config::dhcpv4(Default::default()),
        RES.init(StackResources::new()),
        seed,
    );
    sp.spawn(network(runner).unwrap());
    sp.spawn(server(stack).unwrap());
    loop {
        if controller.connect_async().await.is_ok() {
            println!("CONNECTED");
            stack.wait_config_up().await;
            if let Some(c) = stack.config_v4() {
                println!("IP {}", c.address.address());
            }
            let _ = controller.wait_for_disconnect_async().await;
        } else {
            println!("JOIN FAILED");
        }
        Timer::after_secs(5).await;
    }
}
