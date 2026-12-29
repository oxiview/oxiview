import {installGlow} from './glow.js';
import {capable, standby, validDemo} from './capability.js';
// Enhance plain links in place. None of the demos or case code runs on page load.
const $ = (selector,scope=document)=>scope.querySelector(selector);
const $$ = (selector,scope=document)=>Array.from(scope.querySelectorAll(selector));
const html=document.documentElement;
const zh=html.lang.startsWith('zh');
const t=(en,cn)=>zh?cn:en;
const root=new URL(html.dataset.root,location.href);
let timer;
function notify(message) {
  clearTimeout(timer);
  $('.notice').textContent=message;
  timer=setTimeout(()=>$('.notice').textContent='',2100);
}

function read(key) {
  try {return localStorage.getItem('oxi-'+key)} catch{return null}
}
function store(key,value) {
  try {localStorage.setItem('oxi-'+key,value)} catch{/* Private browsing. */}
}

async function stars(){
  const slug=html.dataset.repo;
  const paint=({count,time})=>{
    if(!Number.isSafeInteger(count)||count<0||!Number.isFinite(time))return false;
    for (const span of $$('[data-stars]')){
      span.textContent=count.toLocaleString(zh?'zh-CN':'en-US');
      span.title='GitHub stars · '+new Date(time).toLocaleString();
      span.closest('a').setAttribute('aria-label',`GitHub · ${count} stars`);
    }
    return true;
  };
  const key='stars-'+slug;
  try {
    const cached=JSON.parse(read(key));
    if(cached && paint(cached) && Date.now()-cached.time<900000)return;
  }catch{/* An old cache entry can be replaced below. */}
  try{
    const res=await fetch('https://api.github.com/repos/'+slug,{credentials:'omit',referrerPolicy:'no-referrer',signal:AbortSignal.timeout(4500)});
    if(!res.ok)return;
    const {stargazers_count}=await res.json();
    const fresh={count:stargazers_count,time:Date.now()};
    if(paint(fresh))store(key,JSON.stringify(fresh));
  }catch{/* Leave the timestamped last known count in place. */}
}
stars();
installGlow();

const menu=$('#open-nav');
function setMenu(open){
  menu.setAttribute('aria-expanded',String(open));
  $('#nav').classList.toggle('open',open);
}
menu.onclick=()=>setMenu(!$('#nav').classList.contains('open'));
document.addEventListener('click',e=>{if(!e.target.closest('#nav,#open-nav,.website-surface'))setMenu(false)});
const updateTheme=()=>{
  const light=html.dataset.theme==='light';
  $('meta[name=theme-color]').content=light?'#f8f9fc':'#090a0e';
  for(const a of $$('[data-live=luminous]')){
    const url=new URL(a.href);
    if(light)url.searchParams.set('theme','light');
    else url.searchParams.delete('theme');
    a.href=url.href;
  }
};
$('#theme').onclick=()=>{
  html.dataset.theme=html.dataset.theme==='dark'?'light':'dark';
  store('theme',html.dataset.theme);
  updateTheme();
};
updateTheme();
$('#language').addEventListener('click',e=>{
  const dest=new URL(e.currentTarget.href);
  dest.search=location.search;
  dest.hash=location.hash;
  e.currentTarget.href=dest.href;
});
if(!/Mac|iPad|iPhone/.test(navigator.platform))$('[data-shortcut]').textContent='Ctrl K';

