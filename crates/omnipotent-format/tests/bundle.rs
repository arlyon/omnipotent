use omnipotent_format::{
    DocumentId,
    bundle::{Bundle, DIMENSIONS, Directory, Header, SUBVECTORS, inverse_norm, quantize},
    package::PassageRef,
};
use zerocopy::{IntoBytes, little_endian::U32};

#[test]
fn grouped_offsets_are_wide_and_independent_of_decompression() {
    use omnipotent_format::v1::{self, Group, Layout};
    let envelope = v1::Header {
        spans: 3,
        dictionary_bytes: 1024,
        dictionary_sha256: [42; 32],
    };
    let h = Header::new(1, 2, "test", 6, 6);
    let mut prefix = envelope.encode().to_vec();
    let mut original = [0u8; 4096];
    original[..8].copy_from_slice(b"OMNIBIN\x01");
    original[8..12].copy_from_slice(&3u32.to_le_bytes());
    original[12..16].copy_from_slice(&1024u32.to_le_bytes());
    original[16..48].fill(42);
    assert_eq!(prefix, original);
    prefix.extend(h.as_bytes());
    prefix.extend([0, 2, 1].map(U32::new).as_bytes());
    prefix.resize(4096 + h.directory_len(), 0);
    let search = Directory::parse(&prefix[4096..]).unwrap().index_end();
    let arena = 4096 + search + 2 * 12 + 3 * 8;
    let edge = 1u64 << 32;
    let size = arena + edge + 20 + 3 * 12 + 1024;
    let omnipotent_format::Collection::ArticleSearch(d) =
        omnipotent_format::Collection::parse(&prefix, size).unwrap()
    else {
        panic!("expected the original search layout")
    };
    assert_eq!(d.search(), 4096..4096 + search);
    let (_, usage) = Layout::inspect(&prefix, size).unwrap();
    assert_eq!(usage.records, edge + 20);
    assert_eq!(usage.routing, h.directory_len() as u64 + 256);
    assert_eq!(usage.codebooks, 65536);
    assert_eq!((usage.codes, usage.vectors, usage.norms), (64, 512, 8));
    assert_eq!(usage.mappings, (2 + 3) * 12);
    assert_eq!(usage.directory, 4096 + 3 * 8);
    assert_eq!(usage.dictionary, 1024);
    assert_eq!(
        usage.records
            + usage.routing
            + usage.codebooks
            + usage.codes
            + usage.vectors
            + usage.norms
            + usage.mappings
            + usage.directory
            + usage.dictionary,
        size
    );
    assert!(Layout::inspect(&prefix[..4096], size).is_err());
    assert_eq!(d.pair_offset(DocumentId(1)).unwrap(), arena - 16);
    let mut pair = [0u8; 16];
    pair[..8].copy_from_slice(&(edge - 5).to_le_bytes());
    pair[8..].copy_from_slice(&(edge + 20).to_le_bytes());
    assert_eq!(
        d.frame(DocumentId(1), &pair).unwrap(),
        arena + edge - 5..arena + edge + 20
    );
    assert!(d.frame(DocumentId(0), &pair).is_err());
    assert!(d.frame(DocumentId(2), &pair).is_err());
    assert!(
        Layout::parse(&prefix, size + 1)
            .unwrap()
            .frame(DocumentId(1), &pair)
            .is_err()
    );
    assert!(Layout::parse(&prefix, arena).is_err());
    let g = Group {
        document: DocumentId(1),
        first: 1,
        count: 2,
    };
    let (group, range) = d.group(&g.encode()).unwrap();
    assert_eq!(group, g);
    assert_eq!(range, size - 1024 - 24..size - 1024);
    for bad in [
        Group { count: 0, ..g },
        Group { count: 3, ..g },
        Group {
            first: u32::MAX,
            ..g
        },
        Group {
            document: DocumentId(2),
            ..g
        },
    ] {
        assert!(d.group(&bad.encode()).is_err());
    }
    assert!(g.span(&[0; 12]).is_err());
    prefix[64] = 1;
    assert!(Layout::parse(&prefix, size).is_err());
}

