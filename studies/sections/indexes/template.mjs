// Only the local illustrations and their bundled example data go through this tag.
export function template(parts, ...values) {
  return document.createRange().createContextualFragment(String.raw({ raw: parts }, ...values));
}
