import {esc,icon,route,localized,category,sectionOf,launch,codebox} from './ui.mjs';

const galleryControls=new Set(['button','toggle','text-field','segmented','virtual-list','scroll-area']);
const groupLabel=(item,zh)=>localized(item,'group',zh);
const title=(item,zh)=>esc(localized(item,'title',zh));
const description=(item,zh)=>esc(localized(item,'description',zh));

export function tile(ctx,item) {
  const {zh,root,url,t}=ctx;
  const words=[item.title,item.titleZh,item.group,groupLabel(item,true),item.id,item.description,item.descriptionZh,item.section].join(' ');
  return `<a class="tile" href="${url(route(item))}" data-group="${item.section}" data-words="${esc(words.toLowerCase())}">
    <div class="tile-art ${item.section}"><img loading="lazy" src="${root}${item.image}" alt="">${item.live&&ctx.live?`<span class="tag-live">${icon('play',11)}WebGPU</span>`:''}</div>
    <div class="tile-text"><div class="meta">${esc(groupLabel(item,zh))}</div>
    <h3>${title(item,zh)}${icon('arrow',17)}</h3><p>${description(item,zh)}</p></div></a>`;
}

export function catalog(ctx, mode) {
  const {t,items,zh}=ctx;
  const components=mode==='components';
  const sections=components?['luminous','components']:['examples','2d','3d','devtools','patterns'];
  const cards=sections.flatMap(key=>items.filter(item=>item.section===key));
  const heading=components?t('Components','组件库'):t('Examples','示例库');
  const desc=components?
    t('Explore the controls in Linear Precision and the optical effects in Luminous. Open a component to inspect its code and behavior.','浏览 Linear Precision 基础控件与 Luminous 光学动效，打开组件查看代码和交互方式。'):
    t('From complete desktop applications to rendering experiments. Browse the source and run each example locally.','从完整桌面应用到图形渲染实验，查看源代码，复制命令在本机运行。');
  return {title:heading,desc,body:`<section class="wrap library">
    <div class="page-intro"><span class="overline">${icon(components?'layers':'grid',17)} oxiview / ${t('Library','资源库')}</span>
    <h1>${heading}<sup>${cards.length}</sup></h1><p class="lead">${desc}</p></div>
    <div class="toolbar"><div class="pills">${['all',...sections].map(s=>`<button aria-pressed="${s==='all'}" data-filter="${s}">${s==='all'?t('All','全部'):category(s,zh)} <small>${s==='all'?cards.length:cards.filter(i=>i.section===s).length}</small></button>`).join('')}</div>
    <label class="filter">${icon('search',17)}<input type="search" data-filter-text placeholder="${components?t('Find a component','查找组件'):t('Find an example','查找示例')}" aria-label="${t('Filter this collection','筛选当前列表')}"></label></div>
    <div class="tiles">${cards.map(item=>tile(ctx,item)).join('')}</div>
    <p class="empty" hidden>${t('No matches. Try a different name or category.','没有匹配项，请更换关键词或分类。')} <button class="textlink" data-clear>${t('Clear filters','清除筛选')}</button></p>
  </section>`};
}

export function detail(ctx,item) {
  const {root,zh,url,t,items}=ctx;
  const parent=sectionOf(item.section);
  const parentName={design:t('Design','设计'),examples:t('Examples','示例'),components:t('Components','组件')}[parent];
  const siblings = items.filter(s=>s.section===item.section);
  const index=siblings.indexOf(item);
  const prev=siblings[(index-1+siblings.length)%siblings.length], next=siblings[(index+1)%siblings.length];
  const name=localized(item,'title',zh);
  const snippets=[['Rust',item.rust],['.oxi', item.oxi]].filter(([,code])=>code);
  const file=ctx.fileFor(item);
  const keys=localized(item,'keys',zh);
  const widgetGallery=galleryControls.has(item.id);
  const demo=widgetGallery?ctx.find('example-widget-gallery'):item;
  const label=widgetGallery?t('Try Widget Gallery','试用控件画廊'):t('Run live demo','在线运行');
  const localNote=item.command.includes('oxiview-ui-design')
    ? t(' Choose the matching page in the studio.','在设计工作台中选择对应页面。')
    : item.live==='luminous'
      ? t(' Use a checkout with the Luminous Precision example.','请使用含 Luminous Precision 示例的开发版源码。')
      : '';
  return {title:name,desc:localized(item,'description',zh),body:`<div class="wrap detail">
    <a class="textlink back" href="${url(parent+'/')}">${icon('back',16)} ${parentName}</a>
    <div class="detail-layout">
      <aside class="sidebar"><strong>${category(item.section,zh)}</strong>
        ${siblings.map(s=>`<a ${s===item?'aria-current="page"':''} href="${url(route(s))}">${title(s,zh)}</a>`).join('')}
      </aside>
      <article class="prose">
        <div class="meta">${esc(groupLabel(item,zh))}</div><h1>${title(item,zh)}</h1>
        <p class="lead">${description(item,zh)}</p>
        <div class="inline-actions">${launch(ctx,demo,label)}<a class="btn secondary" href="#source">${icon('code',16)}${t('View source','查看源码')}</a></div>
        <a class="detail-art" target="_blank" rel="noopener" href="${root}${item.image}" aria-label="${t('Open full resolution','打开原图')}"><img src="${root}${item.image}" alt="${title(item,zh)}"><span>${icon('expand',16)}</span></a>
        ${keys?`<p><b>${t('Keyboard','键盘操作')}</b> &nbsp;${esc(keys)}</p>`:''}
        ${snippets.length?`<h2 id="source">${item.section==='components'?t('Usage','用法'):t('Code excerpt','代码片段')}</h2>${codebox(ctx,snippets)}`:''}
        <h2 ${snippets.length?'':'id="source"'}>${t('Run locally','本地运行')}</h2>
        <p>${t('Run this command from the workspace root.','在仓库根目录运行下面的命令。')}${localNote}</p>
        ${codebox(ctx,[['Terminal',item.command]])}
        ${[file,item.oxiSource].filter(Boolean).map(path=>`<p class="source-path">${t('Source file','源文件')} <a href="${root}source/${path}.txt" target="_blank" rel="noopener">${esc(path)} ${icon('external',14)}</a></p>`).join('')}
        <nav class="prevnext"><a href="${url(route(prev))}">${icon('back',16)} ${title(prev,zh)}</a><a href="${url(route(next))}">${title(next,zh)} ${icon('arrow',16)}</a></nav>
      </article>
    </div>
  </div>`};
}
