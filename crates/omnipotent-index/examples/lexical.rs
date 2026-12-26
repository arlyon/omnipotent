//! CPU baseline, not SD latency. With no arguments use a deterministic synthetic
//! workload. Pass a grouped article bundle to exercise the bounded block builder.
use microbm25::Error;
use omnipotent_decoder::Decoder;
use omnipotent_format::{DocumentId, Record};
use omnipotent_index::lexical::{Builder, Query, Segment, search};
use std::{hint::black_box, time::Instant};

fn synthetic() -> Result<Vec<Vec<u8>>, Error> {
    let mut builder = Builder::default();
    for i in 0..100_000 {
        let mut body = String::from("field guide to electrical engineering for the home");
        if i % 10 == 0 {
            body.push_str(" solar");
        }
        if i % 7 == 0 {
            body.push_str(" battery");
        }
        if i % 1000 == 0 {
            body.push_str(" ESP32-S31");
        }
        builder.add(&format!("Manual {i}"), [body.as_str()])?;
    }
    Ok(vec![builder.finish()?])
}

fn corpus(path: &std::ffi::OsStr) -> Result<Vec<Vec<u8>>, Error> {
    let mut file = std::fs::File::open(path).map_err(|_| Error::Io)?;
    let size = file.metadata().map_err(|_| Error::Io)?.len();
    let mut read = |at, dst: &mut [u8]| {
        use std::io::{Read, Seek, SeekFrom};
        file.seek(SeekFrom::Start(at))
            .and_then(|_| file.read_exact(dst))
            .map_err(|_| omnipotent_decoder::Error::Io)
    };
    let mut arena = vec![0; 36 << 20];
    let mut decoder = Decoder::open(&mut arena, size, &mut read).map_err(|_| Error::Invalid)?;
    let mut samples = Vec::new();
    let records = (0..decoder.articles()).map(|id| {
        let bytes = decoder
            .article(DocumentId(id), &mut read)
            .map_err(|_| Error::Invalid)?;
        if id % 100 == 0 {
            let title = Record::parse(bytes)
                .map_err(|_| Error::Invalid)?
                .title()
                .map_err(|_| Error::Invalid)?;
            if !title.contains('"') && !title.trim().is_empty() {
                samples.push((id, title.to_owned()));
            }
        }
        Ok(bytes.to_vec())
    });
    // Retain the emitted segments for the CPU benchmark only. A packer can
    // instead use write_to with a buffered sink and drop each completed block.
    let mut blocks = Vec::new();
    let mut bases = Vec::new();
    Builder::blocks(records, 512, 250_000, |base, block| {
        bases.push(base);
        blocks.push(block.finish()?);
        Ok(())
    })?;
    let segments = mount(&blocks)?;
    let mut found = 0;
    for (id, title) in &samples {
        let q = Query::parse(&format!("title:=\"{title}\""))?;
        found += usize::from(
            search::<10>(&segments, &q)?
                .iter()
                .any(|h| bases[h.document.slot] + h.document.id == *id),
        );
    }
    println!("known title hits@10: {found}/{}", samples.len());
    Ok(blocks)
}
fn mount(blocks: &[Vec<u8>]) -> Result<Vec<Segment<'_>>, Error> {
    blocks.iter().map(|b| Segment::open(b)).collect()
}
fn main() -> Result<(), Error> {
    let input = std::env::args_os().nth(1);
    let blocks = match &input {
        Some(path) => corpus(path)?,
        None => synthetic()?,
    };
    let segments = mount(&blocks)?;
    println!(
        "{} documents, {} segments, {} bytes",
        segments.iter().map(Segment::documents).sum::<u32>(),
        segments.len(),
        blocks.iter().map(Vec::len).sum::<usize>()
    );
    let queries: &[&str] = if input.is_some() {
        &[
            "history",
            "water",
            "history AND water",
            "history OR water",
            "\"united states\"",
        ]
    } else {
        &[
            "title:=\"Manual 16\"",
            "ESP32-S31",
            "solar",
            "solar AND battery",
            "solar OR battery",
            "\"solar battery\"",
            "home",
        ]
    };
    for text in queries {
        let query = Query::parse(text)?;
        let mut times = Vec::new();
        for _ in 0..51 {
            let start = Instant::now();
            black_box(search::<100>(black_box(&segments), black_box(&query))?);
            times.push(start.elapsed());
        }
        times.sort_unstable();
        println!("{text}: p50 {:?}, p95 {:?}", times[25], times[48]);
    }
    Ok(())
}
