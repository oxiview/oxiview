// Check the last export in place. Never rebuild or fetch remote resources here.
import assert from 'node:assert/strict';
import {existsSync, readFileSync, readdirSync, statSync} from 'node:fs';
import {join, sep} from 'node:path';
import {fileURLToPath} from 'node:url';
import {examples} from '../content/examples.mjs';
import {linear} from '../content/linear.mjs';
import {luminous} from '../content/luminous.mjs';
import {guide, glassResults, checkStarter, checkExcerpt, checkDestinations, checkDetail} from './content.mjs';
import './tests/content.mjs';
import './tests/mode.mjs';
import './tests/loader.mjs';
import {validateGraph} from '../src/loader.js';
import {category, esc, route, sectionOf} from '../src/ui.mjs';

const site = fileURLToPath(new URL('../', import.meta.url));
const dist = process.argv[2] || join(site, 'dist');
const workspace = join(site, '..');
const read = path => readFileSync(join(dist, path), 'utf8');
const original = path => readFileSync(join(workspace,path),'utf8');
const reference = guide(original);
const {version, release, rustVersion, edition} = reference;
checkStarter(original('examples/oxiview-ui-design/src/design/getting_started.rs'), reference);
checkDestinations(luminous,original('examples/luminous-precision/src/app/launch.rs'));
const repo = JSON.parse(readFileSync(join(site, 'content/repository.json'), 'utf8'));
assert(existsSync(join(dist, 'index.html')), 'Missing dist. Run npm run build or npm run build:static first.');
assert.match(repo.slug, /^[\w.-]+\/[\w.-]+$/);
assert.match(repo.x, /^https:\/\/x\.com\/[\w]+$/);
assert(Number.isSafeInteger(repo.stars) && repo.stars >= 0, 'Invalid GitHub star count');

const items = [...linear, ...luminous, ...examples];
assert.equal(new Set(items.map(i => i.id)).size, items.length, 'Duplicate catalog slug');
assert(linear.length >= 51 && luminous.length >= 19 && examples.length >= 15, 'Incomplete case inventory');
assert(linear.filter(i => i.section === 'components').length >= 24, 'Missing Linear controls');
assert(luminous.every(i => i.live === 'luminous'), 'Luminous cases need a runnable preview');
const packages = readdirSync(join(workspace, 'examples')).filter(name =>
  existsSync(join(workspace, 'examples', name, 'Cargo.toml')));
assert.deepEqual(examples.map(i => i.source).sort(), packages.map(name => 'examples/' + name).sort());
for (const item of examples) {
  const name=item.source.slice('examples/'.length);
  assert.equal(item.id,'example-'+name);
  assert.equal(item.command.split(' -- ')[0],'cargo run --release -p '+name,'Wrong package for '+item.id);
  checkExcerpt(item.rustSource,original(item.rustSource),item.rust);
  if(item.oxiSource || item.oxi){
    assert(item.oxiSource,'Missing .oxi source for '+item.id);
    checkExcerpt(item.oxiSource,original(item.oxiSource),item.oxi);
  }
}
for (const item of items) {
  assert.match(item.id, /^[a-z0-9]+(?:-[a-z0-9]+)*$/);
  for (const field of ['title', 'description', 'group']) {
    assert(item[field]?.trim(), `${item.id} missing ${field}`);
    assert.match(item[field+'Zh'], /\p{Script=Han}/u, `${item.id} missing ${field}Zh`);
  }
  assert.match(item.command, /^cargo run /);
  assert.match(item.image, /^assets\/[\w/-]+\.(webp|png)$/);
  const image = readFileSync(join(site, item.image));
  assert(image.length && image.equals(readFileSync(join(dist, item.image))), 'Stale preview for '+item.id);
  const source = item.rustSource || item.source;
  for (const file of [source, item.oxiSource].filter(Boolean)) {
    assert(statSync(join(workspace, file)).isFile(), `Missing source ${file}`);
    assert(read('source/'+file+'.txt')===original(file),'Stale source export for '+file);
  }
}

const live = existsSync(join(dist, 'demos'));
const demos = {luminous: 'luminous', widgets: 'gallery'};
if (live) {
  const release=JSON.parse(read('gpu/manifest.json'));
  validateGraph(release);
  for(const asset of Object.values(release.nodes)){
    assert.equal(statSync(join(dist,asset.path)).size,asset.bytes);
  }
  assert(WebAssembly.validate(readFileSync(join(dist,'gpu/runtime_bg.wasm'))));
  for (const font of ['NotoSans.ttf', 'EditingFixture.otf']) assert(statSync(join(dist, 'demos/widgets', font)).size > 0);
  for (const [folder, module] of Object.entries(demos)) {
    const dir = join(dist, 'demos', folder);
    for (const name of ['index.html', 'main.js', 'browser.js', 'editor.js', module+'.js']) {
      assert(statSync(join(dir, name)).size > 0, `Incomplete demo ${folder}/${name}`);
    }
    assert(WebAssembly.validate(readFileSync(join(dir, module+'_bg.wasm'))), `Invalid WASM for ${folder}`);
  }
}