async function copy(value) {
  try{
    await navigator.clipboard.writeText(value);
    notify(t('Copied to clipboard','已复制到剪贴板'));
  }catch{
    // Keep the source available on insecure origins or when the user denied access.
    window.prompt(t('Select and copy','请选择并复制'),value);
  }
}
const norm=s=>s.toLowerCase().trim().replace(/[-_]+/g,' ').replace(/\s+/g,' ');
function bindPage(){
for(const el of $$('[data-clip],.swatch,[data-copy]')) el.onclick=()=>{
  const code=el.closest('.codebox')?.querySelector('pre:not([hidden]) code');
  copy(el.dataset.clip||el.dataset[html.dataset.theme]||code.textContent);
};
for(const btn of $$('.code-tab'))btn.onclick=()=>{
  const parent=btn.closest('.codebox');
  for(const tab of $$('.code-tab',parent))tab.setAttribute('aria-pressed',String(btn===tab));
  $$('pre',parent).forEach((pre,i)=>pre.hidden=i!==Number(btn.dataset.index));
};
function syncSystem(){
  const active=location.hash==='#luminous'?'luminous':'linear';
  for(const btn of $$('[data-system]'))btn.setAttribute('aria-pressed',String(btn.dataset.system===active));
  for(const panel of $$('[data-palette]'))panel.hidden=panel.dataset.palette!==active;
}
if($('[data-system]')){
  for(const btn of $$('[data-system]'))btn.onclick=()=>{
    history.replaceState(history.state,'','#'+btn.dataset.system);
    syncSystem();
  };
  pageCleanup.signal.addEventListener('abort',()=>removeEventListener('hashchange',syncSystem));
  addEventListener('hashchange',syncSystem);
  syncSystem();
}


const filter=$('[data-filter-text]');
if(filter){
  const tabs=$$('[data-filter]');
  const query=new URLSearchParams(location.search);
  let section=tabs.find(b=>b.dataset.filter===query.get('category'))?.dataset.filter||'all';
  filter.value=query.get('q')||'';
  const apply=()=>{
    const words=norm(filter.value).split(' ');
    let count=0;
    for(const card of $$('[data-group]')){
      card.hidden=!(section==='all'||card.dataset.group===section)||!words.every(s=>norm(card.dataset.words).includes(s));
      if(!card.hidden)count++;
    }
    $('.empty').hidden=count>0;
    for(const tab of tabs)tab.setAttribute('aria-pressed',String(tab.dataset.filter===section));
    const url=new URL(location.href);
    for(const [k,v] of [['q',filter.value],['category',section==='all'?'':section]]){
      if(v)url.searchParams.set(k,v);else url.searchParams.delete(k);
    }
    history.replaceState(history.state,'',url);
  };
  filter.oninput=apply;
  for(const tab of tabs)tab.onclick=()=>{section=tab.dataset.filter;apply()};
  $('[data-clear]').onclick=()=>{section='all';filter.value='';apply();filter.focus()};
  apply();
}

}
let pageCleanup=new AbortController();
bindPage();
let mountedPath=location.pathname;
addEventListener('popstate',()=>{
  if(!html.dataset.render && (location.pathname!==mountedPath ||
    new URLSearchParams(location.search).get('render')==='webgpu'))location.reload();
});
addEventListener('oxi-route',()=>{
  mountedPath=location.pathname;
  art.disconnect();
  pageCleanup.abort();
  pageCleanup=new AbortController();
  bindPage();
  updateTheme();
  setMenu(false);
  bindDemos();
  for(const visual of $$('.diagram,.beam-pill'))art.observe(visual);
});

const finder=$('#finder'), query=$('#query'),list=$('#results');
const compactSearch=matchMedia('(max-width: 430px)');
const searchHint=query.placeholder;
function fitSearchHint(){
  query.placeholder=compactSearch.matches?t('Search oxiview…','搜索 oxiview…'):searchHint;
}
compactSearch.addEventListener('change',fitSearchHint);
fitSearchHint();
let entries=[],active=0;
const finderIcons=$('#finder-icons').content;

// OpticalCommandPalette uses the subtle CometBorderTrail profile. SVG path
// lengths keep the tip moving at a constant rate around all four corners.
function selectionTrail(){
  const ns='http://www.w3.org/2000/svg';
  const svg=document.createElementNS(ns,'svg');
  svg.setAttribute('aria-hidden','true');
  svg.classList.add('finder-trail');
  function band(start,end,weight,color,opacity){
    const rect=document.createElementNS(ns,'rect');
    rect.setAttribute('width','100%');
    rect.setAttribute('height','100%');
    rect.setAttribute('rx','7.25');
    rect.setAttribute('pathLength','1000');
    rect.setAttribute('stroke-width',weight);
    rect.setAttribute('stroke-dasharray',(end-start)+' '+(1000-end+start));
    rect.style.setProperty('--start',-start+'px');
    rect.style.stroke='var(--'+color+')';
    rect.style.opacity=String(opacity);
    svg.append(rect);
  }
  for(const [w,a] of [[10,.025],[6,.05],[3,.10]])band(-32,6,w,'wake',a);
  for(let i=0;i<16;i++){
    const u=i/16, v=(i+1)/16;
    const start=-175*(1-u)**2, end=-175*(1-v)**2;
    band(start,end+.5,1.45,start< -70?'tail':start< -4?'wake':'peak',v**2);
  }
  band(0,2.5,1.45,'peak',1);
  band(2.5,5.5,1.45,'wake',.38);
  return svg;
}
const trail=selectionTrail();

