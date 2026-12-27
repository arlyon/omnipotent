use omnipotent_index::lexical::{Builder, Document, Error, Query, Segment, hybrid, search};

fn build(docs: &[(&str, &str)]) -> Vec<u8> {
    let mut b = Builder::default();
    for (i, &(title, text)) in docs.iter().enumerate() {
        assert_eq!(b.add(title, [text]).unwrap(), i as u32);
    }
    b.finish().unwrap()
}

fn ids(data: &[u8], query: &str) -> Vec<u32> {
    let hits = search::<100>(
        &[Segment::open(data).unwrap()],
        &Query::parse(query).unwrap(),
    )
    .unwrap();
    let mut result = hits.iter().map(|h| h.document.id).collect::<Vec<_>>();
    result.sort_unstable();
    result
}

#[test]
fn grammar_and_positions() {
    let data = build(&[
        ("Lead Acid", "battery solar"),
        ("Solar", "lithium battery"),
        ("Radio", "battery lead strong acid lead acid"),
        ("Lead", "acid"),
        ("Empty", "to be or not to be be"),
    ]);
    assert_eq!(ids(&data, "lead AND (solar OR radio)"), [0, 2]);
    assert_eq!(ids(&data, "battery NOT lithium"), [0, 2]);
    assert_eq!(ids(&data, "radio OR solar AND lithium"), [1, 2]);
    assert_eq!(ids(&data, "\"lead acid\""), [0, 2]);
    assert_eq!(ids(&data, "\"acid battery\""), [] as [u32; 0]);
    assert_eq!(ids(&data, "\"be be\""), [4]);
    assert_eq!(ids(&data, "\"to be or not to be\""), [4]);
    assert_eq!(ids(&data, "title:=\"  LEAD   acid\""), [0]);
    assert_eq!(ids(&data, "title:=Lead"), [3]);
    assert!(ids(&data, "unknown").is_empty());
}

#[test]
fn technical_terms_are_not_model_subwords() {
    let data = build(&[("ESP32-S31", "C++ C# v1.23."), ("ESP32-S3", "C v1.2 café")]);
    for term in ["esp32-S31", "C++", "C#", "v1.23"] {
        assert_eq!(ids(&data, term), [0]);
    }
    assert_eq!(ids(&data, "CAFÉ"), [1]);
    assert_eq!(ids(&data, "c"), [1]);
}

#[test]
fn splitting_a_collection_preserves_scores_and_rank() {
    let docs = [
        ("A", "solar battery battery"),
        ("B", "solar"),
        ("C", "battery charger"),
        ("D", "solar solar solar"),
        ("E", "other"),
    ];
    let full = build(&docs);
    let one = build(&docs[..2]);
    let two = build(&docs[2..]);
    let q = Query::parse("solar battery").unwrap();
    let a = search::<10>(&[Segment::open(&full).unwrap()], &q).unwrap();
    let b = search::<10>(
        &[Segment::open(&one).unwrap(), Segment::open(&two).unwrap()],
        &q,
    )
    .unwrap();
    assert_eq!(a.len(), 4);
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x.score, y.score);
        assert_eq!(x.document.id, y.document.id + 2 * y.document.slot as u32);
    }
    let idf = (1_f64 + 3.5 / 2.5).ln();
    let expected = idf * 2.2 / (1. + 1.2 * (0.25 + 0.75 * 3. / 3.));
    assert!((a.iter().find(|h| h.document.id == 2).unwrap().score - expected).abs() < 1e-12);
}

#[test]
fn reordered_segments_preserve_scores_even_with_ties_and_empty_segments() {
    let docs = [
        ("A", "water"),
        ("B", "water"),
        ("C", "water water"),
        ("D", "soil"),
    ];
    let full = build(&docs);
    let q = Query::parse("water soil").unwrap();
    let reference = search::<4>(&[Segment::open(&full).unwrap()], &q).unwrap();
    assert_eq!(reference.len(), docs.len());
    for cut in 0..=docs.len() {
        let left = build(&docs[..cut]);
        let right = build(&docs[cut..]);
        let reordered = [
            Segment::open(&right).unwrap(),
            Segment::open(&left).unwrap(),
        ];
        let hits = search::<4>(&reordered, &q).unwrap();
        assert_eq!(hits.len(), docs.len());
        for h in hits {
            let base = if h.document.slot == 0 { cut } else { 0 };
            let id = base + h.document.id as usize;
            let expected = reference
                .iter()
                .find(|item| item.document.id as usize == id)
                .unwrap();
            assert_eq!(h.score.to_bits(), expected.score.to_bits());
        }
    }
}

