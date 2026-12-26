//! FIFO ordering keeps each descriptor paired with the correct lookup table.
//! Core 0 has no PIE. Delegation trades transfers and queueing for parallel
//! scalar work; the PIE-capable core 1 always uses the prepared gather kernel.
use embassy_futures::block_on;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};
use omnipotent_format::bundle::{Code, Lut};
use omnipotent_index::{Batch, Candidates, PAGE, PageLease};
use static_cell::ConstStaticCell;
use zerocopy::IntoBytes;

type Page = &'static mut [u8; PAGE];
type Queue<T, const N: usize> = Channel<CriticalSectionRawMutex, T, N>;
enum Command {
    Reset(usize),
    Table(PageLease),
    Score(PageLease, core::ops::Range<usize>, Batch),
    Mapped(&'static [Code], Batch),
    Finish,
    #[cfg(feature = "cancel-bench")]
    Cancel(omnipotent_core::jobs::Request<'static>, u64),
}
static JOBS: Queue<Command, 4> = Queue::new();
static FREE: Queue<Page, 2> = Queue::new();
static RESULTS: Queue<&'static mut Candidates, 1> = Queue::new();
static RETURN: Queue<&'static mut Candidates, 1> = Queue::new();

pub fn serve() -> ! {
    static A: ConstStaticCell<super::Aligned<[u8; PAGE]>> =
        ConstStaticCell::new(super::Aligned([0; PAGE]));
    static B: ConstStaticCell<super::Aligned<[u8; PAGE]>> =
        ConstStaticCell::new(super::Aligned([0; PAGE]));
    static HEAP: ConstStaticCell<Candidates> = ConstStaticCell::new(Candidates::NEW);
    let mut top = HEAP.take();
    let mut lut = [[0i8; 256]; 32];
    recycle(&mut A.take().0);
    recycle(&mut B.take().0);
    loop {
        match block_on(JOBS.receive()) {
            Command::Reset(limit) => top.reset(limit),
            Command::Table(page) => lut.as_mut_bytes().copy_from_slice(&page[..]),
            Command::Score(page, bytes, batch) => {
                top.score(batch, &lut, page[bytes].as_chunks::<32>().0)
            }
            Command::Mapped(codes, batch) => top.score(batch, &lut, codes),
            #[cfg(feature = "cancel-bench")]
            Command::Cancel(owner, at) => {
                while super::now() < at {
                    core::hint::spin_loop();
                }
                let sent = super::now();
                drop(owner);
                block_on(CANCELLED.send(sent));
            }
            Command::Finish => {
                block_on(RESULTS.send(top));
                top = block_on(RETURN.receive());
            }
        }
    }
}
#[cfg(feature = "cancel-bench")]
static CANCELLED: Queue<u64, 1> = Queue::new();

#[cfg(feature = "cancel-bench")]
pub fn cancel_at(owner: omnipotent_core::jobs::Request<'static>, at: u64) {
    block_on(JOBS.send(Command::Cancel(owner, at)));
}

#[cfg(feature = "cancel-bench")]
pub fn cancellation_time() -> u64 {
    block_on(CANCELLED.receive())
}

fn recycle(page: Page) {
    assert!(FREE.try_send(page).is_ok());
}
pub fn lease() -> Option<PageLease> {
    FREE.try_receive().ok().map(|p| PageLease::new(p, recycle))
}
pub fn start(limit: usize) {
    block_on(JOBS.send(Command::Reset(limit)));
}
pub fn table(lut: &Lut) {
    let mut page = PageLease::new(block_on(FREE.receive()), recycle);
    page[..].copy_from_slice(lut.as_bytes());
    block_on(JOBS.send(Command::Table(page)));
}
pub fn owned(batch: Batch, page: PageLease, bytes: core::ops::Range<usize>) {
    block_on(JOBS.send(Command::Score(page, bytes, batch)));
}
pub fn mapped(batch: Batch, codes: &'static [Code]) -> bool {
    JOBS.try_send(Command::Mapped(codes, batch)).is_ok()
}
pub fn finish(top: &mut Candidates) {
    block_on(JOBS.send(Command::Finish));
    let other = block_on(RESULTS.receive());
    top.merge(other);
    block_on(RETURN.send(other));
}
