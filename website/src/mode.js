import {capable,standby} from './capability.js';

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
    const [api,{attach},font]=await Promise.all([
      import('./gpu/runtime.js'),import('./gpu/browser.js'),
      fetch(new URL('assets/Inter.ttf',origin),{signal}).then(res=>res.arrayBuffer()),
    ]);
    if(!current())return;
    await api.default();
    if(!current())return;
    const canvas=document.createElement('canvas');
    canvas.id='oxiview-site-'+request.id;
    canvas.className='website-surface';
    canvas.ariaHidden='true';
    request.canvas=canvas;
    document.body.append(canvas);
    request.app=await attach(canvas,(id,valid)=>api.start(canvas.id,id,valid,new Uint8Array(font),document.title),{
      signal,validated:true,deferFocus:true,acceptInput:()=>request.ready,
      onError:failed,
      onRecovering(){
        request.cancel=standby(()=>failed('Recovery timed out'),10000);
      },
      onRecovered(){request.cancel()},
      onReady(){
        if(!current())return;
        request.cancel();
        request.ready=true;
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
