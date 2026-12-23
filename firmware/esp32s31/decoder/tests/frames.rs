use omnipotent_decoder::{Decoder, Error};
use omnipotent_format::{
    Article, DocumentId, Provenance, ResourceId, ResourceKey, SourceId, Text, bundle, record, v3,
};
use sha2::{Digest, Sha256};
use zstd::bulk::Compressor;

struct Fixture {
    file: Vec<u8>,
    records: Vec<Vec<u8>>,
    first: usize,
    second: usize,
}

fn fixture() -> Fixture {
    let samples: Vec<_> = (0..256)
        .map(|i| format!("Long article number {i} and its related subject {}", i * 17))
        .collect();
    let dictionary = zstd::dict::from_samples(&samples, 1024).unwrap();
    let mut enc = Compressor::with_dictionary(15, &dictionary).unwrap();
    enc.include_checksum(true).unwrap();
    let header = v3::Header {
        spans: 0,
        dictionary_bytes: dictionary.len() as u32,
        dictionary_sha256: Sha256::digest(&dictionary).into(),
    };
    let mut file = header.encode().to_vec();
    let h = bundle::Header::new(0, 2, "test", 7, 8);
    // Empty search prefix, populated article directory.
    let mut head = [0; 32];
    head[..8].copy_from_slice(b"OMNIBIN\x02");
    head[12..16].copy_from_slice(&2u32.to_le_bytes());
    head[24..28].copy_from_slice(b"PQ8I");
    head[28..31].copy_from_slice(&[7, 8, 8]);
    file.extend(head);
    file.resize(v3::HEADER_BYTES + h.directory_len() + 65536, 0);
    let mut records = Vec::new();
    let mut frames = Vec::new();
    for i in 0..2 {
        let article = Article {
            id: ResourceId {
                source: SourceId::new("wiki").unwrap(),
                key: ResourceKey::new(i.to_string()).unwrap(),
            },
            title: format!("Title {i}"),
            description: None,
            abstract_text: Some(Text::plain("café 東京 ".repeat(if i == 0 {
                20000
            } else {
                3
            }))),
            provenance: Provenance {
                origin_uri: None,
                language: None,
                revision: None,
                licenses: vec![],
                extra: Default::default(),
            },
            parts: vec![],
            tables: vec![],
            references: vec![],
            assets: vec![],
            links: vec![],
            extra: Default::default(),
        };
        let bytes = record::encode(&article).unwrap();
        frames.push(enc.compress(&bytes).unwrap());
        records.push(bytes);
    }
    let first = file.len() + 24;
    let second = first + frames[0].len();
    for x in [0, frames[0].len(), frames[0].len() + frames[1].len()] {
        file.extend((x as u64).to_le_bytes());
    }
    file.extend(frames.concat());
    file.extend(dictionary);
    Fixture {
        file,
        records,
        first,
        second,
    }
}
fn read(file: &[u8]) -> impl Fn(u64, &mut [u8]) -> Result<(), Error> + '_ {
    |pos, dst| {
        let i = pos as usize;
        dst.copy_from_slice(file.get(i..i + dst.len()).ok_or(Error::Io)?);
        Ok(())
    }
}

#[test]
fn independent_random_reads_and_recovery() {
    let mut f = fixture();
    let mut arena = vec![0u8; 512 * 1024];
    let mut reader = Decoder::open(&mut arena[1..], f.file.len() as u64, read(&f.file)).unwrap();
    assert_eq!(reader.articles(), 2);
    let mut calls = Vec::new();
    let result = reader
        .article(DocumentId(1), |pos, dst| {
            calls.push((pos as usize, dst.len()));
            read(&f.file)(pos, dst)
        })
        .unwrap();
    assert_eq!(result, f.records[1]);
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0], (f.first - 16, 16));
    assert_eq!(calls[1].0, f.second);
    assert!(matches!(
        reader.article(DocumentId(2), |_, _| panic!()),
        Err(Error::Format(_))
    ));
    assert_eq!(
        reader.article(DocumentId(0), |_, _| Err(Error::Io)),
        Err(Error::Io)
    );
    f.file[f.second - 1] ^= 1;
    assert_eq!(
        reader.article(DocumentId(0), read(&f.file)),
        Err(Error::Decode)
    );
    f.file[f.second - 1] ^= 1;
    assert_eq!(
        reader.article(DocumentId(0), read(&f.file)).unwrap(),
        f.records[0]
    );
    f.file[f.first + 4] &= !4;
    assert_eq!(
        reader.article(DocumentId(0), read(&f.file)),
        Err(Error::Frame)
    );
    f.file[f.first - 16..f.first - 8].fill(255);
    assert!(matches!(
        reader.article(DocumentId(0), read(&f.file)),
        Err(Error::Format(_))
    ));
}

#[test]
fn rejects_bad_dictionary_and_oversize_without_poisoning_decoder() {
    let mut f = fixture();
    let mut arena = vec![0; 160 * 1024];
    let len = f.file.len() as u64;
    assert!(matches!(
        Decoder::open(&mut arena[..1024], len, read(&f.file)),
        Err(Error::Workspace)
    ));
    assert!(matches!(
        Decoder::open(&mut arena, len, |_, _| Err(Error::Io)),
        Err(Error::Io)
    ));
    let mut reader = Decoder::open(&mut arena, len, read(&f.file)).unwrap();
    assert_eq!(
        reader.article(DocumentId(0), read(&f.file)),
        Err(Error::TooLarge)
    );
    assert_eq!(
        reader.article(DocumentId(1), read(&f.file)).unwrap(),
        f.records[1]
    );
    *f.file.last_mut().unwrap() ^= 1;
    assert!(matches!(
        Decoder::open(&mut arena, len, read(&f.file)),
        Err(Error::Dictionary)
    ));
}
