import assert from 'node:assert/strict';
import {guide, checkStarter, checkExcerpt, checkDestinations, checkDetail} from '../content.mjs';
import {design} from '../../src/design.mjs';
import {codebox} from '../../src/ui.mjs';

const sources = {
  'CHANGELOG.md': '## [Unreleased]\n## [0.2.0] - 2026-11-01\n## [0.1.0]',
  'Cargo.toml': '[workspace.package]\nedition = "2024"\nrust-version = "1.100.1"\nversion = "0.0.0"',
  'website/content/release.json': JSON.stringify({
    version:'0.2.0', summary:'A', summaryZh:'B', development:'C', developmentZh:'D'
  }),
};
const read = path => sources[path];
const reference = guide(read);
assert.equal(reference.version, '0.2.0');
const starter = `const CARGO_TOML: &str = r#"[package]
edition = "2024"
rust-version = "1.100.1"
[dependencies]
oxiview = { version = "=0.2.0" }
[build-dependencies]
oxiview-macros = "=0.2.0""#;`;
checkStarter(starter, reference);
assert.throws(() => checkStarter(starter.replace('=0.2.0', '=0.1.0'), reference), /getting_started.rs/);
sources['CHANGELOG.md'] = '## [0.3.0] - 2026-12-01';
assert.throws(() => guide(read), /release.json/);
checkExcerpt('source.rs', '    one();\r\n    two();\r\n', 'one();\ntwo();');
assert.throws(() => checkExcerpt('source.oxi', 'one();', 'other();'), /source.oxi/);
assert.throws(() => checkExcerpt('source.rs', 'xone();', 'one();'), /source.rs/);

const cases = ['aurora-light-field', 'optical-dock', 'sample'].map(id => ({id}));
const router = `fn parse(id: &str) -> Self {
    match id {
        "sample" => Self::Glass,
        _ => Self::Stage,
    }
}
fn other() {
    "ignored" => Self::Gallery(1),
}`;
checkDestinations(cases, router);
assert.throws(() => checkDestinations(cases, router.replace('"sample"', '// "sample"')), /launch.rs/);
assert.throws(() => checkDestinations(cases, router.replace('"sample"', '"renamed"')), /launch.rs/);

const item = {id:'demo', rust:'let label = text("Hi");', oxi:'<Label />', command:'cargo run', description:'Demo'};
const page = '<p class="lead">Demo</p><code>cargo run</code>'+
  codebox({t:en=>en}, [['Rust',item.rust],['.oxi',item.oxi]]);
checkDetail(item, page, '');
assert.throws(() => checkDetail(item, page.replace('aria-label=".oxi"', ''), ''), /\.oxi snippet/);
assert.throws(() => checkDetail(item, page.replace('Hi', 'Bye'), ''), /Rust snippet/);

function render({color='#aabbcc', icon='"M0 0"' }={}) {
  return design({
    t: en=>en, items:[],
    read(file) {
      if(file.endsWith('names.rs'))return 'icon_catalog! {\n    Sample => '+icon+',\n}';
      const header = file.endsWith('ui-design.md') ?
        '| Native role | Light | Dark | Use |' : '| Role | Obsidian Dark | Porcelain Light | Use |';
      return [header, '| --- | --- | --- | --- |',
        '| `canvas` | `#123456` | `#765432` | Base |',
        '| `text` | `'+color+'` | `#ffffff` | Text |', '',
        '| Role | Size / line height | Weight |', '| --- | --- | --- |', '| Label | 12 / 16 | 500 |'
      ].join('\n');
    },
  }).body;
}
assert.match(render(), /data-dark="#ffffff" data-light="#aabbcc"/);
assert.match(render(), /data-dark="#aabbcc" data-light="#ffffff"/);
assert.throws(() => render({color:'#broken'}), /ui-design.md/);
assert.throws(() => render({icon:'r"M0 0"'}), /names.rs/);
console.log('Website content regression checks passed.');