#[test]
fn packed_arrays_borrow_unaligned_bytes_and_pq_only_selects_candidates() {
    let mut q = [0i8; DIMENSIONS];
    q[0] = 127;
    let mut negative = q;
    negative[0] = -127;
    let h = Header::new(2, 0, "test", 6, 6);
    let mut bytes = vec![0xff];
    bytes.extend(h.as_bytes());
    bytes.extend([0, 2, 2].map(U32::new).as_bytes());
    bytes.extend([inverse_norm(&q); 2].map(U32::new).as_bytes());
    bytes.resize(1 + h.directory_len(), 0);
    bytes.extend([q, negative].as_bytes());
    let book = bytes.len();
    bytes.resize(book + 65536, 0);
    bytes[book] = 127;
    bytes.extend([[0u8; SUBVECTORS], [1u8; SUBVECTORS]].as_bytes());
    let vector_start = bytes.len();
    bytes.extend([negative, q].as_bytes());
    bytes.extend([inverse_norm(&q); 2].map(U32::new).as_bytes());
    let p = PassageRef::new(DocumentId(0), None, 0, 1).unwrap();
    bytes.extend([p; 2].as_bytes());
    bytes.extend(0u64.to_le_bytes());
    let d = Directory::parse(&bytes[1..]).unwrap();
    assert_eq!(d.vectors_offset(), (vector_start - 1) as u64);
    assert_eq!(d.vectors_offset() % 16, 0);
    let bundle = Bundle::parse(&bytes[1..]).unwrap();
    assert_eq!(
        bundle.vectors().as_bytes().as_ptr(),
        bytes[vector_start..].as_ptr()
    );
    assert_eq!(bundle.search(&q, 1, 1, 1).unwrap()[0].row, 0);
    assert_eq!(bundle.search(&q, 1, 2, 1).unwrap()[0].row, 1);
    assert!(bundle.search(&[0; 256], 1, 2, 1).is_err());
    assert!(bundle.article(DocumentId(0)).is_err());
    for len in [
        0,
        31,
        32,
        h.directory_len() - 1,
        vector_start,
        bytes.len() - 2,
    ] {
        assert!(Bundle::parse(&bytes[1..1 + len]).is_err());
    }
    bytes[1 + 30] = 0; // Earlier prototype with 32-bit article boundaries.
    assert!(Header::parse(&bytes[1..]).is_err());
    bytes[1 + 30] = 8;
    bytes[1 + 28] = 255;
    assert!(Bundle::parse(&bytes[1..]).is_err());
    bytes[1 + 28] = 6;
    bytes[8] = 1;
    assert!(Bundle::parse(&bytes[1..]).is_err());
}

#[test]
fn q14_rounding_error_reaches_the_proven_bound_for_both_tie_signs() {
    use omnipotent_format::bundle::{CODEWORDS, SUB_DIM, dot, prepare_lut};

    let header = Header::new(1, 0, "test", 12, 11);
    let query = [1; DIMENSIONS];
    let mut book = [[0; SUB_DIM]; CODEWORDS];
    book[0][0] = 1;
    book[1][0] = -1;
    book[2][0] = -128; // Force scale 2, so both selected entries are exact half-steps.
    let mut lut = [[0; CODEWORDS]; SUBVECTORS];
    let mut scratch = [[0; CODEWORDS]; SUBVECTORS];
    let raw = prepare_lut(&query, &[book; SUBVECTORS], &mut lut, &mut scratch);
    let step = header.step(raw);
    let bias = header.bias(dot(&query, &[-1; DIMENSIONS]));
    assert_eq!((raw, step, bias), (2, 16, -1024));
    for (column, exact) in [(0, -1024 + 32 * 8), (1, -1024 - 32 * 8)] {
        let sum: i64 = lut.iter().map(|row| i64::from(row[column])).sum();
        assert_eq!(bias + step * sum - exact, 16 * step);
    }
}

#[test]
fn wide_offsets_are_relative_and_strictly_increasing() {
    let h = Header::new(0, 2, "test", 0, 0);
    let mut bytes = h.as_bytes().to_vec();
    bytes.resize(h.directory_len() + 65536, 0);
    let table = bytes.len();
    bytes.extend([0u64, 256, 257].map(u64::to_le_bytes).as_bytes());
    bytes.resize(bytes.len() + 257, 42);
    let b = Bundle::parse(&bytes).unwrap();
    assert_eq!(b.article_bytes(DocumentId(1)).unwrap(), [42]);
    let d = Directory::parse(&bytes).unwrap();
    let offset = d.article_pair_offset(DocumentId(1)).unwrap() as usize;
    assert_eq!(offset, table + 8);
    let pair = bytes[offset..offset + 16].try_into().unwrap();
    assert_eq!(
        d.article_range(DocumentId(1), pair, bytes.len() as u64)
            .unwrap(),
        (bytes.len() as u64 - 1)..bytes.len() as u64
    );
    for invalid in [0u64, 257, u64::MAX] {
        bytes[offset..offset + 8].copy_from_slice(&invalid.to_le_bytes());
        assert!(Bundle::parse(&bytes).is_err());
    }
}

