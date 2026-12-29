// Inspect a local website export. Nothing is fetched, compiled or rewritten.
import { readFileSync, readdirSync, existsSync } from 'node:fs';
import { dirname, join, basename } from 'node:path';
import { fileURLToPath } from 'node:url';
import { brotliCompressSync, constants, gzipSync } from 'node:zlib';
import { linear } from '../content/linear.mjs';
import { luminous } from '../content/luminous.mjs';
import { examples } from '../content/examples.mjs';

const site = dirname(dirname(fileURLToPath(import.meta.url)));
const dist = join(site, 'dist');
const root = dirname(site);
const pack = join(root, 'examples/luminous-precision');
const originals = join(pack, 'src/gallery_view/art');
const candidates = [
  join(root, 'crates/oxiview-text/tests/fonts/NotoSans.ttf'),
  ...readdirSync(join(pack, 'fonts')).filter(f => f.endsWith('.ttf')).map(f => join(pack, 'fonts', f)),
  ...readdirSync(originals).filter(f => f.endsWith('.png')).map(f => join(originals, f)),
];

// Read the section payload lengths of validated modules. For custom sections,
// exclude the encoded section name itself from the payload count.
function sections(bytes) {
  if (!WebAssembly.validate(bytes)) throw Error('Invalid or unsupported WebAssembly module');
  const result = { code: 0, data: 0, name: 0 };
  let cursor = 8;
  function unsigned() {
    let value = 0;
    for (let shift = 0; shift <= 28; shift += 7) {
      const byte = bytes[cursor++];
      value += (byte & 127) * 2 ** shift;
      if (byte < 128) return value;
    }
    throw Error('Invalid section length');
  }
  while (cursor < bytes.length) {
    const id = bytes[cursor++];
    const length = unsigned();
    const end = cursor + length;
    if (id === 10) result.code += length;
    if (id === 11) result.data += length;
    if (id === 0) {
      const n = unsigned();
      if (bytes.toString('utf8', cursor, cursor + n) === 'name') result.name += end - cursor - n;
    }
    cursor = end;
  }
  return result;
}

function measureModule(path) {
  const bytes = readFileSync(join(dist, path));
  const matches = [];
  for (const file of candidates) {
    const asset = readFileSync(file);
    if (!asset.length) throw Error('Empty asset ' + file);
    let start = 0, count = 0;
    while ((start = bytes.indexOf(asset, start)) !== -1) {
      count++;
      start += asset.length;
    }
    if (count) matches.push({ asset: basename(file), count, bytes: count * asset.length });
  }
  return {
    path, raw: bytes.length, ...sections(bytes),
    gzip9: gzipSync(bytes, { level: 9 }).length,
    brotli9: brotliCompressSync(bytes, {
      params: { [constants.BROTLI_PARAM_QUALITY]: 9 },
    }).length,
    matchedBytes: matches.reduce((total, item) => total + item.bytes, 0),
    matches,
  };
}

// Only the canvas dimensions are needed. Do not decode the full catalog.
function webp(path) {
  const b = readFileSync(join(dist, path));
  if (b.toString('ascii', 0, 4) !== 'RIFF' || b.toString('ascii', 8, 12) !== 'WEBP') {
    throw Error('Expected WebP asset ' + path);
  }
  let width, height;
  switch (b.toString('ascii', 12, 16)) {
    case 'VP8X':
      width = 1 + b.readUIntLE(24, 3);
      height = 1 + b.readUIntLE(27, 3);
      break;
    case 'VP8L':
      width = 1 + (b.readUInt32LE(21) & 0x3fff);
      height = 1 + ((b.readUInt32LE(21) >>> 14) & 0x3fff);
      break;
    case 'VP8 ':
      width = b.readUInt16LE(26) & 0x3fff;
      height = b.readUInt16LE(28) & 0x3fff;
      break;
    default:
      throw Error('Unsupported WebP header ' + path);
  }
  return { encoded: b.length, rgba8: width * height * 4 };
}

function images(paths) {
  const result = { files: paths.length, encoded: 0, rgba8IfDecodedTogether: 0 };
  for (const path of paths) {
    const image = webp(path);
    result.encoded += image.encoded;
    result.rgba8IfDecodedTogether += image.rgba8;
  }
  return result;
}

if (!existsSync(join(dist, 'index.html'))) throw Error('Build the website first');
const files = readdirSync(dist, { recursive: true }).sort();
const previews = new Set([...linear, ...luminous, ...examples].map(item => item.image));
console.log(JSON.stringify({
  units: 'bytes',
  note: 'Offline compression estimates and verbatim asset matches. Measure network and runtime memory separately.',
  modules: files.filter(f => f.endsWith('.wasm')).map(measureModule),
  previews: images([...previews]),
  allWebP: images(files.filter(f => f.endsWith('.webp'))),
}, null, 2));
