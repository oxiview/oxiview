// Produce a resource dictionary from the staged site, independent of the deployment prefix.
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import {copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync} from 'node:fs';
import {dirname, extname, join} from 'node:path';
import {imageInfo} from '../src/images.js';
import {linear} from '../content/linear.mjs';
import {luminous} from '../content/luminous.mjs';
import {examples} from '../content/examples.mjs';

const titles = new Map([...linear, ...luminous, ...examples].map(item =>
  [item.image, {alt: item.title, altZh: item.titleZh}]));
const types = {'.webp': 'image/webp', '.png': 'image/png', '.ttf': 'font/ttf', '.otf': 'font/otf'};

function resource(out, path) {
  const data = readFileSync(join(out, path));
  const type = types[extname(path)];
  const info = {path, type, bytes: data.length, sha256: createHash('sha256').update(data).digest('hex')};
  if (type.startsWith('image/')) {
    const measured = imageInfo(data);
    if (measured.type !== type || !measured.width || !measured.height) throw Error('Invalid asset: ' + path);
    Object.assign(info, measured, {aspectRatio: measured.width / measured.height});
  }
  return info;
}

function thumbnail(out, original, width) {
  const path = 'assets/thumbs/' + original.sha256.slice(0, 24) + '-' + width + '.webp';
  const destination = join(out, path);
  const previous = join(dirname(out), 'dist', path);
  mkdirSync(dirname(destination), {recursive: true});
  if (existsSync(previous) && previous !== destination) {
    copyFileSync(previous, destination);
  } else {
    const run = spawnSync('cwebp', ['-quiet', '-resize', String(width), '0', '-m', '2', '-q', '86',
      '-alpha_q', '100', join(out, original.path), '-o', destination], {encoding: 'utf8'});
    if (run.status !== 0) throw Error('Thumbnail failed for ' + original.path + ': ' + (run.stderr || run.error));
  }
  const item = resource(out, path);
  if (item.width !== width || Math.abs(item.height - width / original.aspectRatio) > 1) {
    throw Error('Incorrect thumbnail dimensions: ' + path);
  }
  return item;
}

// Call after copying the original assets and fonts. A build without cwebp
// still works because the browser can downsample the original during decode.
export function prepareAssets(out, {thumbnails = true} = {}) {
  const enabled = thumbnails && spawnSync('cwebp', ['-version']).status === 0;
  const manifest = {};
  function collect(prefix) {
    for (const entry of readdirSync(join(out, prefix), {withFileTypes: true}).sort((a,b) => a.name.localeCompare(b.name))) {
      const key = prefix + '/' + entry.name;
      if (entry.isDirectory()) {
        if (key !== 'assets/thumbs') collect(key);
        continue;
      }
      if (!entry.isFile() || !Object.hasOwn(types, extname(key))) continue;
      const item = resource(out, key);
      if (item.type.startsWith('image/')) {
        const text = titles.get(key);
        Object.assign(item, text || {alt: '', altZh: ''});
        item.variants = [];
        // The glass plates must retain their shared view box and alpha.
        if (enabled && !key.startsWith('assets/stack/')) {
          for (const width of [400, 800, 1280]) {
            if (width < item.width && width * width / item.aspectRatio <= 4 * 1024 * 1024) {
              item.variants.push(thumbnail(out, item, width));
            }
          }
        }
      }
      manifest[key] = item;
    }
  }
  collect('assets');
  return manifest;
}
