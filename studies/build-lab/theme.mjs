// The firmware runs in a same-origin iframe. Copy only the public design
// tokens; the device's own e-paper framebuffer is deliberately not themed.
export function syncTheme(doc) {
  const root = document.documentElement;
  const tokens =
    "shell trim paper ink accent on-shell body display weight tracking leading word-gap scale type-width type-style variation optical features".split(
      " ",
    );
  const style = doc.createElement("link");
  style.rel = "stylesheet";
  style.href = "/studies/build-lab/firmware.css";
  doc.head.append(style);
  function paint() {
    const source = getComputedStyle(root);
    for (const key of tokens)
      doc.documentElement.style.setProperty("--" + key, source.getPropertyValue("--" + key));
  }
  paint();
  const observer = new MutationObserver(paint);
  observer.observe(root, { attributes: true, attributeFilter: ["style", "class"] });
  doc.defaultView.addEventListener("pagehide", () => observer.disconnect(), { once: true });
}
