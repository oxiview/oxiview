// Hydrate one document at a time. A navigation reuses the loaded renderer,
// not the previous app's route listeners, images or input state.
const site=new URL(document.documentElement.dataset.root,location.href);
const chinese=document.documentElement.lang==='zh-CN';
const base=new URL(chinese?'zh/':'',site);

function modeURL(url){
  url.searchParams.set('render','webgpu');
  return url;
}

// Transfer a semantic section and the local offset when layouts differ.
// Browser geometry is read only while Web owns the visible document.
export function mark(s,web){
  if(window.scrollY<100)return null;
  let best;
  for(const el of document.querySelectorAll('main :is(h2[id],.tile:not([hidden]),.code-tab,.inline-actions a,.spotlight a,.design-banner a)')){
    const key=el.id||el.dataset.oxiId;
    const target=s.frame.anchors[key];
    if(!Number.isFinite(target))continue;
    const y=web?el.getBoundingClientRect().top:target-s.state.scroll;
    if(!best||Math.abs(y-98)<Math.abs(best.y-98))best={el,key,y};
  }
  return best;
}
export function restore(s,spot,gpu){
  let y=s.state.scroll;
  if(spot?.el.isConnected){
    const top=gpu?s.frame.anchors[spot.key]:spot.el.getBoundingClientRect().top+scrollY;
    y=top-spot.y;
  }
  window.scrollTo({top:Math.max(0,y),behavior:'instant'});
  if(gpu)s.state.scroll=window.scrollY;
}

export function restoreImages(){
  for(const img of document.querySelectorAll('img[data-original]')){
    if(img.dataset.candidates)img.srcset=img.dataset.candidates;
    img.src=img.dataset.original;
    delete img.dataset.original;
    delete img.dataset.candidates;
  }
}

function absolute(container,url,defer=false){
  for(const link of container.querySelectorAll('[href]')){
    const href=link.getAttribute('href');
    if(!href.startsWith('#'))link.setAttribute('href',new URL(href,url));
  }
  for(const img of container.querySelectorAll('img[src]')){
    const src=new URL(img.getAttribute('src'),url).href;
    const candidates=img.getAttribute('srcset')?.split(',').map(option=>{
      const [path,density]=option.trim().split(/\s+/);
      return new URL(path,url).href+' '+density;
    }).join(', ');
    if(defer){
      img.dataset.original=src;
      if(candidates)img.dataset.candidates=candidates;
      img.removeAttribute('srcset');
      img.removeAttribute('src');
    }else{
      if(candidates)img.srcset=candidates;
      img.src=src;
    }
  }
  for(const link of container.querySelectorAll('[data-live]')){
    for(const key of ['preview','page'])link.dataset[key]=new URL(link.dataset[key],url).href;
  }
}

function install(html,url){
  // A template is inert. Only transfer the known semantic content from a
  // same-origin page. No route scripts, style sheets or launchers are executed.
  const template=document.createElement('template');
  template.innerHTML=html;
  const next=template.content;
  const main=next.querySelector('main');
  if(!main||!next.querySelector('.mast')||main.querySelector('script,iframe,style'))throw Error('Invalid route');
  absolute(main,url,true);
  document.title=next.querySelector('title').textContent;
  for(const sel of ['meta[name=description]','meta[property="og:title"]','meta[property="og:description"]']){
    document.querySelector(sel).content=next.querySelector(sel).content;
  }
  for(const link of document.querySelectorAll('head [hreflang]')){
    const peer=next.querySelector('[hreflang="'+link.hreflang+'"]');
    link.href=new URL(peer.getAttribute('href'),url);
  }
  document.querySelector('link[rel=canonical]').href=new URL(url.pathname,site);
  const lang=next.querySelector('#language');
  document.querySelector('#language').href=new URL(lang.getAttribute('href'),url);
  document.documentElement.dataset.root=new URL(site).pathname;
  const active=next.querySelector('#nav [aria-current]')?.textContent;
  for(const tab of document.querySelectorAll('.mast nav a,.foot nav a')){
    if(tab.textContent===active)tab.setAttribute('aria-current','page');
    else tab.removeAttribute('aria-current');
  }
  const content=document.querySelector('main');
  content.className=main.className;
  content.replaceChildren(...main.childNodes);
  dispatchEvent(new Event('oxi-route'));
}

