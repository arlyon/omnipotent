//! Two Embassy TCP stacks connected by in-memory Ethernet on core 0. A
//! fixture-only route submits one real Wikipedia query at a time to core 1.
use super::{Aligned, Budget, CASE_SIZE, CASES, Flash, Index, Pie, Vector, now, wide, word};
use core::{
    arch::asm,
    cell::OnceCell,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
    task::{Context, Poll},
};
use embassy_futures::join::join;
use embassy_net::{
    Config, Ipv4Address, Ipv4Cidr, Stack, StackResources, StaticConfigV4,
    driver::{Capabilities, Driver, HardwareAddress, LinkState, RxToken, TxToken},
    tcp::TcpSocket,
};
use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex as Raw},
    channel::Channel,
    signal::Signal,
};
use embassy_time::{Duration, Timer, with_timeout};
use embedded_io_async::{Read, Write};
use esp_hal::{handler, interrupt::software::SoftwareInterrupt};
use esp_println::println;
use nanofish::{
    BodyLength, BodyReader, Error, HttpRequest, ResponseWriter, StatusCode, StreamingHandler,
};
use omnipotent_core::jobs::{Completion, Jobs, Ticket};
use omnipotent_index::Work;
use zerocopy::FromBytes;

struct Job {
    seq: usize,
    ticket: Ticket<'static>,
}
enum Reply {
    Ready,
    Stopped(u64),
    Done(Completion<'static, u32>),
}
static JOBS: Jobs<1> = Jobs::new();
static REQUEST: Channel<Raw, Job, 1> = Channel::new();
static REPLY: Channel<Raw, Reply, 1> = Channel::new();
// Serialize each raise with its ISR reset: raise waits for pending-bit readback.
static TO_HOST: Mutex<Raw, OnceCell<SoftwareInterrupt<'static, 3>>> = Mutex::new(OnceCell::new());
static TO_WORKER: Mutex<Raw, OnceCell<SoftwareInterrupt<'static, 2>>> = Mutex::new(OnceCell::new());
static NOTICE: Signal<Raw, ()> = Signal::new();
static READY: AtomicBool = AtomicBool::new(false);
static WAITS: AtomicU32 = AtomicU32::new(0);
static START: AtomicBool = AtomicBool::new(false);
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
    TO_HOST.lock(|slot| {
        line.set_interrupt_handler(to_host);
        assert!(slot.set(line).is_ok());
    });
}
pub fn worker_irq(mut line: SoftwareInterrupt<'static, 2>) {
    TO_WORKER.lock(|slot| {
        line.set_interrupt_handler(to_worker);
        assert!(slot.set(line).is_ok());
    });
}
fn notify(r: Reply) {
    assert!(REPLY.try_send(r).is_ok());
    TO_HOST.lock(|line| line.get().unwrap().raise());
}
fn job() -> Job {
    loop {
        if let Ok(j) = REQUEST.try_receive() {
            return j;
        }
        // SAFETY: only the bare-metal worker runs here, with interrupts
        // initially enabled. Mask locally across flag check and WFI so a
        // concurrent submission either sets READY or leaves a pending IRQ.
        unsafe {
            asm!("csrci mstatus,8");
        }
        if !READY.swap(false, SeqCst) {
            WAITS.fetch_add(1, SeqCst);
            unsafe {
                asm!("wfi");
            }
        }
        unsafe {
            asm!("csrsi mstatus,8");
        }
    }
}
async fn next() -> Reply {
    loop {
        if let Ok(r) = REPLY.try_receive() {
            return r;
        }
        NOTICE.wait().await;
    }
}

