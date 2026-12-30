// Repository sources used by both the publisher and the offline content check.
import assert from 'node:assert/strict';
import {esc} from '../src/ui.mjs';

export function guide(read) {
  const version = read('CHANGELOG.md').match(/^## \[([0-9][^\]]*)\]/m)?.[1];
  assert(version, 'Missing numbered release in CHANGELOG.md');
  const release = JSON.parse(read('website/content/release.json'));
  assert.equal(release.version, version,
    'Review website/content/release.json against the latest numbered CHANGELOG.md release');
  for (const field of ['summary', 'summaryZh', 'development', 'developmentZh']) {
    assert(release[field]?.trim(), 'Missing website release text for '+field);
  }
  const section = read('Cargo.toml').split(/^\[workspace\.package\]\s*$/m)[1]?.split(/^\[/m)[0];
  const rustVersion = section?.match(/^rust-version\s*=\s*"(\d+\.\d+\.\d+)"/m)?.[1];
  const edition = section?.match(/^edition\s*=\s*"(\d{4})"/m)?.[1];
  assert(rustVersion && edition, 'Missing rust-version or edition in Cargo.toml [workspace.package]');
  return {version, release, rustVersion, edition};
}

// The studio exposes a copyable Cargo.toml in the Get Started capture.
// Keep its published dependencies and toolchain in step with the browser guide.
export function checkStarter(source, {version, rustVersion, edition}) {
  const manifest = source.match(/const CARGO_TOML: &str = r#"([\s\S]*?)"#;/)?.[1];
  assert(manifest, 'Missing CARGO_TOML in the native Get Started guide');
  for (const [name, pattern, expected] of [
    ['edition', /^edition\s*=\s*"([^"]+)"/m, edition],
    ['rust-version', /^rust-version\s*=\s*"([^"]+)"/m, rustVersion],
    ['oxiview', /^oxiview\s*=\s*\{\s*version\s*=\s*"([^"]+)"/m, '='+version],
    ['oxiview-macros', /^oxiview-macros\s*=\s*"([^"]+)"/m, '='+version],
  ]) {
    assert.equal(manifest.match(pattern)?.[1], expected,
      'Review '+name+' in examples/oxiview-ui-design/src/design/getting_started.rs and refresh the website capture');
  }
}

// Only the application catalog promises verbatim excerpts. The optical
// recipes are intentionally shortened calls and have a separate launch check.
export function checkExcerpt(file, source, excerpt) {
  const lines = s => s.trim().split(/\r?\n/).map(line => line.trim()).join('\n');
  assert(excerpt?.trim() && ('\n'+lines(source)+'\n').includes('\n'+lines(excerpt)+'\n'),
    'Stale website/content/examples.mjs excerpt from '+file);
}

export function checkDestinations(items, source) {
  // An unknown case falls back to the stage. Only these two intentionally start there.
  const initial = ['aurora-light-field', 'optical-dock'];
  const code = source.replace(/\/\*[\s\S]*?\*\//g, '').replace(/\/\/.*$/gm, '');
  const arms = code.match(/\bfn parse\(id: &str\) -> Self\s*\{\s*match id\s*\{([\s\S]*?)\n\s*\}/)?.[1];
  assert(arms, 'Missing Luminous destination table in src/app/launch.rs');
  const destinations = Array.from(arms.matchAll(/^\s*"([a-z0-9-]+)"\s*=>\s*Self::\w+/gm), m => m[1]);
  assert.deepEqual(items.map(item => item.id).sort(), [...initial, ...destinations].sort(),
    'website/content/luminous.mjs and examples/luminous-precision/src/app/launch.rs disagree');
}

export function checkDetail(item, page, locale) {
  const id = locale+item.id;
  const description = locale ? item.descriptionZh : item.description;
  assert(page.includes('<p class="lead">'+esc(description)+'</p>'), 'Stale description for '+id);
  assert(page.includes('<code>'+esc(item.command)+'</code>'), 'Stale run command for '+id);
  const blocks = new Map();
  for (const [, name, code] of page.matchAll(/<pre\b[^>]*aria-label="([^"]+)"[^>]*>\s*<code>([\s\S]*?)<\/code>/g)) {
    blocks.set(name, code.replace(/<\/?span\b[^>]*>/g, ''));
  }
  for (const [language, snippet] of [['Rust', item.rust], ['.oxi', item.oxi]]) {
    if (snippet) assert(blocks.get(language) === esc(snippet), 'Missing or stale '+language+' snippet for '+id);
  }
}

// Use the same offscreen series as the public report. Older tables in
// the same file describe different workloads or display measurements.
export function glassResults(read) {
  const report=read('docs/performance/glass.md');
  const section=report.split('### Moving backdrop at 1920 × 1200 px')[1]?.split(/^## /m)[0];
  assert(section?.includes('Updated Adaptive'), 'Missing Adaptive glass comparison');
  const rows=[...section.matchAll(/^\| (\d+) \| ([\d.]+) \/ [\d.]+ \| [\d.]+ \/ [\d.]+ \| ([\d.]+) \/ [\d.]+ \| ([\d.]+%) \|$/gm)]
    .map(([,panes,skia,adaptive,reduction])=>({panes,skia,adaptive,reduction}));
  assert.deepEqual(rows.map(r=>r.panes),['1','2','4','8','16'],'Review glass report rows');
  for(const file of ['README.md','README_ZH.md']){
    const markdown=read(file);
    for(const {panes,skia,adaptive,reduction} of rows){
      assert(markdown.includes(`| ${panes} | ${adaptive} ms | ${skia} ms | ${reduction} |`),
        'Stale glass performance table in '+file);
    }
  }
  return rows.filter(row=>['1','2','16'].includes(row.panes));
}
