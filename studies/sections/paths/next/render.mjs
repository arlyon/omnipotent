// Only section-authored drawings and copy go through this boundary.
export function render(node, markup) {
  node.replaceChildren(node.ownerDocument.createRange().createContextualFragment(markup));
}