pub(super) async fn compute(idx: &Index<'_>, work: &mut Work, meta: &[u8], budget: Budget) -> ! {
    notify(Reply::Ready);
    loop {
        let job = job();
        let active = job.ticket.start().expect("injection must follow dispatch");
        let token = active.token();
        let case = &meta[40 + job.seq * CASE_SIZE..][..CASE_SIZE];
        let q = Aligned(Vector::read_from_bytes(&case[..256]).unwrap());
        let mut pie = Pie::new(false);
        pie.gather = true;
        pie.start = now();
        let mut io = [Flash {
            token: Some(token),
            length: word(meta, 8),
            pos: 0,
            bytes: 0,
            calls: 0,
            micros: 0,
        }];
        START.store(true, SeqCst);
        match idx
            .search_cancellable(&mut io, work, &mut pie, &q.0, budget, || {
                token.is_cancelled()
            })
            .await
        {
            Err(omnipotent_index::Error::Cancelled) => {
                assert!(token.is_cancelled());
                drop(active);
                notify(Reply::Stopped(now()));
            }
            Ok(r) => {
                assert_eq!(r.hits.len(), 10);
                for (h, e) in r.hits.iter().zip(case[256..].as_chunks::<16>().0) {
                    assert_eq!(h.bundle as usize, word(e, 0));
                    assert_eq!(h.row as usize, word(e, 4));
                    assert_eq!(h.score, wide(e, 8) as i64);
                }
                notify(Reply::Done(active.finish(r.hits[0].row).unwrap()));
            }
            Err(e) => panic!("search: {e:?}"),
        }
    }
}

struct Packet(usize, [u8; 640]);
type Wire = Channel<Raw, Packet, 4>;
struct Link(u8, &'static Wire, &'static Wire);
struct Tx(&'static Wire);
impl RxToken for Packet {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(mut self, f: F) -> R {
        f(&mut self.1[..self.0])
    }
}
impl TxToken for Tx {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut p = Packet(len, [0; 640]);
        let r = f(&mut p.1[..len]);
        assert!(self.0.try_send(p).is_ok());
        r
    }
}
impl Driver for Link {
    type RxToken<'a> = Packet;
    type TxToken<'a> = Tx;
    fn receive(&mut self, cx: &mut Context) -> Option<(Packet, Tx)> {
        let tx = self.transmit(cx)?;
        match self.1.poll_receive(cx) {
            Poll::Ready(rx) => Some((rx, tx)),
            Poll::Pending => None,
        }
    }
    fn transmit(&mut self, cx: &mut Context) -> Option<Tx> {
        self.2
            .poll_ready_to_send(cx)
            .is_ready()
            .then_some(Tx(self.2))
    }
    fn link_state(&mut self, _: &mut Context) -> LinkState {
        LinkState::Up
    }
    fn capabilities(&self) -> Capabilities {
        let mut c = Capabilities::default();
        c.max_transmission_unit = 640;
        c.max_burst_size = Some(1);
        c
    }
    fn hardware_address(&self) -> HardwareAddress {
        HardwareAddress::Ethernet([2, 0, 0, 0, 0, self.0])
    }
}
fn ip(i: u8) -> Ipv4Address {
    Ipv4Address::new(192, 0, 2, i)
}
fn config(i: u8) -> Config {
    Config::ipv4_static(StaticConfigV4 {
        address: Ipv4Cidr::new(ip(i), 24),
        gateway: None,
        dns_servers: Default::default(),
    })
}
#[embassy_executor::task(pool_size = 2)]
async fn network(mut runner: embassy_net::Runner<'static, Link>) {
    runner.run().await;
}

