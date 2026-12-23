//! Core 0 drops the owner while core 1 runs the real search. Measure until
//! the worker guard releases the slot, not just until a flag is observed.
use super::{
    Aligned, Budget, CASE_SIZE, Flash, Index, Kernel, MANIFEST, Phase, Pie, Vector, now, wide, word,
};
use crate::worker;
use esp_println::println;
use omnipotent_core::jobs::Jobs;
use omnipotent_index::{Error, Results, Work};
use zerocopy::FromBytes;

static JOBS: Jobs<1> = Jobs::new();

fn validate(case: &[u8], result: &Results) {
    assert_eq!(result.hits.len(), 10);
    for (hit, expected) in result.hits.iter().zip(case[256..].as_chunks::<16>().0) {
        assert_eq!(hit.bundle as usize, word(expected, 0));
        assert_eq!(hit.row as usize, word(expected, 4));
        assert_eq!(hit.score, wide(expected, 8) as i64);
    }
}

pub(super) async fn measure(
    idx: &Index<'_>,
    work: &mut Work,
    meta: &[u8],
    budget: Budget,
    kib: usize,
) {
    let device = || Flash {
        token: None,
        length: word(meta, 8),
        pos: 0,
        bytes: 0,
        calls: 0,
        micros: 0,
    };
    for (i, case) in meta[40..MANIFEST]
        .as_chunks::<CASE_SIZE>()
        .0
        .iter()
        .enumerate()
    {
        let q = Aligned(Vector::read_from_bytes(&case[..256]).unwrap());
        let mut pie = Pie::new(false);
        pie.gather = true;
        let mut times = [0; 4];
        let mut phases = [0; 4];
        let mut latencies = [0; 4];
        let mut observed = [0; 4];
        // Contiguous ABBA control, followed by a drop in each phase and
        // an immediate checked replay on the same workspace after each drop.
        for run in 0..12 {
            pie.phase = Phase::Route;
            pie.times.fill(0);
            if run == 0 || run == 3 {
                let start = now();
                pie.start = start;
                let result = idx
                    .search(&mut [device()], work, &mut pie, &q.0, budget)
                    .await
                    .unwrap();
                times[if run == 0 { 0 } else { 3 }] = now() - start;
                validate(case, &result);
                continue;
            }
            let (owner, ticket) = JOBS.submit().unwrap();
            let active = ticket.start().unwrap();
            let token = active.token();
            let mut io = [Flash {
                token: Some(token),
                ..device()
            }];
            let mut owner = Some(owner);
            let inject = run >= 4 && run % 2 == 0;
            if inject {
                let phase = (run - 4) / 2;
                let delay = phases[phase] * (1 + i as u64 % 8) / 12;
                pie.injection = Some((phase, delay, owner.take().unwrap()));
            }
            let start = now();
            pie.start = start;
            let result = idx
                .search_cancellable(&mut io, work, &mut pie, &q.0, budget, || {
                    token.is_cancelled()
                })
                .await;
            let elapsed = now() - start;
            if inject {
                assert!(matches!(result, Err(Error::Cancelled)));
                drop(active);
                let stopped = now();
                let phase = (run - 4) / 2;
                latencies[phase] = stopped - worker::cancellation_time();
                observed[phase] = pie.phase as usize;
            } else {
                pie.begin(Phase::Route);
                phases = pie.times;
                if run < 3 {
                    times[run] = elapsed;
                }
                let reply = active.finish(result.unwrap()).unwrap();
                let accepted = owner.unwrap().accept(reply).ok().unwrap();
                validate(case, &accepted);
            }
        }
        println!(
            "cancel kib={} query={} time={:?} phases={:?} ack_us={:?}",
            kib, i, times, observed, latencies
        );
    }
    println!("cancel PASS kib={}", kib);
}
