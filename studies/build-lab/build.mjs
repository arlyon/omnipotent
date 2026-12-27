// Static storefront and its comparison studies share one browser bundle.
import { createRequire } from "node:module";
import { join } from "node:path";
const root = join(import.meta.dirname, "../../web/library");
const resolve = createRequire(join(root, "package.json")).resolve;
const { build } = await import(resolve("vite"));
const { svelte } = await import(resolve("@sveltejs/vite-plugin-svelte"));
await build({
  root,
  configFile: false,
  publicDir: false,
  plugins: [svelte()],
  resolve: { dedupe: ["svelte", "vaul-svelte"] },
  build: {
    emptyOutDir: false,
    target: "es2022",
    outDir: join(root, "../../assets/studio"),
    cssCodeSplit: false,
    rolldownOptions: {
      input: join(import.meta.dirname, "main.mjs"),
      external: (id) => id === "three" || id.startsWith("/js/"),
      output: { entryFileNames: "studio.js", assetFileNames: "[name][extname]" },
    },
  },
});
