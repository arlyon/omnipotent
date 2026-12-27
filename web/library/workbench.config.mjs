import { join } from 'node:path';
import library from './vite.config.mjs';

// Keep the firmware build independent. The site already serves the renderer,
// Three.js import map and shared display modules at their original URLs.
export default {
  ...library,
  base:'./',
  plugins:[...library.plugins,{
    name:'workbench-static-assets',
    async buildStart() {
      const {readFile}=await import('node:fs/promises');
      for(const [fileName,path] of Object.entries({
        'fonts/Allo-Regular.woff2':'public/fonts/Allo-Regular.woff2',
        'fonts/Allo-SemiBold.woff2':'public/fonts/Allo-SemiBold.woff2',
        'fonts/OFL.txt':'public/fonts/OFL.txt',
        'device.worker.mjs':'../workbench/device.worker.mjs',
        'registry.mjs':'../workbench/registry.mjs',
        'shadcn-svelte-LICENSE.txt':'public/shadcn-svelte-LICENSE.txt',
        'maplibre-LICENSE.txt':'node_modules/maplibre-gl/LICENSE.txt',
        'tokenizers-LICENSE.txt':'node_modules/@huggingface/tokenizers/LICENSE',
        'wllama-LICENSE.txt':'node_modules/@wllama/wllama/LICENCE',
      })) this.emitFile({type:'asset',fileName,source:await readFile(path)});
    },
  }],
  resolve:{...library.resolve,dedupe:['svelte']},
  build:{
    target:'es2022',modulePreload:false,emptyOutDir:true,copyPublicDir:false,
    outDir:join(import.meta.dirname,'../../assets/workbench'),
    rolldownOptions:{
      input:join(import.meta.dirname,'../workbench/main.js'),
      external:id=>id.startsWith('../../js/'),
      output:{entryFileNames:'workbench.js'},
    },
  },
};
