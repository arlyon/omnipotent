use super::*;

/// Semantic candidates are in vector rank order, converted from passage rows
/// to document IDs. Test eligibility against *all* matches, not the lexical top K.
pub fn hybrid<const K: usize>(
    segments: &[Segment<'_>],
    query: &Query,
    semantic: &[Document],
) -> Result<heapless::Vec<Hit, K>> {
    if semantic.len() > crate::MAX_SHORTLIST {
        return Err(Error::Budget);
    }
    let mut eligible = [false; crate::MAX_SHORTLIST];
    let mut order = heapless::Vec::<(Document, usize), { crate::MAX_SHORTLIST }>::new();
    for (i, &doc) in semantic.iter().enumerate() {
        if !segments
            .get(doc.slot)
            .is_some_and(|s| doc.id < s.documents())
        {
            return Err(Error::Invalid);
        }
        if query.constrained() {
            order.push((doc, i)).map_err(|_| Error::Budget)?;
        } else {
            eligible[i] = true;
        }
    }
    order.sort_unstable();
    let mut next = 0;
    let lexical = ranked::<K>(segments, query, |doc| {
        while let Some(&(candidate, i)) = order.get(next) {
            if candidate > doc {
                break;
            }
            eligible[i] = candidate == doc;
            next += 1;
        }
    })?;
    let mut vectors = heapless::Vec::<Document, { crate::MAX_SHORTLIST }>::new();
    for (&doc, keep) in semantic.iter().zip(eligible) {
        if keep && !vectors.contains(&doc) {
            vectors.push(doc).map_err(|_| Error::Budget)?;
        }
    }
    let mut top = heapless::Vec::new();
    let reciprocal = |i: usize| 1. / (61. + i as f64);
    for (i, hit) in lexical.iter().enumerate() {
        let bonus = vectors
            .iter()
            .position(|&d| d == hit.document)
            .map_or(0., reciprocal);
        retain(
            &mut top,
            Hit {
                document: hit.document,
                score: reciprocal(i) + bonus,
            },
        );
    }
    for (i, &document) in vectors.iter().enumerate() {
        if !lexical.iter().any(|h| h.document == document) {
            retain(
                &mut top,
                Hit {
                    document,
                    score: reciprocal(i),
                },
            );
        }
    }
    Ok(top)
}
