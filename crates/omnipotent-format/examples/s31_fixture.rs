//! cargo run -p omnipotent-format --release --example s31_fixture -- BUNDLE QUERIES.bin
//! Produce deterministic non-self query vectors and Rust reference hits for the S31.
use omnipotent_format::{
    DocumentId,
    bundle::{Bundle, Directory, quantize},
};
use std::{env, fs, io::Write};
use zerocopy::IntoBytes;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let bytes = fs::read(args.next().expect("bundle"))?;
    let b = Bundle::parse(&bytes)?;
    let d = Directory::parse(&bytes)?;
    assert!(d.rows >= 100 && d.index_end() <= 15 * 1024 * 1024);
    for i in 0..b.article_count() {
        b.article(DocumentId(i as u32))?;
    }
    for p in b.passages() {
        b.article(p.resource())?
            .excerpt(p.node(), p.start(), p.end())?;
    }
    let mut cases = Vec::new();
    let hash = bytes[..d.index_end() as usize]
        .iter()
        .fold(0x811c9dc5u32, |h, &b| {
            (h ^ u32::from(b)).wrapping_mul(16777619)
        });
    cases.extend((d.index_end() as u32).to_le_bytes());
    cases.extend(hash.to_le_bytes());
    for i in 0..32 {
        let a = &b.vectors()[i * d.rows / 32];
        let other = &b.vectors()[(i * d.rows / 32 + d.rows / 3) % d.rows];
        let q = quantize(&core::array::from_fn(|j| {
            f32::from(a[j]) + f32::from(other[j])
        }))?;
        cases.extend(q.as_bytes());
        for probes in [d.header.clusters(), 2] {
            let hits = b.search(&q, probes, 100, 10)?;
            assert_eq!(hits.len(), 10);
            for h in hits {
                cases.extend(h.row.to_le_bytes());
                cases.extend(h.score.to_le_bytes());
            }
        }
    }
    fs::File::create_new(args.next().expect("output"))?.write_all(&cases)?;
    println!(
        "{} bytes, {} docs, {} passages, {} index bytes, 32 queries",
        bytes.len(),
        b.article_count(),
        d.rows,
        d.index_end()
    );
    Ok(())
}