export function navigation(s,signal) {
  let pending;
  let current=new URL(location.href);
  const previous=history.scrollRestoration;
  history.scrollRestoration='manual';
  for(const container of document.querySelectorAll('header,footer,main'))absolute(container,current);

  function scroll(y){
    const top=Math.max(0,Math.min(y,s.frame.height-innerHeight));
    window.scrollTo(0,top);
    s.state.scroll=top;
    s.invalidate();
  }
  function position(){
    return {y:scrollY,pan:s.state.pan,code:[...document.querySelectorAll('.code-tab[aria-pressed=true]')].map(b=>b.dataset.index)};
  }
  let saved;
  s.save=()=>{
    if(saved||pending||signal.aborted)return;
    saved=setTimeout(()=>{
      saved=null;
      if(!pending&&!signal.aborted)history.replaceState({...history.state,oxi:position()},'',location.href);
    },120);
  };
  async function go(raw,replace=false,restore=null){
    const url=modeURL(new URL(raw,location.href));
    if(url.origin!==site.origin || !url.pathname.startsWith(base.pathname) ||
        (!chinese&&url.pathname.startsWith(site.pathname+'zh/')) ||
        !url.pathname.endsWith('/'))throw Error('Use document navigation for this address');
    pending?.abort();
    const request=new AbortController();
    pending=request;
    const stale=()=>request.signal.aborted||signal.aborted;
    const same=url.pathname===current.pathname&&url.search===location.search;
    const finder=document.getElementById('finder');
    if(finder.open)finder.close();
    const modal=document.getElementById('viewer');
    if(modal.open)modal.close();
    let body;
    if(!same||restore){
      const canonical=new URL(url.pathname,site);
      const response=await fetch(canonical,{signal:request.signal,credentials:'same-origin'});
      if(!response.ok || response.redirected)throw Error('Route could not be loaded');
      body=await response.text();
    }
    if(stale())return;
    if(url.pathname!==current.pathname){
      for(const el of document.querySelectorAll('head [rel=stylesheet],head [rel=preload],head [rel=icon]')){
        if(el.getAttribute('href')!==el.href)el.href=new URL(el.getAttribute('href'),current).href;
      }
    }
    if(!replace){
      history.replaceState({...history.state,oxi:position()},'',location.href);
      history.pushState({},'',url);
      if(location.href!==url.href)throw Error('History entry was declined');
    }
    current=url;
    if(body)install(body,url);
    s.state.pan=restore?.pan||{};
    s.state.hot='';
    s.state.focus='';
    const focus=document.getElementById(url.hash.slice(1))||document.querySelector('main');
    if(!focus.matches('a,button,input'))focus.tabIndex=-1;
    focus.focus({preventScroll:true});
    if(restore?.code){
      document.querySelectorAll('.codebox:has(.code-tab)').forEach((box,i)=>
        box.querySelectorAll('.code-tab')[restore.code[i]]?.click());
    }
    const before=s.app.stats.submissions;
    s.refresh();
    s.invalidate();
    const start=performance.now();
    while(!stale()&&s.app.stats.submissions<=before){
      if(performance.now()-start>10000)throw Error('Navigation did not submit');
      await new Promise(requestAnimationFrame);
    }
    if(stale())return;
    const anchor=s.frame.anchors[url.hash.slice(1)];
    scroll(restore?.y??(Number.isFinite(anchor)?anchor-96:0));
    pending=null;
    s.save();
    return url.pathname.slice(base.pathname.length);
  }
  function recover(e){
    if(!signal.aborted&&e.name!=='AbortError'){
      console.warn('Route recovery',e);
      s.exit();
      location.reload();
    }
  }
  document.addEventListener('click',e=>{
    if(!s.active||e.defaultPrevented||e.metaKey||e.ctrlKey||e.shiftKey||e.altKey)return;
    const el=e.target.closest('a');
    if(!el||el.target||el.hasAttribute('data-live')||el.download)return;
    const url=new URL(el.href);
    if(url.origin!==site.origin || !url.pathname.startsWith(site.pathname)|| !url.pathname.endsWith('/'))return;
    if(el.id==='language'){el.href=modeURL(url);return}
    e.preventDefault();
    go(url).catch(error=>{
      if(!signal.aborted&&error.name!=='AbortError'){s.exit();url.searchParams.delete('render');location.assign(url)}
    });
  },{signal});
  addEventListener('popstate',e=>{
    if(!s.active)return;
    if(!new URL(location.href).searchParams.has('render')){s.exit(false);location.reload();return}
    go(location.href,true,e.state?.oxi||{}).catch(recover);
  },{signal});
  if(['127.0.0.1','localhost'].includes(location.hostname)){
    window.oxiNavigate=path=>go(new URL(path,base));
  }
  signal.addEventListener('abort',()=>{
    pending?.abort();
    clearTimeout(saved);
    history.scrollRestoration=previous;
    delete window.oxiNavigate;
  },{once:true});
}
