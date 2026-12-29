// Browser lifecycle and OS services. All drawing and hit testing run in oxiview.
import {capable,standby} from './capability.js';
import {loadSite} from './loader.js';
import {ImagePool} from './images.js';
import {project} from './projection.js';
import {interaction} from './interaction.js';
import {navigation,mark,restore,restoreImages} from './navigation.js';

const html=document.documentElement;
const zh=html.lang==='zh-CN';
const origin=new URL(html.dataset.root,location.href);
const button=document.querySelector('#mode');
const viewer=document.querySelector('#viewer');
const query=new URLSearchParams(location.search);
const fixedTime=['localhost','127.0.0.1'].includes(location.hostname)&&query.has('time')?
  Number(query.get('time')):undefined;
let sequence=0,attempt,composing=false;
addEventListener('compositionstart',()=>composing=true);
addEventListener('compositionend',()=>composing=false);

function remember(enabled){
  const url=new URL(location.href);
  if(enabled)url.searchParams.set('render','webgpu');
  else url.searchParams.delete('render');
  history.replaceState(history.state,'',url);
}
function stop(update=true){
  const request=attempt;
  const anchor=request?.active?mark(request,false):null;
  attempt=null;
  if(request){
    request.active=false;
    request.cancel();
    request.lifetime.abort();
    request.canvas?.remove();
    request.extent?.remove();
    if(viewer.open)viewer.close();
  }
  if(request?.readyAt)restoreImages();
  delete html.dataset.render;
  button.removeAttribute('aria-busy');
  button.setAttribute('aria-pressed','false');
  button.setAttribute('aria-label',zh?'切换到 WebGPU':'Switch to WebGPU');
  if(update)remember(false);
  if(request?.readyAt){
    if(document.activeElement===document.body)button.focus({preventScroll:true});
    restore(request,anchor,false);
    const finder=document.getElementById('finder');
    if(finder.open&&!finder.matches(':modal')){
      finder.close();
      finder.showModal();
      document.getElementById('query').focus({preventScroll:true});
    }
  }
}
function status(message){
  document.dispatchEvent(new CustomEvent('oxi-notice',{detail:message}));
}
function output(s,ready){
  if(s!==attempt)return;
  const result=s.app.snapshot();
  s.frame=result;
  const images=JSON.stringify(result.images);
  if(images!==s.requested){
    s.requested=images;
    s.pool.update(result.images);
  }
  if(!s.active){
    const stats=s.pool.stats();
    if(!ready || stats.inFlight || s.dirty || composing){
      if(composing)s.retryWhenComposed=true;
      return;
    }
    if(s.app.device().pendingValidation){
      setTimeout(()=>output(s,true),5);
      return;
    }
    // Reconcile any input or change of route while the first frame was loading.
    if(s.reconcile()){s.invalidate();return}
    const spot=mark(s,true);
    s.cancel();
    s.active=true;
    s.readyAt=performance.now();
    s.state.active=true;
    s.loader.begin(3);
    s.extent=document.createElement('div');
    s.extent.id='gpu-extent';
    s.extent.ariaHidden='true';
    s.extent.style.height=result.height+'px';
    document.body.append(s.extent);
    html.dataset.render='webgpu';
    button.removeAttribute('aria-busy');
    remember(true);
    const finder=document.getElementById('finder');
    if(finder.matches(':modal')){
      finder.close();
      finder.show();
      document.getElementById('query').focus({preventScroll:true});
    }
    navigation(s,s.signal);
    button.setAttribute('aria-pressed','true');
    button.setAttribute('aria-label',zh?'切换到 Web':'Switch to Web');
    const anchor=result.anchors[location.hash.slice(1)];
    if(Number.isFinite(anchor)&&!s.state.scroll)s.state.scroll=Math.max(0,anchor-96);
    restore(s,spot,true);
    s.invalidate();
  }
  if(s.extent.style.height!==result.height+'px')s.extent.style.height=result.height+'px';
  if(s.reveal&&s.state.focus===s.reveal){
    s.reveal=null;
    if(result.reveal){
      const [id,value]=result.reveal;
      s.state.pan[id]=value;
      s.invalidate();
    }
  }
  if(s.state.search){
    const row=s.state.search.results.findIndex(r=>r.active);
    const area=result.scrollers.find(([,key])=>key==='finder');
    const top=result.anchors[s.state.search.results[row]?.action];
    if(area&&row>=0&&row!==s.selection&&Number.isFinite(top)){
      s.selection=row;
      const prev=s.state.pan.finder||0;
      const y=top-result.scroll-area[0].y+prev-8;
      const next=row===0?0:Math.max(0,Math.min(area[2],Math.max(y+38+16-area[0].h,Math.min(y,prev))));
      if(next!==prev){s.state.pan.finder=next;s.invalidate()}
    }
  }
  if(!s.state.search)s.selection=null;
  if(result.animate&&!viewer.open)s.redraw();
}

