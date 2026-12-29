import {esc,icon} from './ui.mjs';
import {tile} from './catalog.mjs';

function tokens(ctx,luminous){
  const guide=ctx.read('docs/conventions/'+(luminous?'luminous-precision':'ui-design')+'.md');
  const colors=Array.from(guide.matchAll(/^\| `([a-z0-9_]+)` \| `(#[\dA-F]+)` \| `(#[\dA-F]+)` \|/gm));
  const types=Array.from(guide.matchAll(/^\|\s+`?(\w+)`?\s+\|\s+(\d+) \/ (\d+) \| (\d+) \|/gm));
  const {t}=ctx;
  if(!colors.length || !types.length) throw Error('Design reference tables missing');
  return `<section class="token-section" data-palette="${luminous?'luminous':'linear'}" ${luminous?'hidden':''}>
  <p>${luminous?t('The optional optical pack adds translucent surfaces, springs, and highlights that follow the edge of a control.','可选的光学组件包，为控件加入半透明表面、弹簧动画和沿边框移动的高光。'):t('The default desktop system pairs neutral surfaces with an indigo accent. Roles carry the same meaning across light and dark appearances.','默认桌面体系以中性色表面搭配靛蓝强调色。每个语义角色在明暗主题下保持相同的用途。')}</p>
  <h2>${t('Color tokens','色彩令牌')} <sup>${colors.length}</sup></h2><p>${t('Switch the site theme to see both palettes. Select a swatch to copy its hex value.','切换网站主题即可切换色板。点击色块复制十六进制色值。')}</p>
  <div class="swatches">${colors.map(([,name,a,b])=>{
    const [dark,light]=luminous?[a,b]:[b,a];
    return `<button class="swatch" data-dark="${dark}" data-light="${light}" style="--dark:${dark};--light:${light}"><i></i><b>${name}</b><code><span>${dark}</span><span>${light}</span></code>${icon('copy',13)}</button>`;
  }).join('')}</div>
  <h2>${t('Type scale','字体层级')}</h2><p>${t('Inter for UI text and JetBrains Mono for code and readouts. Measurements are in logical points.','界面文字使用 Inter，代码和数字读数使用 JetBrains Mono，尺寸以逻辑点为单位。')}</p>
  <div class="scale">${types.map(([,name,size,line,weight])=>`<div><b style="font:${weight} ${size}px/${line}px var(--${/Mono|Code|Keycap|Digit/.test(name)?'mono':'sans'})">${name}</b><code>${size} / ${line} · ${weight}</code></div>`).join('')}</div></section>`;
}

function icons(ctx){
  const source=ctx.read('crates/oxiview-widgets/src/icon/names.rs').split('icon_catalog! {').at(-1);
  const paths=Array.from(source.matchAll(/^ +(\w+) => ("[^"]+"|concat!\([\s\S]*?\)),/gm),([,name,expression])=>[name,Array.from(expression.matchAll(/"([^"]+)"/g),m=>m[1]).join('')]);
  return `<div class="icon-board">${paths.map(([name,d])=>`<button data-clip="IconName::${name}" title="IconName::${name}"><svg viewBox="0 0 16 16" width="23" height="23" stroke-width="1.4" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><path d="${esc(d)}"/></svg>${name}</button>`).join('')}</div>`;
}

export function design(ctx){
  const {t,items}=ctx;
  const title=t('Design systems','设计体系');
  const desc=t('Two visual languages share the same Rust controls. Explore their colors, typography and interaction patterns.','两套视觉语言共用同一套 Rust 控件。探索它们的色彩、排版和交互模式。');
  return {title,desc,body:`<div class="wrap reading">
    <aside class="sidebar"><strong>${t('Design','设计')}</strong><a href="#foundations">${t('Foundations','设计基础')}</a><a href="#symbols">${t('Icons','图标')}</a><a href="#guide">${t('Studio pages','设计工作台')}</a></aside>
    <article class="prose" id="foundations"><span class="overline">${icon('layers')} oxiview / ${t('Design','设计')}</span><h1>${title}</h1><p class="lead">${desc}</p>
    <div class="pills"><button data-system="linear" aria-pressed="true">Linear Precision</button><button data-system="luminous" aria-pressed="false">Luminous Precision</button></div>
    ${tokens(ctx,false)}${tokens(ctx,true)}
    <h2 id="symbols">${t('Icons','图标')}</h2><p>${t('The built-in vector icons use a 16-point grid. Select one to copy its Rust identifier.','内置矢量图标使用 16 点网格。点击复制 Rust 标识符。')}</p>
    ${icons(ctx)}
    <h2 id="guide">${t('Design studio','设计工作台')}</h2><div class="tiles">${items.filter(i=>i.section==='design').map(i=>tile(ctx,i)).join('')}</div></article>
  </div>`};
}
