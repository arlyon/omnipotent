//! Read-only OMNIBIN v1 NOR benchmark. No Wi-Fi, second core, or SD performance model.
use super::{BASE, flash, now};
use esp_println::println;
use omnipotent_decoder::{Decoder, Error};
use omnipotent_format::DocumentId;

pub(super) fn arena_bytes() -> usize {
    let bytes = option_env!("OMNIPOTENT_ARENA_BYTES")
        .unwrap_or("2097152")
        .parse()
        .expect("invalid OMNIPOTENT_ARENA_BYTES");
    assert!((1..=8 * 1024 * 1024).contains(&bytes));
    bytes
}

pub(super) fn run(arena: &mut [u8]) -> ! {
    let len: usize = env!(
        "OMNIPOTENT_V1_BYTES",
        "set OMNIPOTENT_V1_BYTES to the exact fixture length"
    )
    .parse()
    .expect("invalid fixture length");
    assert!(len <= 32 * 1024 * 1024 - BASE);
    let read = |offset: u64, buf: &mut [u8]| {
        let pos = usize::try_from(offset).map_err(|_| Error::Io)?;
        if pos > len || buf.len() > len - pos {
            return Err(Error::Io);
        }
        flash::read(BASE + pos, buf);
        Ok(())
    };
    let start = now();
    let capacity = arena.len();
    let mut decoder = Decoder::open(arena, len as u64, read).expect("v1 mount");
    let count = decoder.articles().min(64);
    println!(
        "V1 NOR bytes={} articles={} arena={} fixed={} mount_us={}",
        len,
        decoder.articles(),
        capacity,
        capacity - decoder.scratch_bytes(),
        now() - start
    );
    let mut oversized = 0;
    for i in 0..count {
        // Alternate between both ends of the file, including first and last.
        let step = i / 2 * decoder.articles() / count;
        let id = if i % 2 == 0 {
            step
        } else {
            decoder.articles() - 1 - step
        };
        let mut io = 0;
        let mut bytes = 0;
        let start = now();
        let result = decoder.article(DocumentId(id), |pos, buf| {
            let t = now();
            read(pos, buf)?;
            io += now() - t;
            bytes += buf.len();
            Ok(())
        });
        let total = now() - start;
        match result {
            Ok(raw) => println!(
                "V1 id={} read={} raw={} io_us={} decode_parse_us={} total_us={}",
                id,
                bytes,
                raw.len(),
                io,
                total - io,
                total
            ),
            Err(Error::TooLarge) => {
                oversized += 1;
                println!("V1 id={} oversized", id);
            }
            Err(e) => panic!("v1 article {id}: {e:?}"),
        }
    }
    println!(
        "V1 complete checked={} oversized={}",
        count - oversized,
        oversized
    );
    loop {
        core::hint::spin_loop()
    }
}