function select(index,scroll=true) {
  const links=$$('a',list);
  if(!links.length){query.removeAttribute('aria-activedescendant');return}
  active=(index+links.length)%links.length;
  const current=links[active];
  const old=$('[aria-selected=true]',list);
  if(old!==current){
    old?.setAttribute('aria-selected','false');
    current.setAttribute('aria-selected','true');
    // Retain the orbital clock through keyboard and pointer selection changes.
    const phase=html.dataset.render?0:trail.getAnimations({subtree:true})[0]?.currentTime||0;
    current.append(trail);
    if(phase)for(const animation of trail.getAnimations({subtree:true}))animation.currentTime=phase;
  }
  query.setAttribute('aria-activedescendant',current.id);
  if(scroll&&!html.dataset.render){
    if(!active)list.scrollTop=0;
    else current.scrollIntoView({block:'nearest'});
  }
}
function finderIcon(entry){
  const route=entry.href.replace(/^zh\//,'');
  const sections={'':'layers','docs/':'book','components/':'grid','examples/':'play','design/':'spark'};
  if(Object.hasOwn(sections,route))return sections[route];
  if(route.startsWith('examples/'))return 'term';
  if(/telemetry|oscilloscope|signal/.test(route))return 'pulse';
  if(/Luminous|光学/.test(entry.group))return 'spark';
  return route.startsWith('components/')?'cube':'code';
}
function search(){
  const term=norm(query.value);
  const matches=entries.filter(e=>{
    const text=norm([e.name,e.group,e.keywords].join(' '));
    return term.split(' ').every(s=>text.includes(s));
  });
  if(term)matches.sort((a,b)=>Number(norm(b.name).startsWith(term))-Number(norm(a.name).startsWith(term)));
  const fragment=document.createDocumentFragment();
  let prev='';
  matches.forEach((entry,i)=>{
    const link=document.createElement('a'), name=document.createElement('span'), hint=document.createElement('small');
    link.id='hit-'+i;
    link.href=new URL(entry.href,root).href;
    link.role='option'; link.tabIndex=-1;
    link.setAttribute('aria-selected','false');
    link.setAttribute('aria-label',entry.name+' · '+entry.group);
    if(prev!==entry.group){
      const heading=document.createElement('div');
      heading.className='finder-group';
      heading.setAttribute('role','presentation');
      heading.textContent=entry.group;
      link.dataset.heading=entry.group;
      fragment.append(heading);
      prev=entry.group;
    }
    link.dataset.icon=finderIcon(entry);
    const glyph=$('[data-glyph="'+link.dataset.icon+'"]',finderIcons).cloneNode(true);
    name.className='finder-label';name.textContent=entry.name;
    hint.textContent='Enter';
    hint.setAttribute('aria-hidden','true');
    link.append(glyph,name,hint);
    link.onpointermove=()=>{if(active!==i)select(i,false)};
    fragment.append(link);
  });
  list.replaceChildren(fragment);
  if(!matches.length){
    const empty=document.createElement('p');
    empty.className='empty'; empty.textContent=t('No results. Try “glass” or “button”.','没有结果。试试“玻璃”或“按钮”。');
    list.append(empty);
  }
  select(0);
}
async function openSearch(){
  setMenu(false);if(html.dataset.render)finder.show();else finder.showModal();query.value='';query.focus({preventScroll:true});
  if(!entries.length) {
    list.textContent=t('Loading…','加载中…');
    try {
      const res=await fetch(new URL((zh?'zh/':'')+'search.json',root));
      if(!res.ok)throw Error();
      entries=await res.json();
    }catch{list.textContent=t('Search unavailable. Try again later.','搜索暂时不可用，请稍后重试。');return}
  }
  search();
}
for(const button of $$('[data-search]'))button.onclick=openSearch;
query.oninput=search;
document.addEventListener('keydown',e=>{
  if(e.isComposing)return;
  if(finder.open&&e.key==='Escape'){
    e.preventDefault();
    finder.close();
    return;
  }
  if(finder.open && ['ArrowDown','ArrowUp','Enter'].includes(e.key)&&e.target===query){
    e.preventDefault();
    if(e.key==='Enter')$('a[aria-selected=true]',list)?.click();
    else select(active+(e.key==='ArrowDown'?1:-1));
  }
  if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='k'&&!viewer.open){
    e.preventDefault();if(finder.open)finder.close();else openSearch();
  }
  if(e.key==='Escape')setMenu(false);
});

