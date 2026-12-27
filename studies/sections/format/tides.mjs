// The bundled example was written by resources::encode_directory and
// Manifest::write, then checked by resources::validate (omnipotent-format).
export const heights = [0.3,0.6,1.2,2,2.7,3.2,3.3,3.1,2.5,1.8,1.1,0.6,0.4];
export const regions = [
  {name:'First page', start:0, end:4096, detail:'This 4 KiB page gives the version and directory size, page included. Its optional manifest names the collection “Tide tables”.'},
  {name:'Resource records', start:4096, end:4417, detail:'Both files share the source “example:tides”. Each has its own key, title, media type and provenance.'},
  {name:'Entry table', start:4417, end:4449, detail:'Each 16-byte entry points to a record and gives the end of its payload. The CSV ends at byte 4,554, where the note starts.'},
  {name:'Native payloads', start:4449, end:4664, detail:'The directory ends at byte 4,449. A 105-byte CSV and a 110-byte note follow, exactly as their author supplied them.'},
];

// Read only the fields displayed for this two-resource specimen. The v1
// descriptor is little-endian; the end offsets are absolute and exclusive.
export function inspectTides(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const u32 = at => view.getUint32(at, true);
  const u64 = at => Number(view.getBigUint64(at, true));
  const directory = u32(48), count = u32(52), total = u64(56);
  const entries = directory - count * 16;
  const manifestEnd = 68 + u32(64);
  if (String.fromCharCode(...bytes.slice(0,8)) !== 'OMNIBIN\x01' ||
      total !== bytes.length || total !== regions[3].end || count !== 2 ||
      manifestEnd > 4096 || entries !== regions[2].start ||
      u64(entries + 24) !== total) throw new Error('Unexpected example directory');
  const second = u64(entries + 8);
  if (second <= directory || second >= total) throw new Error('Unexpected example payload');
  return [
    {start:0, name:'Signature', detail:'Bytes 0–6 spell OMNIBIN. Byte 7 gives the format version: 01.'},
    {start:8, name:'Search fields', detail:'These 40 bytes are zero in a resource collection. The article search layout uses them instead.', skip:true},
    {start:48, name:'Directory', detail:`Read four bytes at offset 48, little-endian: the directory spans ${directory.toLocaleString('en-US')} bytes. The next four give the resource count: ${count}.`},
    {start:56, name:'File length', detail:`An eight-byte integer gives the length of the whole file, ${total.toLocaleString('en-US')} bytes.`, skip:true},
    {start:64, name:'Manifest', detail:`A four-byte length precedes ${manifestEnd-68} bytes of collection metadata, including the title “Tide tables”.`},
    {start:manifestEnd, name:'Padding', detail:'Unused space on the first page is filled with zeros. Jump to the records at byte 4,096.', skip:true},
    {start:4096, name:'Records', detail:'The records share a source ID, “example:tides”. They describe a CSV table and a plain text note.'},
    {start:entries, name:'Entries', detail:`Each entry is a record reference followed by an eight-byte end offset. The CSV ends at ${second.toLocaleString('en-US')}, exactly where the note starts.`},
    {start:directory, name:'CSV', detail:`The CSV starts at byte ${directory.toLocaleString('en-US')}, right after the directory. Its ${second-directory} bytes begin with the column names “hour,height_m”.`},
    {start:second, name:'Note', detail:`The final ${total-second} bytes are plain text. The second entry points to the end of the file.`},
  ];
}
