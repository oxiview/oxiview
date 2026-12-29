// Project the current document's semantic content and control state. The
// retained Rust view owns all measurement, wrapping, scrolling and drawing.
const one = (root, selector) => root?.querySelector(selector);
const many = (root, selector) => Array.from(root?.querySelectorAll(selector) || []);
const text = el => el?.textContent.trim() || '';
const own = el => Array.from(el?.childNodes || []).filter(n=>n.nodeType===3)
  .map(n => n.textContent).join('').trim();
const action = el => el?.dataset?.oxiId || '';
const link = el => ({text: text(el), action: action(el)});
const selected = el => el.getAttribute('aria-pressed') === 'true';
const button = el => ({...link(el), primary: el.classList.contains('primary'),
  icon: el.dataset.live ? 'play' : el.hash === '#source' ? 'code' : 'arrow'});

function asset(el, manifest) {
  const url = new URL(el.src);
  const root = new URL(document.documentElement.dataset.root || './', location.href);
  const key = url.origin === root.origin && url.pathname.startsWith(root.pathname)
    ? url.pathname.slice(root.pathname.length) : url.href;
  const record = manifest[key];
  return {key, ratio: record?.aspectRatio || (record && record.width / record.height) || 1.74};
}

export function tiles(manifest = {}, root = document.querySelector('main')) {
  return many(root, '.tile:not([hidden])').map(el => ({
    action: action(el),
    ...asset(one(el, 'img'),manifest),
    cover: el.dataset.group === 'luminous',
    live: text(one(el,'.tag-live')),
    group: text(one(el,'.meta')).toUpperCase(),
    title: text(one(el,'h3')),
    description: text(one(el,'p')),
  }));
}

export function codeData(el) {
  const copy = one(el,'[data-copy]');
  const source = one(el,'pre:not([hidden]) code');
  return {
    kind:'code', copy:link(copy), title:text(one(el,'.codehead > span')),
    tabs:many(el,'.code-tab').map(tab=>({...link(tab),active:selected(tab)})),
    tokens:Array.from(source.childNodes, part=>({
      text:part.textContent, style:part.className?.replace(/^syn-/,'') || '',
    })),
  };
}
