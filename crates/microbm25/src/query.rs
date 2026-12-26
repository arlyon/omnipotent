use super::*;
use crate::segment::{Posting, Stream};

#[derive(Clone, Copy)]
enum Op {
    Term(u8),
    Phrase(u8, u8),
    And,
    Or,
    Except,
    Open,
}

impl Op {
    fn priority(self) -> u8 {
        match self {
            Self::And | Self::Except => 2,
            Self::Or => 1,
            _ => 0,
        }
    }
}

/// Uppercase operators, implicit OR, and anchored subtraction (`a NOT b`).
/// The compiled query is fixed size. Capacity errors never truncate expressions.
#[derive(Default)]
pub struct Query {
    text: heapless::String<3072>,
    terms: heapless::Vec<(u16, u16), MAX_TERMS>,
    phrase_terms: heapless::Vec<u8, MAX_TERMS>,
    program: heapless::Vec<Op, 256>,
    constrained: bool,
}

impl Query {
    /// Caller-owned refill storage for paged reads. A mapped query requires
    /// no refill bytes. `block_bytes` is the desired window per distinct term.
    pub fn buffer_bytes(&self, block_bytes: usize) -> Result<usize> {
        self.terms
            .len()
            .checked_mul(block_bytes)
            .ok_or(Error::Budget)
    }

    pub fn terms(&self) -> impl ExactSizeIterator<Item = &str> {
        self.terms
            .iter()
            .map(|&(a, b)| &self.text[a as usize..b as usize])
    }

    fn term(&mut self, word: impl Iterator<Item = char>) -> Result<u8> {
        let start = self.text.len();
        for c in word {
            self.text.push(c).map_err(|_| Error::Budget)?;
        }
        let found = self.terms().position(|s| s == &self.text[start..]);
        if let Some(i) = found {
            self.text.truncate(start);
            return Ok(i as u8);
        }
        let index = self.terms.len();
        self.terms
            .push((start as u16, self.text.len() as u16))
            .map_err(|_| Error::Budget)?;
        Ok(index as u8)
    }
    fn emit(&mut self, op: Op) -> Result<()> {
        self.program.push(op).map_err(|_| Error::Budget)
    }

    /// A constrained query must also filter semantic candidates before fusion.
    pub fn constrained(&self) -> bool {
        self.constrained
    }

