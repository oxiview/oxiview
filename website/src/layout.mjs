import {esc, icon, github} from './ui.mjs';

export function layout(ctx, {title,desc,body}) {
  const {path,url,root,zh,t,repo}=ctx;
  const brand=`<a class="brand" href="${url('')}"><img width="31" height="31" src="${root}assets/brand.svg" alt="">oxiview</a>`;
  const menu=[['',t('Overview','概览')],['docs/',t('Docs','文档')],['design/',t('Design','设计')],['components/',t('Components','组件')],['examples/',t('Examples','示例')]];
  const nav=menu.map(([key,label])=>`<a href="${url(key)}" ${(key?path.startsWith(key):path==='')?'aria-current="page"':''}>${label}</a>`).join('');
  const other=root+(zh?'':'zh/')+path;
  const social=`<a class="square xlink" href="${repo.x}" target="_blank" rel="noopener noreferrer" aria-label="X · @dangaogo" title="@dangaogo">${icon('x',16)}</a>${github(ctx)}`;
  const action=(id,name,label,extra='')=>`<button id="${id}" class="square" aria-label="${label}" title="${label}" ${extra}>${icon(name,19)}</button>`;
  const fullTitle=path?title+' · oxiview':t('oxiview — Native UI for Rust','oxiview — Rust 原生 UI 框架');
  const summary=desc||t('Explore oxiview, an open-source Rust framework for building native desktop interfaces. Browse the components, design tokens and working examples.','探索 oxiview 开源 Rust 原生桌面 UI 框架、设计规范、组件源码与交互示例。');
  return `<!doctype html>
<html lang="${zh?'zh-CN':'en'}" data-root="${root}" data-repo="${repo.slug}" data-theme="dark">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width,initial-scale=1">
  <title>${esc(fullTitle)}</title>
  <meta name="description" content="${esc(summary)}">
  <meta property="og:title" content="${esc(fullTitle)}">
  <meta property="og:description" content="${esc(summary)}">
  <meta name="theme-color" content="#090a0d">
  <link rel="icon" href="${root}assets/brand.svg">
  <link rel="canonical" href="${url(path)}">
  <link rel="alternate" hreflang="en" href="${root}${path}">
  <link rel="alternate" hreflang="zh-CN" href="${root}zh/${path}">
  <link rel="preload" href="${root}assets/Inter.ttf" as="font" type="font/ttf" crossorigin>
  <script>try{if(localStorage.getItem('oxi-theme')==='light')document.documentElement.dataset.theme='light'}catch{}</script>
  <link rel="stylesheet" href="${root}site.css">
  <script type="module" src="${root}site.js"></script>
</head><body>
<a class="skip" href="#content">${t('Skip to content','跳至正文')}</a>
<header class="mast">
  <div class="wrap bar">${brand}<nav id="nav" aria-label="${t('Main','主导航')}">${nav}</nav>
    <div class="tools">
      ${ctx.live?`<button id="mode" type="button" aria-label="${t('Switch to WebGPU','切换到 WebGPU')}" aria-pressed="false"><span>Web</span><span>WebGPU</span></button>`:''}
      <button class="search-trigger" data-search aria-haspopup="dialog" aria-label="${t('Search site','全站搜索')}">${icon('search',16)}<span>${t('Search…','搜索…')}</span><kbd data-shortcut>⌘ K</kbd></button>
      <a class="square" id="language" href="${other}" aria-label="${zh?'English':'简体中文'}" title="${zh?'English':'简体中文'}">${icon('lang',19)}</a>
      <button class="square" id="theme" aria-label="${t('Change theme','切换主题')}" title="${t('Change theme','切换主题')}">${icon('sun',19)}${icon('moon',18)}</button>
      <span class="divider"></span>${social}
      ${action('open-nav','menu',t('Menu','导航菜单'),'aria-expanded="false" aria-controls="nav"')}
    </div>
  </div>
</header>
<main id="content" tabindex="-1">${body}</main>
<footer><div class="wrap foot">${brand}<span class="license"><a href="${root}LICENSE-MIT.txt">MIT</a> / <a href="${root}LICENSE-APACHE.txt">Apache-2.0</a></span><nav aria-label="${t('Footer','页脚')}">${nav}</nav><div class="tools">${social}</div></div></footer>
<dialog aria-modal="true" class="finder" id="finder" aria-label="${t('Search oxiview','搜索 oxiview')}">
  <template id="finder-icons">${['layers','book','grid','cube','spark','pulse','play','code','term'].map(name=>`<span data-glyph="${name}">${icon(name,16)}</span>`).join('')}</template>
  <div class="finder-input"><div class="finder-field">${icon('search',18)}<input id="query" aria-label="${t('Search','搜索')}" type="search" autocomplete="off" placeholder="${t('Search components, examples, docs…','搜索组件、示例和文档…')}" role="combobox" aria-expanded="true" aria-controls="results" aria-autocomplete="list"></div><button class="finder-close" data-close>Esc</button></div>
  <div id="results" role="listbox" aria-label="${t('Results','结果')}"></div>
  <div class="finder-footer"><span>↑ ↓ &nbsp;${t('Navigate','选择')}</span><span>↵ &nbsp;${t('Open','打开')}</span><span>Esc &nbsp;${t('Dismiss','关闭')}</span></div>
</dialog>
<dialog aria-modal="true" id="viewer" class="viewer" aria-labelledby="demo-name">
  <div class="viewer-title"><strong id="demo-name"></strong><button id="zoom" type="button" hidden>100%</button><a id="pop" class="textlink" target="_blank" rel="noopener">${t('Open in tab','在新标签页打开')}${icon('external',15)}</a>
  <button class="square" data-close title="Shift + Esc" aria-label="${t('Close preview','关闭预览')}">${icon('close')}</button></div>
  <div id="stage"></div>
</dialog>
<div class="notice" role="status"></div>
</body></html>`;
}
