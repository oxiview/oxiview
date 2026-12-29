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
  const url = new URL(el.dataset.original||el.src);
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

function pills(root) {
  return many(root, 'button').map(el => ({action:action(el), text: own(el),
    count: text(one(el,'small')), active: selected(el)}));
}

function catalog(el, manifest) {
  const input = one(el,'[data-filter-text]');
  return {
    kind:'catalog', heading:text(one(el,'.overline')).toUpperCase(),
    icon: many(el,'[data-filter]').some(b=>b.dataset.filter==='components') ? 'layers' : 'grid',
    title:own(one(el,'h1')), count:text(one(el,'sup')), lead:text(one(el,'.lead')),
    items:tiles(manifest,el), filters:pills(one(el,'.pills')),
    input:{action:action(input), value:input.value, hint:input.placeholder, focused:input===document.activeElement,
      before:input.value.slice(0, input.selectionStart), through:input.value.slice(0, input.selectionEnd)},
    empty:own(one(el,'.empty')), clear:link(one(el,'[data-clear]')),
  };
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

function paragraph(el) {
  const runs = [];
  for (const child of el.childNodes) {
    if (child.nodeType !== 3 && child.nodeType !== 1) continue;
    const value = child.textContent.replace(/[\t\r\n ]+/g,' ');
    if (!value) continue;
    runs.push({text:value, kind:child.localName || '', action:action(child)});
  }
  return {kind:'paragraph', bullet:el.localName==='li', source:el.classList.contains('source-path'),runs};
}

function block(el, manifest) {
  if (el.hidden) return [];
  if (el.matches('ul,.token-section')) return Array.from(el.children).flatMap(c=>block(c,manifest));
  if (el.matches('h2')) return [{kind:'heading', text:own(el), count:text(one(el,'sup')), id:el.id}];
  if (el.matches('p:not(.lead),li')) return [paragraph(el)];
  if (el.matches('.pills')) return [{kind:'pills', items:pills(el)}];
  if (el.matches('.swatches')) return [{kind:'swatches',items:many(el,'button').map(b=>({
    name:text(one(b,'b')), dark:b.dataset.dark, light:b.dataset.light, action:action(b),
  }))}];
  if (el.matches('.scale')) return [{kind:'scale',items:many(el,'div').map(row=>({
    name:text(one(row,'b')), specs:text(one(row,'code')),
  }))}];
  // The design icon board uses the original 16-unit viewBox paths. Named
  // UI icons elsewhere in the document use the shared 24-unit viewBox.
  if (el.matches('.icon-board')) return [{kind:'icons',items:many(el,'button').map(b=>({
    ...link(b), path:one(b,'path').getAttribute('d'), viewBox:16,
  }))}];
  if (el.matches('.tiles')) return [{kind:'tiles', items:tiles(manifest,el)}];
  if (el.matches('.inline-actions')) return [{kind:'actions',items:many(el,'a').map(button)}];
  if (el.matches('a.btn')) return [{kind:'actions',items:[button(el)]}];
  if (el.matches('.detail-art')) return [{kind:'image',action:action(el),...asset(one(el,'img'),manifest)}];
  if (el.matches('.codebox')) return [codeData(el)];
  if (el.matches('.prevnext')) return [{kind:'neighbors',items:many(el,'a').map(link)}];
  return [];
}

export function libraryData(manifest = {}) {
  const main = document.querySelector('main');
  const list = one(main,'.library');
  if (list) return catalog(list,manifest);
  const article = one(main,'.prose');
  if (!article) return null;
  const sidebar = one(main,'.sidebar');
  return {
    kind:one(main,'.detail')?'detail':'reading',
    id:article.id, back:link(one(main,'.back')),
    icon:article.id==='foundations'?'layers':'book',
    heading:text(one(article,'.overline,.meta')).toUpperCase(),
    title:text(one(article,'h1')), lead:text(one(article,'.lead')),
    category:text(one(sidebar,'strong')),
    links:many(sidebar,'a').map(a=>({...link(a),
      active:a.hasAttribute('aria-current')||a.classList.contains('active'),
      current:a.hasAttribute('aria-current'), anchor:a.getAttribute('href').startsWith('#')?a.hash.slice(1):'',
    })),
    blocks:Array.from(article.children).flatMap(el=>block(el,manifest)),
  };
}
