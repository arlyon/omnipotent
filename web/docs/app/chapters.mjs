// Chapter IDs match the MDX filenames.
export const sections = [
  { title: 'Using the device', pages: ['start', 'collections', 'reading', 'maps', 'assistants', 'recovery'] },
  { title: 'Hardware', pages: ['hardware', 'bom', 'mainboard', 'peripherals', 'power', 'mechanics'] },
  { title: 'Software', pages: ['architecture', 'entrypoints', 'graph'] },
  { title: 'Applications', pages: ['web', 's31', 'c6', 'linux', 'browser', 'packer'] },
  { title: 'Shared modules', pages: ['modules', 'application', 'protocols', 'device'] },
  { title: 'Data and maps', pages: ['formats', 'omnibin', 'compression', 'geography'] },
  { title: 'Search engine', pages: ['embeddings', 'ranking', 'bm25', 'simd'] },
  { title: 'Engineering reference', pages: ['packages', 'build', 'firmware', 'verification', 'reference'] },
];
export const chapters = sections.flatMap((group) => group.pages);
