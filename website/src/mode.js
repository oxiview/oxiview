import {capable,standby} from './capability.js';

import {loadSite} from './loader.js';
import {ImagePool} from './images.js';

const origin=new URL(document.documentElement.dataset.root,location.href);
const html=document.documentElement;
const zh=html.lang==='zh-CN';
let sequence=0, attempt;
const button=document.querySelector('#mode');

function remember(enabled){
  const url=new URL(location.href);
  if(enabled)url.searchParams.set('render','webgpu');
  else url.searchParams.delete('render');
  history.replaceState(history.state,'',url);
}

function stop(update=true){
  const request=attempt;
  attempt=null;
  request?.cancel();
  request?.lifetime.abort();
  request?.canvas?.remove();
  delete html.dataset.render;
  button.textContent='WebGPU';
  button.removeAttribute('aria-busy');
  if(update)remember(false);
}

async function start(){
  if(attempt){stop();return}
  const lifetime=new AbortController();
  const {signal}=lifetime;
  const request={id:++sequence,lifetime};
  attempt=request;
  const current=()=>attempt===request&&!signal.aborted;
  function failed(error){
    if(!current())return;
    stop();
    console.warn('Keeping Web mode:',error);
    document.dispatchEvent(new CustomEvent('oxi-notice',{detail:zh?'WebGPU 不可用，已保留网页版。':'WebGPU unavailable. Staying in Web mode.'}));
  }
  request.cancel=standby(()=>failed('Startup timed out'));
  button.setAttribute('aria-busy','true');
  button.textContent=zh?'取消':'Cancel';
  try{
    if(!await capable())throw Error('No compatible hardware adapter');
    if(!current())return;
    const {api,attach,faces,loader,manifest}=await loadSite(origin,signal);
    if(!current())return;
    const canvas=document.createElement('canvas');
    canvas.id='oxiview-site-'+request.id;
    canvas.className='website-surface';
    canvas.ariaHidden='true';
    request.canvas=canvas;
    document.body.append(canvas);
    const data={icons:manifest.symbols,zh,light:html.dataset.theme==='light',active:false,
      reduced:matchMedia('(prefers-reduced-motion:reduce)').matches};
    let wasm,pool;
    const redraw=()=>{if(current())request.app?.send({kind:'redraw'})};
    const frame=()=>{
      if(!current()||!request.ready)return;
      const result=request.app.snapshot();
      pool.update(result.images);
      if(result.animate)redraw();
    };
    request.app=await attach(canvas,async(id,valid)=>{
      wasm=await api.start(canvas.id,id,valid,faces,JSON.stringify(data));
      return wasm;
    },{
      onSubmit:frame,
      signal,validated:true,deferFocus:true,acceptInput:()=>request.ready,
      onError:failed,
      onRecovering(){
        request.cancel=standby(()=>failed('Recovery timed out'),10000);
      },
      onRecovered(){request.cancel()},
      onReady(){
        if(!current())return;
        request.cancel();
        loader.begin(3);
        pool=new ImagePool({root:origin,manifest:manifest.images,signal,
          maxDimension:Math.min(4096,request.app.device().maxTextureDimension2D),
          deliver(key,w,h,bytes){
            if(!current())return;
            wasm.image(key,w,h,bytes||new Uint8Array());
            redraw();
          },onError:(key,error)=>console.warn('Failed image',key,error)});
        data.active=true;
        wasm.update(JSON.stringify(data));
        request.ready=true;
        redraw();
        html.dataset.render='webgpu';
        button.textContent='Web';
        button.removeAttribute('aria-busy');
        remember(true);
      }
    });
  }catch(error){failed(error)}
}
button.onclick=start;
addEventListener('keydown',e=>{
  if(e.altKey&&e.shiftKey&&e.code==='KeyW' && attempt)stop();
});
addEventListener('pagehide',()=>stop(false));
addEventListener('pageshow',e=>{if(e.persisted&&requested())start()});
function requested(){return new URLSearchParams(location.search).get('render')==='webgpu'}
if(requested())start();