struct Host(usize);
impl StreamingHandler for Host {
    async fn handle<S: Read + Write, const N: usize>(
        &mut self,
        req: &HttpRequest<'_>,
        _: &mut BodyReader<'_>,
        out: &mut ResponseWriter<'_, S, N>,
    ) -> Result<(), Error> {
        assert_eq!(req.route_path(), "/search");
        let (owner, ticket) = JOBS.submit().unwrap();
        assert!(
            REQUEST
                .try_send(Job {
                    seq: self.0,
                    ticket
                })
                .is_ok()
        );
        TO_WORKER.lock(|line| line.get().unwrap().raise());
        let Reply::Done(done) = next().await else {
            panic!("unexpected reply")
        };
        let row = owner.accept(done).ok().unwrap();
        out.send_head(StatusCode::Ok, &[], BodyLength::Known(4))
            .await?;
        out.write(&row.to_le_bytes()).await
    }
}
async fn server(stack: Stack<'static>, seq: usize, mode: usize) -> u64 {
    let mut rx = [0; 1024];
    let mut tx = [0; 1024];
    let mut sock = TcpSocket::new(stack, &mut rx, &mut tx);
    sock.accept(8080).await.unwrap();
    let mut host = Host(seq);
    let deadline = if mode == 1 {
        Duration::from_millis(3)
    } else {
        Duration::from_millis(500)
    };
    let end = crate::http::serve_handler(&mut sock, &mut host, deadline).await;
    let dropped = now();
    match end {
        Err(crate::http::Failure::Reset) => assert_eq!(mode, 0),
        Err(crate::http::Failure::Http) => panic!("http error"),
        Err(crate::http::Failure::Deadline) => {
            assert_eq!(mode, 1);
            sock.abort();
            let _ = sock.flush().await;
        }
        Ok(()) => {
            assert!(mode >= 2);
            sock.close();
            sock.flush().await.unwrap();
        }
    }
    dropped
}
async fn client(stack: Stack<'static>, mode: usize) -> u64 {
    let mut rx = [0; 1024];
    let mut tx = [0; 1024];
    let mut sock = TcpSocket::new(stack, &mut rx, &mut tx);
    sock.connect((ip(1), 8080)).await.unwrap();
    sock.write_all(b"GET /search HTTP/1.1\r\nHost: board\r\n\r\n")
        .await
        .unwrap();
    while !START.load(SeqCst) {
        Timer::after_micros(40).await;
    }
    if mode == 0 {
        Timer::after_micros(1700).await;
        let sent = now();
        sock.abort();
        let _ = sock.flush().await;
        return sent;
    }
    if mode == 2 {
        sock.close();
    }
    let mut out = [0; 512];
    let mut n = 0;
    loop {
        match sock.read(&mut out[n..]).await {
            Ok(0) | Err(_) => break,
            Ok(k) => n += k,
        }
    }
    if mode == 1 {
        assert_eq!(n, 0);
    } else {
        assert!(out.starts_with(b"HTTP/1.1 200"));
        let off = out[..n].windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        assert_eq!(n, off + 4);
        sock.close();
        let _ = sock.flush().await;
    }
    0
}
pub fn start() -> ! {
    static EXECUTOR: static_cell::StaticCell<esp_rtos::embassy::Executor> =
        static_cell::StaticCell::new();
    EXECUTOR
        .init(esp_rtos::embassy::Executor::new())
        .run(|spawner| spawner.spawn(run(spawner).unwrap()))
}

#[embassy_executor::task]
async fn run(spawner: embassy_executor::Spawner) -> ! {
    static A: Wire = Wire::new();
    static B: Wire = Wire::new();
    static S: static_cell::StaticCell<StackResources<4>> = static_cell::StaticCell::new();
    static C: static_cell::StaticCell<StackResources<4>> = static_cell::StaticCell::new();
    let (s, rs) = embassy_net::new(
        Link(1, &A, &B),
        config(1),
        S.init(StackResources::new()),
        13,
    );
    let (c, rc) = embassy_net::new(
        Link(2, &B, &A),
        config(2),
        C.init(StackResources::new()),
        27,
    );
    spawner.spawn(network(rs).unwrap());
    spawner.spawn(network(rc).unwrap());
    assert!(matches!(next().await, Reply::Ready));
    println!("http ready");
    for seq in 0..CASES {
        // Reset, successful replay, deadline, successful half-close replay.
        for mode in [0, 3, 1, 2] {
            START.store(false, SeqCst);
            let (dropped, sent) = with_timeout(
                Duration::from_secs(2),
                join(server(s, seq, mode), client(c, mode)),
            )
            .await
            .unwrap();
            if mode < 2 {
                let Reply::Stopped(stopped) = with_timeout(Duration::from_millis(100), next())
                    .await
                    .unwrap()
                else {
                    panic!("missing ack")
                };
                println!(
                    "http seq={} mode={} stop={} reset={}",
                    seq,
                    mode,
                    stopped.saturating_sub(dropped),
                    if mode == 0 { stopped - sent } else { 0 }
                );
            } else {
                println!("http seq={} mode={} ok", seq, mode);
            }
        }
    }
    println!("S31 HTTP PASS waits={}", WAITS.load(SeqCst));
    core::future::pending().await
}
