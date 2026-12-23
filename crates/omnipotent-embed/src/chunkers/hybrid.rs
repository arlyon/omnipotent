//! In-memory Hybrid 128 preparation. These groups are not v2 passage rows.
use super::{
    article::{self, Peer},
    packing,
};
use crate::{Chunker, MAX_INPUT_TOKENS};
use anyhow::{Result, ensure};
use omnipotent_format::{
    Article, DocumentId,
    package::{PassageRef, SearchLocation},
};
use std::{collections::HashMap, ops::Range};

/// One embedding input. The range indexes `GroupedArticle::spans`, including
/// duplicate occurrences, so it can be longer than eight representatives.
pub struct PassageGroup {
    pub spans: Range<usize>,
    pub tokens: Vec<u32>,
}

#[derive(Default)]
pub struct GroupedArticle {
    pub spans: Vec<PassageRef>,
    pub groups: Vec<PassageGroup>,
}

struct Fragment {
    peer: Peer,
    heading: String,
    text: String,
    tokens: Vec<u32>,
    occurrences: Vec<PassageRef>,
    position: usize,
}

struct Builder<'a> {
    chunker: &'a Chunker,
    title: &'a str,
    fragments: Vec<Fragment>,
    // The last proposal can be rejected. Keep the preceding accepted tokens.
    proposals: Vec<Vec<u32>>,
    result: GroupedArticle,
}

impl packing::Groups<anyhow::Error> for Builder<'_> {
    fn measure(&mut self, start: usize, end: usize) -> Result<usize> {
        let group = &self.fragments[start..end];
        if group.len() == 1 {
            return Ok(group[0].tokens.len());
        }
        let prev = &group[group.len() - 2];
        let next = &group[group.len() - 1];
        if next.position != prev.position + 1
            || next.peer == Peer::Solo
            || next.peer != prev.peer
            || (matches!(next.peer, Peer::Prose(_)) && next.heading != prev.heading)
        {
            return Ok(0);
        }
        let mut prompt = format!("title: {} | text: ", self.title);
        let mut previous = None;
        for part in group {
            if previous.is_some() {
                prompt.push('\n');
            }
            if !part.heading.is_empty() && previous != Some(&part.heading) {
                prompt.push_str(&part.heading);
                prompt.push_str("\n\n");
            }
            prompt.push_str(&part.text);
            previous = Some(&part.heading);
        }
        let tokens = self.chunker.tokens(&prompt)?;
        let length = tokens.len();
        self.proposals.push(tokens);
        Ok(length)
    }

    fn emit(&mut self, start: usize, end: usize) {
        let tokens = if end == start + 1 {
            std::mem::take(&mut self.fragments[start].tokens)
        } else {
            // Proposals are measured for consecutive widths beginning at two.
            self.proposals.swap_remove(end - start - 2)
        };
        self.proposals.clear();
        let first = self.result.spans.len();
        for part in &mut self.fragments[start..end] {
            self.result.spans.append(&mut part.occurrences);
        }
        self.result.groups.push(PassageGroup {
            spans: first..self.result.spans.len(),
            tokens,
        });
    }
}

impl Chunker {
    /// Prepare a single article, retaining every original locator. Identical
    /// model inputs are shared only within this call, never across articles.
    pub fn hybrid128(&self, article: &Article, document: DocumentId) -> Result<GroupedArticle> {
        let mut parts = Vec::new();
        article::prepare(self, article, document, true, |peer, p| {
            parts.push((peer, p))
        })?;
        let mut fragments: Vec<Fragment> = Vec::new();
        let mut seen = HashMap::new();
        for (position, (peer, p)) in parts.into_iter().enumerate() {
            let SearchLocation::Article { node, start, end } = p.entry.location else {
                anyhow::bail!("expected article span")
            };
            let span = PassageRef::new(document, node, start, end)?;
            ensure!(
                (1..=MAX_INPUT_TOKENS).contains(&p.tokens.len()),
                "invalid singleton token count"
            );
            if let Some(&index) = seen.get(&p.tokens) {
                let prior: &mut Fragment = &mut fragments[index];
                prior.occurrences.push(span);
            } else {
                seen.insert(p.tokens.clone(), fragments.len());
                fragments.push(Fragment {
                    peer,
                    heading: p.entry.heading,
                    text: p.entry.text,
                    tokens: p.tokens,
                    occurrences: vec![span],
                    position,
                });
            }
        }
        drop(seen);
        let mut builder = Builder {
            chunker: self,
            title: &article.title,
            fragments,
            proposals: Vec::new(),
            result: GroupedArticle::default(),
        };
        packing::pack(builder.fragments.len(), &mut builder)?;
        Ok(builder.result)
    }
}
