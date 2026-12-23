//! Isolate PQ movement and scoring. No routing, LUT construction or reranking.
use super::*;
use omnipotent_format::bundle::Directory;
use omnipotent_index::PAGE;

#[derive(Clone, Copy, Debug)]
enum Mode {
    Mapped,
    Direct,
    Staged,
}

fn cycles() -> u32 {
    let value;
    // SAFETY: read-only cycle counter, measured on the submitting core.
    unsafe { asm!("rdcycle {}", out(reg) value, options(nostack)) };
    value
}

/// Exercise the whole catalog with ten logical aliases of one expanded shard.
/// Repeated rows stress ties. This measures throughput, not retrieval quality.
pub async fn global(source: &[u8], arena: &'static mut [u8], work: &mut Work) {
    const ROWS: usize = 16384;
    let (data, cache) = arena.split_at_mut(5 * 1024 * 1024);
    let bundle = &source[DATA..];
    let d = Directory::parse(bundle).unwrap();
    if d.header.clusters() < 8 || d.rows == 0 {
        println!("Need eight clusters and a nonempty shard for global sweep");
        return;
    }
    let head = d.codes_offset();
    data[..head].copy_from_slice(&bundle[..head]);
    for i in 0..=d.header.clusters() {
        data[32 + i * 4..36 + i * 4].copy_from_slice(&((i.min(8) * ROWS / 8) as u32).to_le_bytes());
    }
    let mut end = head;
    for (start, width) in [
        (head, 32),
        (d.vectors_offset() as usize, 256),
        (d.norms_offset() as usize, 4),
    ] {
        let original = &bundle[start..start + d.rows * width];
        for chunk in data[end..end + ROWS * width].chunks_mut(original.len()) {
            chunk.copy_from_slice(&original[..chunk.len()]);
        }
        end += ROWS * width;
    }
    let mut sources: [Cursor<'static>; SLOTS] =
        core::array::from_fn(|_| Cursor::shared(&data[..end]));
    let mut index = Index::new(&mut cache[..1024 * 1024], SLOTS).unwrap();
    for (i, src) in sources.iter_mut().enumerate() {
        index.mount(i, src, work).await.unwrap();
    }
    let q = Aligned(Vector::read_from_bytes(&source[HEADER..HEADER + 256]).unwrap());
    let budget = Budget {
        roots: usize::MAX,
        lists: 80,
        shortlist: 128,
        scan_bytes: u64::MAX,
        block_bytes: 512,
    };
    let mut reference = None;
    for mapped in [false, true] {
        for dual in [false, true] {
            let mut pie = Pie::new(dual);
            let t = now();
            pie.start = t;
            let result = if mapped {
                index
                    .search(&mut sources, work, &mut pie, &q.0, budget)
                    .await
            } else {
                index
                    .search(&mut sources.each_mut(), work, &mut pie, &q.0, budget)
                    .await
            }
            .unwrap();
            pie.begin(Phase::Route);
            let stats = result.stats;
            assert_eq!(stats.pq_bytes, 5 * 1024 * 1024);
            let copies = stats.pq_buffered_bytes + pie.copies as u64;
            assert_eq!(copies == 0, mapped);
            if let Some(expected) = &reference {
                assert_eq!(expected, &result.hits);
            } else {
                reference = Some(result.hits);
            }
            println!(
                "global mapped={} dual={} bytes={} scan_us={} total_us={} copies={}",
                mapped,
                dual,
                stats.pq_bytes,
                pie.times[Phase::Scan as usize],
                pie.start - t,
                copies
            );
        }
    }
}

pub fn run(bundle: &[u8], arena: &'static mut [u8]) {
    const MIB: usize = 1024 * 1024;
    let dir = Directory::parse(bundle).unwrap();
    let sample = &bundle[dir.codes_offset()..dir.vectors_offset() as usize];
    // Keep fragment gaps out of the logical input; every mode scores the same rows.
    let data = &mut arena[..16 * MIB];
    for chunk in data.chunks_mut(sample.len()) {
        chunk.copy_from_slice(&sample[..chunk.len()]);
    }
    let data: &'static [u8] = data;
    let mut state = 17u32;
    let lut: Lut = core::array::from_fn(|_| {
        core::array::from_fn(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 24) as i8
        })
    });
    let mut scratch = Aligned([0u8; PAGE]);
    let mut reference = Candidates::NEW;
    let mut top = Candidates::NEW;
    for (size, limit, fragmented) in [
        (128 * 1024, 10, false),
        (128 * 1024, 100, false),
        (128 * 1024, 128, false),
        (128 * 1024, 256, false),
        (MIB, 100, true),
        (4 * MIB, 256, false),
        (8 * MIB, 128, true),
    ] {
        for power in 9..=17 {
            if (size == 128 * 1024 && limit != 128 && power != 11)
                || (size != 128 * 1024 && ![11, 13, 17].contains(&power))
            {
                continue;
            }
            let list = 1usize << power;
            let stride = if fragmented { list * 2 } else { list };
            reference.reset(limit);
            for i in 0..size / list {
                let start = i * stride;
                reference.score(
                    Batch::unscaled((i * list / 32) as u32),
                    &lut,
                    data[start..start + list].as_chunks::<32>().0,
                );
            }
            for mode in [Mode::Mapped, Mode::Direct, Mode::Staged] {
                for dual in [false, true] {
                    let mut pie = Pie::new(dual);
                    let start = now();
                    let before = cycles();
                    top.reset(limit);
                    pie.start_scan(limit);
                    if dual {
                        worker::table(&lut);
                    }
                    for i in 0..size / list {
                        for j in (0..list).step_by(PAGE) {
                            let n = list.min(PAGE);
                            let src = &data[i * stride + j..][..n];
                            let batch = Batch::unscaled(((i * list + j) / 32) as u32);
                            match mode {
                                Mode::Mapped => {
                                    pie.scan_shared(&mut top, batch, &lut, src.as_chunks::<32>().0)
                                }
                                Mode::Direct if dual && let Some(mut page) = worker::lease() => {
                                    page[..n].copy_from_slice(src);
                                    pie.copies += n;
                                    pie.scan_owned(&mut top, batch, &lut, page, 0..n);
                                }
                                Mode::Direct => {
                                    scratch.0[..n].copy_from_slice(src);
                                    pie.copies += n;
                                    top.score(batch, &lut, scratch.0[..n].as_chunks::<32>().0);
                                }
                                Mode::Staged => {
                                    scratch.0[..n].copy_from_slice(src);
                                    pie.copies += n;
                                    pie.scan(
                                        &mut top,
                                        batch,
                                        &lut,
                                        scratch.0[..n].as_chunks::<32>().0,
                                    );
                                }
                            }
                        }
                    }
                    pie.finish_scan(&mut top);
                    let per_row = cycles().wrapping_sub(before) / (size / 32) as u32;
                    let elapsed = now() - start;
                    assert!(reference.same_ranks(&top));
                    println!(
                        "sweep {} {} {} {} {:?} {} us={} copies={} jobs={} join={} updates={} fill={} cycles_per_row={}",
                        size,
                        list,
                        limit,
                        fragmented,
                        mode,
                        dual,
                        elapsed,
                        pie.copies,
                        pie.jobs,
                        pie.wait,
                        top.updates(),
                        list.min(PAGE) * 100 / PAGE,
                        per_row
                    );
                }
            }
        }
    }
    println!("S31 sweep PASS");
}
