use super::*;
use omnipotent_format::{
    Node, NodeId, Part, Provenance, ResourceId, ResourceKey, SourceId, Text,
    package::SearchLocation,
};
use std::num::NonZeroU32;

fn article() -> Article {
    Article {
        id: ResourceId {
            source: SourceId::new("fixture").unwrap(),
            key: ResourceKey::new("1").unwrap(),
        },
        title: "Example".into(),
        description: None,
        abstract_text: None,
        provenance: Provenance {
            origin_uri: None,
            language: None,
            revision: None,
            licenses: vec![],
            extra: Default::default(),
        },
        parts: vec![Node {
            id: NodeId(NonZeroU32::MIN),
            content: Part::Paragraph(Text::plain("café 世界 words ".repeat(500))),
        }],
        tables: vec![],
        references: vec![],
        assets: vec![],
        links: vec![],
        extra: Default::default(),
    }
}
#[test]
fn token_budget_never_stalls_or_overfills_a_batch() -> Result<()> {
    for budget in [384, 2048, 4096, 8192, 16384, 32768] {
        assert_eq!(
            batch_len_with_budget([384; 128], 128, budget)?,
            budget / 384
        );
        assert_eq!(batch_len_with_budget([1; 200], 128, budget)?, 128);
        assert_eq!(
            batch_len_with_budget([384; 128], 2, budget)?,
            2.min(budget / 384)
        );
    }
    assert_eq!(batch_len_with_budget([10, 10, 384], 128, 768)?, 2);
    assert!(batch_len_with_budget([384], 128, 383).is_err());
    assert!(batch_len_with_budget([1], 128, 32769).is_err());
    Ok(())
}

#[test]
fn batch_budget_uses_padded_length() {
    assert_eq!(batch_len(std::iter::repeat_n(384, 20), 128).unwrap(), 5);
    assert_eq!(batch_len([10, 10, 384, 384, 384, 384], 128).unwrap(), 5);
    assert_eq!(batch_len([10, 20, 30], 2).unwrap(), 2);
    assert!(batch_len([385], 128).is_err());
    assert!(batch_len([10], 0).is_err());
}
fn test_chunker() -> Chunker {
    let tokenizer = Tokenizer::from_bytes(br#"{"version":"1.0","truncation":null,"padding":null,"added_tokens":[],"normalizer":null,"pre_tokenizer":{"type":"Whitespace"},"post_processor":null,"decoder":null,"model":{"type":"WordLevel","vocab":{"[UNK]":0},"unk_token":"[UNK]"}}"#).unwrap();
    Chunker { tokenizer }
}

#[test]
fn article_chunks_retain_exact_utf8_ranges() {
    let chunker = test_chunker();
    let article = article();
    let prepared = chunker
        .chunk(ResourceKind::Article, &article, DocumentId(7))
        .unwrap();
    assert!(prepared.len() > 1);
    let Part::Paragraph(text) = &article.parts[0].content else {
        panic!()
    };
    let mut end = 0;
    for passage in prepared {
        assert!(passage.tokens.len() <= MAX_INPUT_TOKENS);
        let SearchLocation::Article {
            node,
            start,
            end: next,
        } = passage.entry.location
        else {
            panic!()
        };
        assert_eq!(node, Some(article.parts[0].id));
        assert_eq!(start as usize, end);
        assert_eq!(
            passage.entry.text,
            text.value[start as usize..next as usize]
        );
        end = next as usize;
    }
    assert_eq!(end, text.value.len());
    assert!(
        chunker
            .chunk(ResourceKind::Publication, &article, DocumentId(0))
            .is_err()
    );
}

fn node(id: u32, content: Part) -> Node {
    Node {
        id: NodeId(NonZeroU32::new(id).unwrap()),
        content,
    }
}

fn paragraph(id: u32, text: &str) -> Node {
    node(id, Part::Paragraph(Text::plain(text)))
}

#[test]
fn hybrid_groups_by_parent_and_keeps_duplicate_locations() -> Result<()> {
    let c = test_chunker();
    let mut a = article();
    a.parts.clear();
    assert!(c.hybrid128(&a, DocumentId(0))?.groups.is_empty());
    // The fixture tokenizer uses a single unknown id; distinguish inputs by length.
    a.parts = vec![
        node(
            1,
            Part::Section {
                heading: None,
                children: vec![
                    paragraph(2, "one"),
                    paragraph(3, "two words"),
                    paragraph(4, "one"),
                    paragraph(5, "three whole words"),
                ],
            },
        ),
        node(
            6,
            Part::Section {
                heading: None,
                children: vec![paragraph(7, "one two three four")],
            },
        ),
    ];
    let output = c.hybrid128(&a, DocumentId(7))?;
    assert_eq!(
        output
            .groups
            .iter()
            .map(|g| g.spans.clone())
            .collect::<Vec<_>>(),
        [0..3, 3..4, 4..5]
    );
    assert_eq!(
        output.groups[0].tokens,
        c.tokens("title: Example | text: one\ntwo words")?
    );
    assert_eq!(
        output
            .spans
            .iter()
            .map(|s| s.node().unwrap().0.get())
            .collect::<Vec<_>>(),
        [2, 4, 3, 5, 7]
    );
    let bytes = omnipotent_format::record::encode(&a)?;
    let record = omnipotent_format::Record::parse(&bytes)?;
    for span in output.spans {
        assert_eq!(span.resource(), DocumentId(7));
        assert!(
            !record
                .excerpt(span.node(), span.start(), span.end())?
                .is_empty()
        );
    }
    Ok(())
}

#[test]
fn hybrid_trims_only_the_model_context_on_unicode_boundaries() -> Result<()> {
    let c = test_chunker();
    let mut a = article();
    a.title = "世界 🦀 ".repeat(500);
    let text = "Résumé 東京 🦀";
    a.parts = vec![node(
        1,
        Part::Section {
            heading: Some(Text::plain("長い café ".repeat(500))),
            children: vec![paragraph(2, text)],
        },
    )];
    let output = c.hybrid128(&a, DocumentId(1))?;
    assert_eq!(output.groups.len(), 1);
    assert!(output.groups[0].tokens.len() <= MAX_INPUT_TOKENS);
    assert_eq!(output.spans.len(), 1);
    let s = output.spans[0];
    assert_eq!((s.start(), s.end()), (0, text.len() as u32));
    assert_eq!(s.node().unwrap().0.get(), 2);
    assert!(c.chunk(ResourceKind::Article, &a, DocumentId(1)).is_err());
    Ok(())
}
