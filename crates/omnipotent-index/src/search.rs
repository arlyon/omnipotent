use super::*;
use omnipotent_format::bundle::Code;

fn keep<const N: usize>(heap: &mut BinaryHeap<Rank, Max, N>, limit: usize, item: Rank) {
    if heap.len() < limit {
        heap.push(item).unwrap();
    } else if item < *heap.peek().unwrap() {
        *heap.peek_mut().unwrap() = item;
    }
}

impl Index<'_> {
    /// Sources have stable slot numbers; absent slots are skipped. `scan_bytes`
    /// caps PQ payload, not routing traffic, block rounding or vector reranking.
    pub async fn search(
        &self,
        io: &mut [impl Read + Seek],
        work: &mut Work,
        kernel: &mut impl Kernel,
        q: &Vector,
        budget: Budget,
    ) -> Result<Results, Error> {
        if io.len() != self.slots
            || budget.roots == 0
            || !(1..=MAX_LISTS).contains(&budget.lists)
            || budget.scan_bytes < 32
            || !budget.block_bytes.is_power_of_two()
            || q.iter().all(|&x| x == 0)
        {
            return Err(Error::Invalid);
        }
        let block = u64::from(budget.block_bytes);
        let mut stats = Stats::default();
        let Work {
            books,
            lut,
            scratch,
            page,
            roots,
            leaves,
            spans,
            heap,
        } = work;
        roots.clear();
        leaves.clear();
        spans.clear();
        heap.clear();
        kernel.begin(Phase::Route);
        // Decode and validate each directory once, not once per candidate read.
        let mut views: [Option<Mounted<'_>>; MAX_SOURCES] = core::array::from_fn(|_| None);
        for (slot, view) in views[..self.slots].iter_mut().enumerate() {
            *view = self.mounted(slot)?;
            let Some(m) = view.as_ref() else {
                continue;
            };
            for (id, r) in m.roots.as_chunks::<ROOT>().0.iter().enumerate() {
                let score = i64::from(kernel.dot(q, vector(&r[4..]))) * i64::from(word(r));
                roots
                    .push(Rank {
                        negative: -score,
                        slot: slot as u16,
                        id: id as u32,
                        projection: 0,
                    })
                    .unwrap();
            }
        }
        roots.sort_unstable();
        roots.truncate(budget.roots);
        roots.sort_unstable_by_key(|r| (r.slot, r.id));
        for r in roots.iter() {
            let slot = r.slot as usize;
            let m = views[slot].as_ref().ok_or(Error::Invalid)?;
            let first = r.id as usize * FAN;
            let n = FAN.min(m.dir.header.clusters() - first);
            let at = m.dir.header.directory_len() + first * 256;
            m.fetch(
                &mut io[slot],
                slot,
                at as u64,
                &mut page[..n * 256],
                &mut stats,
                block,
            )
            .await?;
            for j in 0..n {
                let i = first + j;
                if m.dir.clusters[i] == m.dir.clusters[i + 1] {
                    continue;
                }
                let proj = kernel.dot(q, vector(&page[j * 256..]));
                let score = i64::from(proj) * i64::from(m.dir.center_norms[i].get());
                keep(
                    leaves,
                    budget.lists,
                    Rank {
                        negative: -score,
                        slot: r.slot,
                        id: i as u32,
                        projection: proj,
                    },
                );
            }
        }
        // Pop worst first. Budget is consumed in relevance order before sorting
        // the selected ranges into physical read order. Never truncate a row.
        while let Some(r) = leaves.pop() {
            let m = views[r.slot as usize].as_ref().ok_or(Error::Invalid)?;
            let leaf = r.id as usize;
            spans
                .push(Span {
                    slot: r.slot,
                    leaf: leaf as u16,
                    first: m.dir.clusters[leaf].get(),
                    end: m.dir.clusters[leaf + 1].get(),
                    bias: m.dir.header.bias(r.projection),
                })
                .map_err(|_| Error::Budget)?;
        }
        spans.reverse();
        let mut remaining = budget.scan_bytes / 32;
        let mut used = 0;
        for s in spans.iter_mut() {
            if remaining == 0 {
                break;
            }
            let n = remaining.min(u64::from(s.end - s.first));
            remaining -= n;
            s.end = s.first + n as u32;
            used += 1;
        }
        spans.truncate(used);
        spans.sort_unstable_by_key(|s| (s.slot, s.leaf));
        stats.lists = used as u32;
        let mut active = None;
        let mut step = 0;
        for s in spans.iter_mut() {
            let slot = s.slot as usize;
            let m = views[slot].as_ref().ok_or(Error::Invalid)?;
            let d = &m.dir;
            if active != Some(slot) {
                kernel.begin(Phase::Book);
                m.fetch(
                    &mut io[slot],
                    slot,
                    d.books_offset() as u64,
                    books.as_mut_bytes(),
                    &mut stats,
                    block,
                )
                .await?;
                if d.codes_offset() > m.prefix.len() {
                    transpose(books.as_mut_bytes(), false);
                }
                step = d.header.step(kernel.prepare(q, books, lut, scratch));
                stats.books += 1;
                active = Some(slot);
                kernel.begin(Phase::Scan);
            }
            let mut row = s.first;
            while row < s.end {
                let n = (s.end - row).min((PAGE / 32) as u32) as usize * 32;
                m.fetch(
                    &mut io[slot],
                    slot,
                    d.codes_offset() as u64 + u64::from(row) * 32,
                    &mut page[..n],
                    &mut stats,
                    block,
                )
                .await?;
                stats.pq_bytes += n as u64;
                for code in <[Code]>::ref_from_bytes(&page[..n]).map_err(|_| Error::Invalid)? {
                    let mut sum = 0i32;
                    for (tables, indices) in
                        lut.as_chunks::<8>().0.iter().zip(code.as_chunks::<8>().0)
                    {
                        sum += i32::from(tables[0][indices[0] as usize])
                            + i32::from(tables[1][indices[1] as usize])
                            + i32::from(tables[2][indices[2] as usize])
                            + i32::from(tables[3][indices[3] as usize])
                            + i32::from(tables[4][indices[4] as usize])
                            + i32::from(tables[5][indices[5] as usize])
                            + i32::from(tables[6][indices[6] as usize])
                            + i32::from(tables[7][indices[7] as usize]);
                    }
                    keep(
                        heap,
                        TOP,
                        Rank {
                            negative: -(s.bias + step * i64::from(sum)),
                            slot: s.slot,
                            id: row,
                            projection: 0,
                        },
                    );
                    row += 1;
                }
            }
        }
        kernel.begin(Phase::Rerank);
        // Separate passes avoid bouncing between the vector and norm arenas.
        let mut shortlist = core::mem::take(heap).into_vec();
        shortlist.sort_unstable_by_key(|h| (h.slot, h.id));
        for norms in [false, true] {
            for hit in &mut shortlist {
                let slot = hit.slot as usize;
                let m = views[slot].as_ref().ok_or(Error::Invalid)?;
                let row = u64::from(hit.id);
                if norms {
                    m.fetch(
                        &mut io[slot],
                        slot,
                        m.dir.norms_offset() + row * 4,
                        &mut page[..4],
                        &mut stats,
                        block,
                    )
                    .await?;
                    hit.negative *= i64::from(word(page));
                } else {
                    m.fetch(
                        &mut io[slot],
                        slot,
                        m.dir.vectors_offset() + row * 256,
                        &mut page[..256],
                        &mut stats,
                        block,
                    )
                    .await?;
                    hit.negative = -i64::from(kernel.dot(q, vector(page)));
                }
            }
        }
        shortlist.sort_unstable();
        let mut hits = Vec::new();
        for h in shortlist.iter().take(10) {
            hits.push(Hit {
                bundle: h.slot,
                row: h.id,
                score: -h.negative,
            })
            .unwrap();
        }
        Ok(Results { hits, stats })
    }
}