async function mount(s,api,attach,faces,fail){
  const {canvas,signal,state}=s;
  const current=()=>attempt===s&&!signal.aborted;
  s.redraw=()=>{if(current())s.app?.send({kind:'redraw'})};
  s.motion=()=>{
    if(!s.active||!current()||s.dirty)return;
    try{s.wasm.motion(state.scroll,state.hot||'',state.hover||0,...(state.pointer||[-1,-1]));s.redraw()}catch(error){fail(error)}
  };
  s.invalidate=()=>{
    if(s.dirty||!current())return;
    s.dirty=true;
    queueMicrotask(()=>{
      if(!current())return;
      s.dirty=false;
      try{s.wasm.update(JSON.stringify(state));s.redraw()}catch(error){fail(error)}
    });
  };
  s.app=await attach(canvas,async(id,valid)=>{
    s.wasm=await api.start(canvas.id,id,valid,faces,JSON.stringify(state));
    return s.wasm;
  },{
    failReplacement:fixedTime!==undefined&&query.has('rejectRecovery'),
    signal,validated:true,deferFocus:true,acceptInput:()=>false,
    onSubmit:()=>output(s,s.validated),onError:fail,
    onRecovering(){
      s.cancel=standby(()=>fail('Recovery timed out'),10000);
    },
    onRecovered(){s.cancel();s.redraw()},
    onReady(){if(current()){s.firstSubmit=s.app.stats.lastSubmit;s.validated=true;output(s,true)}}
  });
  if(!current())return;
  s.pool=new ImagePool({root:origin,manifest:s.manifest.images,signal,
    maxDimension:Math.min(4096,s.app.device().maxTextureDimension2D),
    deliver(key,w,h,bytes){
      if(!current())return;
      s.wasm.image(key,w,h,bytes||new Uint8Array());
      s.redraw();
    },onError:(key,error)=>{console.warn('Failed image',key,error);s.redraw()}});
  interaction(s,signal);
  if(fixedTime!==undefined){
    window.oxiTest={lose:()=>s.app.lose(),regions:()=>s.frame.hits};
    signal.addEventListener('abort',()=>delete window.oxiTest,{once:true});
  }
  {
    let loaded=zh;
    const maybeLoad=async e=>{
      const value=e.target?.value||'';
      if(!e.isComposing&&Array.from(value).some(c=>!s.manifest.coverage.includes(c))){
        status(zh?'缺少字形，请切换到 Web。':'Missing glyph. Switch to Web for system fonts.');
      }
      if(loaded||!/[\u3000-\uffff]/u.test(value))return;
      loaded=true;
      try{
        const font=await (await s.loader.request('cjk')).arrayBuffer();
        if(current()){s.wasm.font(new Uint8Array(font));s.redraw()}
      }catch{if(current())status('Switch to Web for system fonts.')}
    };
    document.addEventListener('input',maybeLoad,{signal});
    maybeLoad({target:document.activeElement});
  }
  addEventListener('compositionend',()=>{if(s.retryWhenComposed)s.redraw()},{signal});
  addEventListener('online',()=>s.pool.retry(),{signal});
}

async function start(){
  if(attempt){stop();return}
  const lifetime=new AbortController();
  const {signal}=lifetime;
  const s={id:++sequence,lifetime,signal,refs:new Map(),exit:stop};
  attempt=s;
  const current=()=>s===attempt&&!signal.aborted;
  function failed(error){
    if(!current())return;
    stop();
    console.warn('Keeping Web mode:',error);
    status(html.lang==='zh-CN'?'WebGPU 不可用，已保留网页版。':'WebGPU unavailable. Staying in Web mode.');
  }
  s.cancel=standby(()=>failed('Startup timed out'));
  button.setAttribute('aria-busy','true');
  try{
    if(!await capable())throw Error('No compatible hardware adapter');
    if(!current())return;
    const {api,attach,faces,loader,manifest,compileMs}=await loadSite(origin,signal);
    s.compileMs=compileMs;
    if(!current())return;
    const canvas=document.createElement('canvas');
    canvas.id='oxiview-site-'+s.id;
    canvas.className='website-surface';
    canvas.ariaHidden='true';
    s.canvas=canvas;
    s.manifest=manifest;
    s.loader=loader;
    document.body.append(canvas);
    const state=s.state={active:false,pan:{},time:fixedTime,reduced:matchMedia('(prefers-reduced-motion:reduce)').matches};
    s.reconcile=()=>{
      const content=project(manifest,s.refs);
      content.focus=document.activeElement?.dataset?.oxiId||'';
      if(content.search?.value!==state.search?.value){
        s.selection=null;
        state.pan.finder=0;
      }
      const key=JSON.stringify(content);
      const changed=s.previous!==key||state.scroll!==scrollY;
      s.previous=key;
      Object.assign(state,content,{scroll:scrollY});
      return changed;
    };
    s.reconcile();
    s.refresh=()=>{if(current()&&s.active&&s.reconcile())s.invalidate()};
    await mount(s,api,attach,faces,failed);
  }catch(error){failed(error)}
}

button.onpointerdown=e=>{if(e.button===0)e.preventDefault()};
button.onclick=start;
addEventListener('keydown',e=>{if(e.altKey&&e.shiftKey&&e.code==='KeyW'&&attempt)stop()});
addEventListener('pagehide',()=>stop(false));
addEventListener('pageshow',e=>{if(e.persisted&&requested()&&!attempt)start()});
function requested(){return new URLSearchParams(location.search).get('render')==='webgpu'}
if(requested())start();

window.oxiMetrics=()=>{
  const s=attempt;
  return s?.app?{...s.app.stats,readyAt:s.readyAt,firstSubmit:s.firstSubmit,images:s.pool.stats(),
    bytes:s.frame?.bytes, hits:s.frame?.hits.length,scrollY:s.frame?.scroll,height:s.frame?.height,gpu:s.app.device(),compileMs:s.compileMs,
    path:location.pathname.slice(origin.pathname.length).replace(/^zh\//,'')}:null;
};