#[test]
fn overflowing_corpus_length_rejects_the_query_before_emitting_matches() {
    // Each header is individually within its u32 document / u32 length bounds.
    let mut data = build(&[("a", "water")]);
    data[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    data[16..24].copy_from_slice(&(1_u64 << 63).to_le_bytes());
    let segment = Segment::open(&data).unwrap();
    let q = Query::parse("water").unwrap();
    assert_eq!(
        microbm25::ranked::<4>(&[segment, segment], &q, |_| panic!("partial match")),
        Err(Error::Budget)
    );
}

#[test]
fn rrf_preserves_vector_recall_and_hard_constraints() {
    let data = build(&[
        ("A", "battery"),
        ("B", "battery"),
        ("C", "lithium battery"),
        ("D", "cell"),
    ]);
    let segments = [Segment::open(&data).unwrap()];
    let doc = |id| Document { slot: 0, id };
    let vectors = [doc(3), doc(3), doc(2), doc(1)];
    let hits = hybrid::<10>(&segments, &Query::parse("battery").unwrap(), &vectors).unwrap();
    assert_eq!(hits.len(), 4);
    assert_eq!(hits[0].document, doc(1));
    assert_eq!(hits[0].score, 1. / 62. + 1. / 63.);
    let hits = hybrid::<10>(
        &segments,
        &Query::parse("battery NOT lithium").unwrap(),
        &vectors,
    )
    .unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].document, doc(1));
    assert_eq!(hits[1].document, doc(0));
    assert!(
        hybrid::<10>(
            &segments,
            &Query::parse("\"cell battery\"").unwrap(),
            &vectors
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn invalid_input_and_corruption_fail_closed() {
    for input in [
        "",
        "NOT a",
        "a AND",
        "(a",
        "b)",
        "()",
        "a AND OR b",
        "\"",
        "\"\"",
        "title:=",
    ] {
        assert!(Query::parse(input).is_err(), "{input}");
    }
    assert!(matches!(
        Query::parse(&"x".repeat(1025)),
        Err(Error::Budget)
    ));
    let mut data = build(&[("", "test")]);
    for n in 0..data.len() {
        assert!(Segment::open(&data[..n]).is_err());
    }
    let q = Query::parse("test").unwrap();
    let post = u64::from_le_bytes(data[32..40].try_into().unwrap()) as usize;
    data[post] = 127;
    assert_eq!(
        search::<10>(&[Segment::open(&data).unwrap()], &q),
        Err(Error::Invalid)
    );
    assert!(ids(&build(&[]), "test").is_empty());
}

#[test]
fn combining_marks_are_retained_and_parser_limits_do_not_truncate() {
    let bytes = build(&[("", "पानी e\u{301}cole"), ("", "पान ecole")]);
    assert_eq!(ids(&bytes, "पानी"), [0]);
    assert_eq!(ids(&bytes, "E\u{301}COLE"), [0]);
    let terms = (0..33).map(|i| i.to_string()).collect::<Vec<_>>();
    for input in [
        terms.join(" "),
        "a ".repeat(130),
        format!("{}a{}", "(".repeat(65), ")".repeat(65)),
    ] {
        assert!(matches!(Query::parse(&input), Err(Error::Budget)));
    }
    let mut b = Builder::default();
    b.add("x", ["y"]).unwrap();
    assert_eq!(b.write_to(|_| Err(Error::Io)), Err(Error::Io));
}

#[test]
fn phrase_restarts_and_negative_blocks_agree_with_direct_matching() {
    // Cover all strings of length 0..=6 over three terms. Include repeated
    // terms and distractors that can force several forward restarts.
    let mut builder = Builder::default();
    let mut expected = Vec::new();
    for len in 0..=6 {
        for mut code in 0..3usize.pow(len) {
            let words = (0..len)
                .map(|_| {
                    let w = ["a", "b", "c"][code % 3];
                    code /= 3;
                    w
                })
                .collect::<Vec<_>>();
            let id = builder.add("", [words.join(" ").as_str()]).unwrap();
            let phrase = words.windows(3).any(|w| w == ["a", "b", "a"]);
            let excluded = words.windows(2).any(|w| w == ["c", "c"]) && !words.contains(&"b");
            if (phrase || words.windows(2).any(|w| w == ["a", "a"])) && !excluded {
                expected.push(id);
            }
        }
    }
    let data = builder.finish().unwrap();
    let query = Query::parse(r#"("a b a" OR "a a") NOT ("c c" NOT b)"#).unwrap();
    let mut matched = Vec::new();
    microbm25::ranked::<1>(&[Segment::open(&data).unwrap()], &query, |hit| {
        matched.push(hit.id)
    })
    .unwrap();
    assert_eq!(matched, expected);
}

#[test]
fn multi_byte_deltas_and_repeated_positions() {
    let mut builder = Builder::default();
    for _ in 0..300 {
        builder.add("", ["common"]).unwrap();
    }
    builder
        .add(
            "",
            [format!("{}target target", "common ".repeat(400)).as_str()],
        )
        .unwrap();
    let bytes = builder.finish().unwrap();
    assert_eq!(ids(&bytes, "\"target target\""), [300]);
}