    pub fn parse(mut input: &str) -> Result<Self> {
        if input.len() > 1024 {
            return Err(Error::Budget);
        }
        let mut q = Self::default();
        let mut ops = heapless::Vec::<Op, 64>::new();
        let mut operand = true;
        while !input.trim_start().is_empty() {
            input = input.trim_start();
            if let Some(rest) = input.strip_prefix(')') {
                if operand {
                    return Err(Error::Invalid);
                }
                loop {
                    let op = ops.pop().ok_or(Error::Invalid)?;
                    if matches!(op, Op::Open) {
                        break;
                    }
                    q.emit(op)?;
                }
                input = rest;
                continue;
            }
            let end = input
                .find(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '"'))
                .unwrap_or(input.len());
            let word = &input[..end];
            let operator = match word {
                "AND" => Some(Op::And),
                "OR" => Some(Op::Or),
                "NOT" => Some(Op::Except),
                _ => None,
            };
            if !operand {
                let op = operator.unwrap_or(Op::Or);
                while ops
                    .last()
                    .is_some_and(|top| top.priority() >= op.priority())
                {
                    q.emit(ops.pop().ok_or(Error::Invalid)?)?;
                }
                ops.push(op).map_err(|_| Error::Budget)?;
                operand = true;
                if operator.is_some() {
                    q.constrained = true;
                    input = &input[end..];
                    continue;
                }
            } else if operator.is_some() {
                return Err(Error::Invalid);
            }
            if let Some(rest) = input.strip_prefix('(') {
                ops.push(Op::Open).map_err(|_| Error::Budget)?;
                input = rest;
                continue;
            }
            if let Some(rest) = input.strip_prefix("title:=") {
                let (title, tail) = if let Some(rest) = rest.strip_prefix('"') {
                    rest.split_once('"').ok_or(Error::Invalid)?
                } else {
                    rest.split_at(end - 7)
                };
                if title.trim().is_empty() {
                    return Err(Error::Invalid);
                }
                let id = q.term(title_key(title))?;
                q.emit(Op::Term(id))?;
                q.constrained = true;
                input = tail;
            } else if let Some(rest) = input.strip_prefix('"') {
                let (phrase, tail) = rest.split_once('"').ok_or(Error::Invalid)?;
                let start = q.phrase_terms.len();
                for token in tokens(phrase) {
                    let i = q.term(normalize(token))?;
                    q.phrase_terms.push(i).map_err(|_| Error::Budget)?;
                }
                if start == q.phrase_terms.len() {
                    return Err(Error::Invalid);
                }
                q.emit(Op::Phrase(start as u8, q.phrase_terms.len() as u8))?;
                q.constrained = true;
                input = tail;
            } else {
                let mut words = tokens(word);
                let id = q.term(normalize(words.next().ok_or(Error::Invalid)?))?;
                q.emit(Op::Term(id))?;
                for token in words {
                    let i = q.term(normalize(token))?;
                    q.emit(Op::Term(i))?;
                    q.emit(Op::Or)?;
                }
                input = &input[end..];
            }
            operand = false;
        }
        if operand || ops.iter().any(|op| matches!(op, Op::Open)) {
            return Err(Error::Invalid);
        }
        while let Some(op) = ops.pop() {
            q.emit(op)?;
        }
        Ok(q)
    }

    /// Per-block upper bound: a missing required term rules out the block.
    /// Never subtract an exclusion merely because *some* document contains it.
    pub(super) fn possible(&self, present: u32) -> Result<bool> {
        self.reduce(
            true,
            |id| present & (1 << id),
            |ids| Ok(u32::from(ids.iter().all(|&id| present & (1 << id) != 0))),
        )
        .map(|mask| mask != 0)
    }

    pub(super) fn evaluate(
        &self,
        segment: &Segment<'_>,
        cursors: &[Posting<'_>],
        doc: u32,
    ) -> Result<u32> {
        self.reduce(
            false,
            |i| u32::from(cursors[i as usize].doc == Some(doc)) << i,
            |ids| phrase(segment, ids, cursors, doc),
        )
    }

    fn reduce(
        &self,
        upper: bool,
        term: impl Fn(u8) -> u32,
        phrase: impl Fn(&[u8]) -> Result<u32>,
    ) -> Result<u32> {
        let mut stack = heapless::Vec::<u32, MAX_TERMS>::new();
        for &op in &self.program {
            let mask = match op {
                Op::Term(i) => term(i),
                Op::Phrase(start, end) => phrase(&self.phrase_terms[start as usize..end as usize])?,
                Op::Open => return Err(Error::Invalid),
                _ => {
                    let right = stack.pop().ok_or(Error::Invalid)?;
                    let left = stack.pop().ok_or(Error::Invalid)?;
                    match op {
                        Op::Except => {
                            if upper || right == 0 {
                                left
                            } else {
                                0
                            }
                        }
                        Op::And if left == 0 || right == 0 => 0,
                        _ => left | right,
                    }
                }
            };
            stack.push(mask).map_err(|_| Error::Budget)?;
        }
        stack.pop().ok_or(Error::Invalid)
    }
}

// Independent forward cursors also handle repeated terms ("to be or not to be").
fn phrase(segment: &Segment<'_>, ids: &[u8], cursors: &[Posting<'_>], doc: u32) -> Result<u32> {
    let mut streams = heapless::Vec::<_, MAX_TERMS>::new();
    let mut mask = 0;
    for &id in ids {
        let id = id as usize;
        if cursors[id].doc != Some(doc) {
            return Ok(0);
        }
        streams
            .push((Stream::new(cursors[id].positions.clone()), 0u32, [0; 32]))
            .map_err(|_| Error::Budget)?;
        mask |= 1 << id;
    }
    let mut start = 1u32;
    'candidate: loop {
        for (i, (input, pos, buf)) in streams.iter_mut().enumerate() {
            let target = start.checked_add(i as u32).ok_or(Error::Invalid)?;
            while *pos < target {
                if input.empty() {
                    return Ok(0);
                }
                let delta = input.varint(segment, buf)?;
                if delta == 0 {
                    return Err(Error::Invalid);
                }
                *pos = pos.checked_add(delta).ok_or(Error::Invalid)?;
            }
            if *pos > target {
                start = *pos - i as u32;
                continue 'candidate;
            }
        }
        return Ok(mask);
    }
}