const viewer=$('#viewer'),stage=$('#stage');
for(const btn of $$('[data-close]'))btn.onclick=()=>btn.closest('dialog').close();
for(const dialog of $$('dialog'))dialog.addEventListener('click',e=>{
  if(e.target!==dialog)return;
  const rect=dialog.getBoundingClientRect();
  if(e.clientX<rect.left||e.clientX>rect.right||e.clientY<rect.top||e.clientY>rect.bottom)dialog.close();
});
function sizeFrame(){
  const frame=$('iframe',stage);
  if(!frame)return;
  const width=stage.clientWidth;
  const height=stage.clientHeight;
  const minWidth=Number(frame.dataset.min);
  const full=stage.classList.contains('full-size');
  $('#zoom').hidden=width>=minWidth;
  $('#zoom').textContent=full?t('Fit','适应'):'100%';
  const scale=full?1:Math.min(1,width/minWidth);
  frame.style.width=Math.max(width,minWidth)+'px';
  frame.style.height=height/scale+'px';
  frame.style.transform='scale('+scale+')';
}
$('#zoom').onclick=()=>{
  stage.classList.toggle('full-size');
  stage.scrollLeft=0;
  sizeFrame();
};
new ResizeObserver(sizeFrame).observe(stage);
function showPreview(link){
  const panel=document.createElement('div');
  panel.className='demo-fallback';
  const img=document.createElement('img');
  img.src=link.dataset.preview;
  img.alt=link.dataset.title;
  const note=document.createElement('p');
  note.textContent=t('This is a screenshot. To run the demo, open this site in a WebGPU-enabled browser over HTTPS or localhost.','当前为静态预览。要运行示例，请使用支持 WebGPU 的浏览器，通过 HTTPS 或 localhost 访问。');
  const details=document.createElement('a');
  details.className='btn secondary';
  details.href=link.dataset.page+'#source';
  details.textContent=t('View code and run locally','查看源码和本地运行方式');
  details.onclick=()=>viewer.close();
  panel.append(img,note,details);
  stage.replaceChildren(panel);
  $('#zoom').hidden=true;
}
let ticket=0, cancelLaunch=()=>{};
async function openDemo(link){
  const current=String(++ticket);
  const valid=()=>viewer.open && String(ticket)===current;
  const fail=()=>{if(valid()){cancelLaunch();showPreview(link)}};
  const lifetime=new AbortController();
  const timeout=standby(fail);
  cancelLaunch=()=>{timeout();lifetime.abort()};
  $('#demo-name').textContent=link.dataset.title;
  $('#pop').href=link.href;
  if(html.dataset.render)viewer.show();else viewer.showModal();
  if(!await capable(globalThis,link.dataset.live==='luminous')){fail();return}
  if(!valid()||lifetime.signal.aborted)return;
  const frame=document.createElement('iframe');
  const id=new URL(link.href).searchParams.get('case');
  frame.title=link.dataset.title;
  frame.dataset.min=link.dataset.live==='widgets'?360:/^gallery-|clear-glass/.test(id)?1120:860;
  const url=new URL(link.href);
  url.searchParams.set('ticket',current);
  addEventListener('message',e=>{
    if(!valid()||!validDemo(e,frame,current,location.origin))return;
    if(e.data.status==='ready')timeout();
    if(e.data.status==='failed'||e.data.status==='disposed')fail();
  },{signal:lifetime.signal});
  frame.src=url.href;
  stage.replaceChildren(frame);
  sizeFrame();
  frame.addEventListener('load',()=>{
    const doc=frame.contentDocument;
    if(!doc)return;
    // Preserve Escape for the demo's own editor and command palette.
    doc.addEventListener('keydown',e=>{
      if(e.key==='Escape'&&e.shiftKey&&!e.isComposing)viewer.close();
    });
  });
}
function bindDemos(){
for(const link of $$('[data-live]'))link.addEventListener('click',e=>{
  if(e.ctrlKey||e.shiftKey||e.metaKey||e.altKey)return;
  e.preventDefault();openDemo(link);
},{signal:pageCleanup.signal});
}
bindDemos();
viewer.addEventListener('close',()=>{
  ticket++;cancelLaunch();
  stage.replaceChildren();
  stage.classList.remove('full-size');
  $('#zoom').hidden=true;
});
window.addEventListener('pagehide',()=>{for(const dialog of $$('dialog[open]'))dialog.close()});


// Keep decorative movement off the rendering path while a demo is on screen.
const art = new IntersectionObserver(entries=>{
  for(const entry of entries)entry.target.classList.toggle('offscreen',!entry.isIntersecting);
});
for(const visual of $$('.diagram,.beam-pill'))art.observe(visual);

document.addEventListener('oxi-notice',e=>notify(e.detail));
if($('#mode')) import('./mode.js').catch(()=>notify(t('WebGPU unavailable.','WebGPU 暂不可用。')));
