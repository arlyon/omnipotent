// Throwaway comparison build: node studies/build-lab/build.mjs from the repo root.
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
    outDir: join(root, "../../target/build-lab"),
    cssCodeSplit: false,
    rolldownOptions: {
      input: join(import.meta.dirname, "main.mjs"),
      external: (id) => id === "three" || id.startsWith("/js/"),
      output: { entryFileNames: "lab.js", assetFileNames: "[name][extname]" },
    },
  },
});