// Use a non-root base to catch links escaping a subdirectory deployment.
const base = new URL('https://local.invalid/oxiview/');
const files = new Set(readdirSync(dist, {recursive:true}).map(name => name.split(sep).join('/')));
const pages = new Map();
for (const file of files) {
  if (!file.endsWith('.html')) continue;
  const html = read(file).replace(/<(pre|code)\b[^>]*>[\s\S]*?<\/\1>/gi, '');
  const ids = [...html.matchAll(/\sid=["']([^"']+)["']/g)].map(m => m[1]);
  assert.equal(new Set(ids).size, ids.length, `Duplicate id in ${file}`);
  pages.set(file, {html, ids: new Set(ids), links: []});
}
function resolveLink(file, raw) {
  const where = `${file} → ${raw}`;
  assert(raw && raw !== '#', where);
  const url = new URL(raw.replaceAll('&amp;', '&'), new URL(file, base));
  if (url.origin !== base.origin) {
    assert(['http:', 'https:', 'mailto:', 'data:'].includes(url.protocol), where);
    return url;
  }
  assert(url.pathname.startsWith(base.pathname), where);
  const path = decodeURIComponent(url.pathname.slice(base.pathname.length));
  const target = path.endsWith('/') || !path ? path+'index.html' : path;
  assert(files.has(target), where);
  if (url.hash) assert(pages.get(target)?.ids.has(decodeURIComponent(url.hash.slice(1))), where);
  return url;
}
for (const [file, page] of pages) {
  for (const [, raw] of page.html.matchAll(/\s(?:href|src)=["']([^"']*)["']/gi)) {
    page.links.push(resolveLink(file, raw));
  }
  for (const [, hash] of page.html.matchAll(/url\((#[^)]+)\)/g)) resolveLink(file, hash);
  if (file.startsWith('demos/')) continue;
  assert.doesNotMatch(page.html, /\b(?:undefined|NaN|TODO|FIXME|TBD|Lorem ipsum)\b|\[object Object\]|\$\{/i, file);
  assert(page.html.includes(`href="https://github.com/${repo.slug}"`) && page.html.includes(`href="${repo.x}"`), file);
  assert(page.html.match(/data-stars[^>]*>(\d+)</)?.[1] === String(repo.stars), `Star count in ${file}`);
  assert.match(page.html, /<link rel="canonical" href="[^"?]+">/,file);
  assert.equal(page.ids.has('mode'),live,'Mode switch in '+file);
  for(const [,variants] of page.html.matchAll(/ srcset="([^"]+)"/g)){
    for(const candidate of variants.split(','))resolveLink(file,candidate.trim().split(' ')[0]);
  }
  if (!live) assert(!page.html.includes('data-live='), `Unexpected demo launcher in ${file}`);
}
for (const [, url] of read('site.css').matchAll(/url\(\s*["']?([^"')\s]+)["']?\s*\)/g)) resolveLink('site.css',url);

const routes = ['', 'docs/', 'design/', 'components/', 'examples/', ...items.map(route)];
for (const locale of ['', 'zh/']) {
  const paths = routes.map(path => locale + path);
  const home=read(locale+'index.html'), docs=read(locale+'docs/index.html');
  for (const {panes,adaptive} of glassResults(original)) {
    assert(home.includes(`data-panes="${panes}">${adaptive} ms</dd>`), 'Stale glass result on '+locale+'index.html');
  }
  assert(home.includes('/blob/main/docs/performance/glass.md'), 'Missing glass report link');
  assert(home.includes('data-clip="cargo add oxiview@='+version+'"') &&
    home.includes('<code>cargo add oxiview@='+version+'</code>') && home.includes('<span>v'+version+'</span>'),
    'Stale website install command or release badge in '+locale+'index.html');
  for(const expected of [rustVersion, 'cargo new hello-oxiview --edition '+edition,
    'release/'+version+'/', 'https://docs.rs/oxiview/'+version+'/', 'oxiview = &quot;='+version+'&quot;',
    locale?release.summaryZh:release.summary,locale?release.developmentZh:release.development]){
    assert(docs.includes(expected),'Stale '+locale+'docs/index.html, expected '+expected);
  }
  const search = JSON.parse(read(locale+'search.json'));
  assert.deepEqual(search.map(hit => hit.href).sort(), [...paths].sort(), `Search coverage ${locale}`);
  for (const path of paths) {
    assert(pages.get(path+'index.html')?.html.includes(`<html lang="${locale?'zh-CN':'en'}"`), `Missing page or language ${path}`);
  }
  for (const item of items) {
    const path = locale+route(item)+'index.html';
    const {html, links} = pages.get(path);
    const title = locale ? item.titleZh : item.title;
    assert(html.includes('<h1>'+esc(title)+'</h1>'), 'Missing title in '+path);
    const index = pages.get(locale+sectionOf(item.section)+'/index.html');
    assert(index.links.some(url => url.pathname === base.pathname+locale+route(item)), 'Missing catalog link to '+path);
    const entry = search.find(hit => hit.href === locale+route(item));
    assert.equal(entry?.name, title, 'Stale search title for '+path);
    assert.equal(entry.group, category(item.section, !!locale), 'Stale search group for '+path);
    checkDetail(item, read(path), locale);
    for (const file of [item.rustSource || item.source, item.oxiSource].filter(Boolean)) {
      assert(links.some(url => url.pathname === base.pathname+'source/'+file+'.txt'), 'Missing source link in '+path);
    }
    if (!live || !item.live) continue;
    const demo = links.find(url => url.pathname === base.pathname+'demos/'+item.live+'/');
    assert(demo && html.includes(`data-live="${item.live}"`), `Missing live demo for ${item.id}`);
    if (item.section === 'luminous') assert.equal(demo.searchParams.get('case'), item.id);
    if (locale) assert.equal(demo.searchParams.get('lang'), 'zh');
  }
}
console.log(`Verified ${items.length} cases, ${routes.length * 2} pages and ${live ? 'both WebGPU demos' : 'static-only output'}.`);
