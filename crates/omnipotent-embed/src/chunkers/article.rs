use crate::{Chunker, MAX_INPUT_TOKENS, PreparedPassage};
use anyhow::{Context, Result, ensure};
use omnipotent_format::{
    Article, DocumentId, Node, NodeId, Part,
    package::{SearchEntry, SearchLocation},
};

pub fn chunk(
    chunker: &Chunker,
    article: &Article,
    document: DocumentId,
) -> Result<Vec<PreparedPassage>> {
    let mut prepared = Vec::new();
    prepare(chunker, article, document, false, |_, passage| {
        prepared.push(passage)
    })?;
    Ok(prepared)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Peer {
    Solo,
    List(NodeId),
    Field(NodeId),
    Prose(NodeId),
}

type Block<'a> = (Option<NodeId>, String, &'a str, Peer);

pub(super) fn prepare(
    chunker: &Chunker,
    article: &Article,
    document: DocumentId,
    hybrid: bool,
    mut emit: impl FnMut(Peer, PreparedPassage),
) -> Result<()> {
    let mut blocks = Vec::new();
    if let Some(text) = &article.abstract_text {
        blocks.push((None, String::new(), text.value.as_str(), Peer::Solo));
    }
    walk(&article.parts, "", None, Peer::Solo, &mut blocks);
    for (node, heading, text, mut peer) in blocks {
        let context = if heading.is_empty() {
            String::new()
        } else {
            format!("{heading}\n\n")
        };
        let mut prefix = format!("title: {} | text: {context}", article.title);
        // Preserve the complete source metadata. Only the model prompt is shortened.
        if hybrid
            && prefix.len() > MAX_INPUT_TOKENS / 2
            && chunker.tokens(&prefix)?.len() > MAX_INPUT_TOKENS - 32
        {
            peer = Peer::Solo;
            prefix = bounded_prefix(chunker, &article.title, &heading)?;
        }
        let mut start = 0;
        while start < text.len() {
            if text[start..].trim().is_empty() {
                break;
            }
            let input = format!("{prefix}{}", &text[start..]);
            let encoding = chunker
                .tokenizer
                .encode(input, true)
                .map_err(|e| anyhow::anyhow!("tokenizing: {e}"))?;
            let mut end = text.len();
            if encoding.len() > MAX_INPUT_TOKENS {
                let offset = encoding.get_offsets()[MAX_INPUT_TOKENS - 2].1;
                let available = offset.saturating_sub(prefix.len());
                ensure!(
                    available > 0,
                    "article title/heading leaves no room for passage text"
                );
                end = start + text[start..].floor_char_boundary(available.min(text.len() - start));
                if let Some((offset, _)) = text[start..end]
                    .char_indices()
                    .rev()
                    .find(|(offset, ch)| *offset > (end - start) / 2 && ch.is_whitespace())
                {
                    end = start + offset;
                }
            }
            let tokens = loop {
                ensure!(
                    end > start,
                    "cannot fit article passage within {MAX_INPUT_TOKENS} tokens"
                );
                let tokens = if end == text.len() && encoding.len() <= MAX_INPUT_TOKENS {
                    encoding.get_ids().to_vec()
                } else {
                    chunker.tokens(&format!("{prefix}{}", &text[start..end]))?
                };
                if tokens.len() <= MAX_INPUT_TOKENS {
                    break tokens;
                }
                end = text[..end]
                    .char_indices()
                    .next_back()
                    .context("empty passage")?
                    .0;
            };
            emit(
                peer,
                PreparedPassage {
                    entry: SearchEntry {
                        resource: document,
                        location: SearchLocation::Article {
                            node,
                            start: start.try_into()?,
                            end: end.try_into()?,
                        },
                        heading: heading.clone(),
                        text: text[start..end].into(),
                    },
                    tokens,
                },
            );
            start = end;
        }
    }
    Ok(())
}

fn bounded_prefix(chunker: &Chunker, title: &str, heading: &str) -> Result<String> {
    let mut title = title;
    let mut heading = heading;
    loop {
        let prefix = format!("title: {title} | text: {heading}\n\n");
        if chunker.tokens(&prefix)?.len() <= MAX_INPUT_TOKENS - 32 {
            return Ok(prefix);
        }
        ensure!(
            !heading.is_empty() || !title.is_empty(),
            "document template exceeds context budget"
        );
        if heading.len() > title.len() {
            // Keep the most specific end of the section path.
            heading = &heading[heading.ceil_char_boundary(heading.len().div_ceil(2))..];
        } else {
            title = &title[..title.floor_char_boundary(title.len() / 2)];
        }
    }
}

fn walk<'a>(
    nodes: &'a [Node],
    heading: &str,
    parent: Option<NodeId>,
    peer: Peer,
    blocks: &mut Vec<Block<'a>>,
) {
    let join = |name: &str| {
        if heading.is_empty() {
            name.to_owned()
        } else if name.is_empty() {
            heading.to_owned()
        } else {
            format!("{heading} > {name}")
        }
    };
    for node in nodes {
        match &node.content {
            Part::Section {
                heading: name,
                children,
            }
            | Part::Infobox {
                heading: name,
                children,
            } => walk(
                children,
                &join(name.as_ref().map(|t| t.value.as_str()).unwrap_or("")),
                Some(node.id),
                if matches!(node.content, Part::Section { .. }) {
                    Peer::Prose(node.id)
                } else {
                    Peer::Solo
                },
                blocks,
            ),
            Part::Field { label, children } => walk(
                children,
                &join(&label.value),
                Some(node.id),
                parent.map_or(Peer::Solo, Peer::Field),
                blocks,
            ),
            Part::Paragraph(text) => {
                blocks.push((Some(node.id), heading.into(), &text.value, peer))
            }
            Part::List { items, .. } => {
                for item in items {
                    walk(
                        &item.children,
                        &join(item.label.as_ref().map(|t| t.value.as_str()).unwrap_or("")),
                        Some(node.id),
                        Peer::List(node.id),
                        blocks,
                    );
                }
            }
            // Tables/media remain in the article; their text has no paragraph byte locator.
            _ => {}
        }
    }
}
