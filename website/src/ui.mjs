// HTML is generated at build time. Only catalog data and local source text
// pass through the escaping helpers. Navigation works under a path prefix.
const paths = {
  search:'M17 17l4 4M18 10.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0Z',
  arrow:'M4 12h16m-6-6 6 6-6 6', back:'M20 12H4m6-6-6 6 6 6',
  next:'m9 6 6 6-6 6', external:'M5 19 19 5M7 5h12v12',
  close:'M5 5l14 14M5 19 19 5', plus:'M5 12h14M12 5v14',
  menu:'M3 6h18M3 12h18M3 18h18',
  play:'M6 4.8a1 1 0 0 1 1.54-.85l12 7.2a1 1 0 0 1 0 1.7l-12 7.2A1 1 0 0 1 6 19.2Z',
  copy:'M8 8h12v13H8z M15.5 5V3H3v12h2',
  check:'m4 12 5 5L20 6',
  sun:'M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0ZM12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.4 1.4m11.2 11.2L19 19M5 19l1.4-1.4M17.6 6.4 19 5',
  moon:'M20.8 14A9 9 0 0 1 10 3.2 9 9 0 1 0 20.8 14Z',
  lang:'M2 5h12M8 2v3m-4 4c1.5 3 4 5.4 7.4 7.1M12 5c-.8 5.8-4 10-9.5 13M12 21l5-12 5 12m-8-4.5h6',
  code:'m7 6-6 6 6 6m10-12 6 6-6 6m-4-15-4 18',
  term:'m4 6 6 6-6 6m8 0h8',
  layers:'M2 7l10-5 10 5-10 5ZM2 12l10 5 10-5M2 17l10 5 10-5',
  spark:'M10 3Q11 11 19 12 11 13 10 21 9 13 1 12 9 11 10 3ZM19 2v5m-2.5-2.5h5',
  grid:'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
  list:'M3 5h.1M3 12h.1M3 19h.1M8 5h13M8 12h13M8 19h13',
  book:'M12 6Q8 3 2 5v14q6-2 10 1 4-3 10-1V5Q16 3 12 6Zm0 0v14',
  star:'m12 2 3.1 6.35L22 9.4l-5 4.85 1.15 6.87L12 17.9l-6.15 3.22L7 14.25 2 9.4l6.9-1.05Z',
  expand:'M3 9V3h6m6 0h6v6m0 6v6h-6M3 15v6h6',
  pulse:'M2 12h5l3-9 4 18 3-9h5',
  cube:'M12 2 3 7v10l9 5 9-5V7L12 2Zm0 10L3 7m9 5 9-5m-9 5v10',
  command:'M9 9H6a3 3 0 1 1 3-3v12a3 3 0 1 1-3-3h12a3 3 0 1 1-3 3V6a3 3 0 1 1 3 3Z',
  bolt:'M13 2 3 14h8l-1 8 11-13h-9Z',
  cross:'M4 12h16M12 4v16',
  target:'M22 12H15M9 12H2M12 2v7m0 6v7M19 12a7 7 0 1 1-14 0 7 7 0 0 1 14 0Z',
  lock:'M5 10h14v11H5ZM8 10V7a4 4 0 0 1 8 0v3',
  branches:'M6 8v8m12-8v1q0 3-3 3h-5q-4 0-4 4M9 5a3 3 0 1 1-6 0 3 3 0 1 1 6 0M21 5a3 3 0 1 1-6 0 3 3 0 1 1 6 0M9 19a3 3 0 1 1-6 0 3 3 0 1 1 6 0',
};
const filled = {
  github:'M12 .7a11.6 11.6 0 0 0-3.67 22.6c.58.11.79-.25.79-.56v-2.15c-3.23.7-3.9-1.37-3.9-1.37-.53-1.35-1.29-1.71-1.29-1.71-1.05-.72.08-.71.08-.71 1.16.08 1.78 1.2 1.78 1.2 1.04 1.77 2.72 1.26 3.38.96.1-.75.4-1.26.73-1.55-2.58-.29-5.29-1.29-5.29-5.74 0-1.27.45-2.31 1.2-3.13-.12-.29-.52-1.47.11-3.08 0 0 .98-.31 3.19 1.2a11.2 11.2 0 0 1 5.81 0c2.22-1.51 3.2-1.2 3.2-1.2.63 1.61.23 2.79.11 3.08.74.82 1.19 1.86 1.19 3.13 0 4.46-2.72 5.44-5.3 5.73.42.36.79 1.06.79 2.15v3.19c0 .31.21.67.8.56A11.6 11.6 0 0 0 12 .7Z',
  x:'M18.8 2H22l-7.2 8.24L23.26 22h-6.63l-5.2-7.18L5.15 22H1.92l8-9.15L1.8 2h6.8l4.7 6.32ZM17.7 20h1.8L7.63 3.91H5.68Z',
};
export const symbols = {...paths,...filled};
export function icon(name, size=18) {
  if (!filled[name] && !paths[name]) throw Error('Unknown icon '+name);
  return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="${filled[name]?'currentColor':'none'}" ${filled[name]?'':'stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"'}><path d="${filled[name] || paths[name]}"/></svg>`;
}
export const esc = value => String(value).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;');
export const localized = (item,field,zh) => zh && item[field+'Zh'] || item[field] || '';
export const groups = {
  luminous:['Luminous','光学与动效'], components:['Controls','基础控件'], design:['Design','设计'],
  examples:['Applications','应用示例'], '2d':['2D Lab','2D 实验室'], '3d':['3D & Media','3D 与媒体'],
  devtools:['Developer tools','开发工具'], patterns:['Patterns','交互模式']
};
export const category=(s,zh)=>groups[s][zh?1:0];
export const sectionOf = s => ['components','luminous'].includes(s)?'components':s==='design'?'design':'examples';
export const route = item => sectionOf(item.section)+'/'+item.id+'/';
export function github(ctx) {
  const {repo,t}=ctx;
  return `<a class="gitlink" href="https://github.com/${repo.slug}" aria-label="GitHub · ${t('Star oxiview','为 oxiview 加星')}" target="_blank" rel="noopener noreferrer">${icon('github',18)}<span class="star">${icon('star',14)}<span data-stars title="GitHub · ${repo.checked}">${repo.stars}</span></span></a>`;
}

export function highlight(code) {
  return String(code).split(/(\/\/[^\n]*|"(?:[^"\\]|\\.)*"|\b(?:use|fn|pub|move|let|enum|type|mut|match|return|for|in|if|else|impl|true|false|mod|struct|async|await|self|const|ref|as|where|static|trait)\b|\b[A-Z][\w]+|\b\d[\d._]*|[a-z_]+\s*(?=\())/g)
    .map((word,i)=>i%2===0?esc(word):`<span class="syn-${word.startsWith('//')?'comment':word.startsWith('"')?'string':/^[A-Z0-9]/.test(word)?'type':'keyword'}">${esc(word)}</span>`).join('');
}
export function codebox(ctx, snippets) {
  const {t}=ctx;
  const tabs=snippets.length>1;
  return `<div class="codebox">
    <div class="codehead">${snippets.map(([name],i)=>tabs?`<button class="code-tab" aria-pressed="${!i}" data-index="${i}">${esc(name)}</button>`:`<span>${esc(name)}</span>`).join('')}
    <button class="copy" data-copy aria-label="${t('Copy code','复制代码')}">${icon('copy',15)}<span>${t('Copy','复制')}</span></button></div>
    ${snippets.map(([name,code],i)=>`<pre tabindex="0" aria-label="${esc(name)}" ${i?'hidden':''}><code>${name==='Rust'||name==='.oxi'?highlight(code):esc(code)}</code></pre>`).join('')}
  </div>`;
}

export function liveURL(ctx, item) {
  const query=new URLSearchParams();
  if(item.section==='luminous') query.set('case',item.id);
  if(ctx.zh) query.set('lang','zh');
  return ctx.root+'demos/'+item.live+'/'+(query.size?'?'+query:'');
}
export function launch(ctx, item, title, className='btn primary') {
  if(!ctx.live || !item?.live) return '';
  return `<a class="${className}" data-live="${item.live}" data-preview="${ctx.root}${item.image}" data-page="${ctx.url(route(item))}" data-title="${esc(localized(item,'title',ctx.zh))}" href="${liveURL(ctx,item)}">${icon('play',16)}${title}</a>`;
}