#[test]
fn empty_bundle_requires_both_sentinels_and_exact_eof() {
    let mut bytes = Header::new(0, 0, "empty", 0, 0).as_bytes().to_vec();
    bytes.resize(48 + 65536 + 8, 0);
    let b = Bundle::parse(&bytes).unwrap();
    assert!(b.codes().is_empty());
    assert_eq!(b.article_count(), 0);
    bytes.push(0);
    assert!(Bundle::parse(&bytes).is_err());
    bytes.pop();
    for i in [32, 48 + 65536] {
        bytes[i] = 1;
        assert!(Bundle::parse(&bytes).is_err());
        bytes[i] = 0;
    }
    // A directory prefix says nothing about availability of the offset table.
    bytes[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(Directory::parse(&bytes).is_ok());
    assert!(Bundle::parse(&bytes).is_err());
    bytes[..32].copy_from_slice(Header::new(1, 0, "huge", 0, 0).as_bytes());
    bytes[36..40].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(Directory::parse(&bytes).unwrap().rows, u32::MAX as usize);
    assert!(Bundle::parse(&bytes).is_err());
}

#[test]
fn pq_header_wire_layout_and_precision_limits() {
    let h = Header::new(256, 0x12345678, "test", 14, 0);
    let bytes = h.as_bytes();
    assert_eq!(bytes.len(), 32);
    assert_eq!(&bytes[..8], b"OMNIPQ8\0");
    assert_eq!(&bytes[8..16], &[0, 1, 0, 0, 0x78, 0x56, 0x34, 0x12]);
    assert_eq!(&bytes[24..], b"PQ8I\x0e\x00\x08\x00");
    assert_eq!(Header::parse(bytes).unwrap().clusters(), 256);
    assert!(Header::parse(&bytes[..31]).is_err());
    for (i, value) in [(0, 0), (24, 0), (28, 15), (29, 15), (30, 4), (31, 1)] {
        let mut bad = bytes.to_vec();
        bad[i] = value;
        assert!(Header::parse(&bad).is_err());
    }
    assert!(Header::parse(h.regroup(257, 0, 0, 0).as_bytes()).is_err());
    for count in 0..=256 {
        let header = h.regroup(count, 1, 0, 14);
        let parsed = Header::parse(header.as_bytes()).unwrap();
        assert_eq!(parsed.model_tag(), h.model_tag());
        let raw = 36 + count as usize * 8;
        assert_eq!(parsed.directory_len(), raw.next_multiple_of(16));
        assert_eq!(parsed.padding(), parsed.directory_len() - raw);
    }
}

#[test]
fn streaming_and_borrowed_reads_agree_on_unaligned_pq_bytes() {
    // Two empty clusters followed by one nonempty cluster; build independently
    // of the offset accessors to catch reader/writer layout drift.
    let mut storage = vec![0xff];
    storage.extend(Header::new(3, 3, "test", 14, 14).as_bytes());
    storage.extend([0u32, 0, 0, 1].map(u32::to_le_bytes).as_bytes());
    let table = 64 + 3 * 256 + 65536 + 32 + 256 + 4 + 16;
    storage.resize(1 + table, 0);
    storage.extend([0u64, 1, 4, 6].map(u64::to_le_bytes).as_bytes());
    storage.extend(b"abcdef");
    let bytes = &mut storage[1..];
    // The directory reader can stop at the prefix. The full reader must
    // reject every truncation, including within the final article arena.
    for end in 0..bytes.len() {
        assert_eq!(Directory::parse(&bytes[..end]).is_ok(), end >= 64);
        assert!(
            Bundle::parse(&bytes[..end]).is_err(),
            "accepted {end} bytes"
        );
    }
    let dir = Directory::parse(&bytes[..64]).unwrap();
    let bundle = Bundle::parse(bytes).unwrap();
    for (i, expected) in [b"a".as_slice(), b"bcd", b"ef"].iter().enumerate() {
        let id = DocumentId(i as u32);
        let at = table + 8 * i;
        assert_eq!(dir.article_pair_offset(id).unwrap(), at as u64);
        let pair = bytes[at..at + 16].try_into().unwrap();
        let range = dir.article_range(id, pair, bytes.len() as u64).unwrap();
        let mem = bundle.article_bytes(id).unwrap();
        assert_eq!(mem, *expected);
        assert_eq!(mem, &bytes[range.start as usize..range.end as usize]);
    }
    assert!(bundle.article_bytes(DocumentId(3)).is_err());
    for (i, a, b) in [(0, 1u64, 2u64), (1, 2, 2), (1, 4, 1), (2, 4, 5), (2, 4, 7)] {
        let pair = [a.to_le_bytes(), b.to_le_bytes()];
        let raw = pair.as_bytes().try_into().unwrap();
        assert!(
            dir.article_range(DocumentId(i), raw, bytes.len() as u64)
                .is_err()
        );
    }
    bytes[63] = 1;
    assert!(Directory::parse(bytes).is_err());
    bytes[63] = 0;
    bytes[40] = 2;
    assert!(Directory::parse(bytes).is_err());
}

#[test]
fn quantization_is_symmetric_and_rejects_invalid_input() {
    let mut x = [0.; 256];
    assert!(quantize(&x).is_err());
    x[..4].copy_from_slice(&[-0.25, 0.25, 0.125, -0.125]);
    assert_eq!(&quantize(&x).unwrap()[..4], &[-127, 127, 64, -64]);
    x[42] = f32::NAN;
    assert!(quantize(&x).is_err());
}
