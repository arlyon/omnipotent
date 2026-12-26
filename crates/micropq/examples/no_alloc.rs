//! Link probe, not a bootable image. No startup code, board support or allocator.
//! cargo build --release -p micropq --example no_alloc --target riscv32imafc-unknown-none-elf
#![cfg_attr(target_os = "none", no_std, no_main)]

use core::hint::black_box;
use micropq::{Budget, Cursor, Index, Scalar, Work};

fn probe(lex: &[u8], vectors: &[u8]) {
    let query = microbm25::Query::parse(black_box("radio AND signal")).unwrap();
    let segment = microbm25::Segment::open(lex).unwrap();
    black_box(microbm25::search::<10>(&[segment], &query)).unwrap();
    let mut cache = [0; 16384];
    let mut work = Work::NEW;
    let mut idx = Index::new(&mut cache, 1).unwrap();
    let mut source = Cursor::new(vectors);
    embassy_futures::block_on(async {
        idx.mount(0, &mut source, &mut work).await.unwrap();
        let budget = Budget {
            roots: 8,
            lists: 8,
            shortlist: 100,
            scan_bytes: 65536,
            block_bytes: 512,
        };
        black_box(
            idx.search(
                &mut [source],
                &mut work,
                &mut Scalar,
                black_box(&[1; 256]),
                budget,
            )
            .await,
        )
        .unwrap();
    });
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[cfg(target_os = "none")]
// SAFETY: this standalone link probe defines the only entry symbol.
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    black_box(probe as fn(&[u8], &[u8]));
    loop {
        core::hint::spin_loop();
    }
}

#[cfg(not(target_os = "none"))]
fn main() {
    black_box(probe as fn(&[u8], &[u8]));
}
