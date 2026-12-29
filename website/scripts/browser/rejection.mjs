// Real startup from a nested URL with page-local, single-fault injections.
// A rejected first frame must never displace the readable document.
import assert from 'node:assert/strict';
import {withBrowser} from './chrome.mjs';
const base=new URL(process.argv[2]||'http://127.0.0.1:4173/');
assert(['127.0.0.1','localhost'].includes(base.hostname));

function inject(){
  const mode=new URLSearchParams(location.search).get('fault');
  const probe=window.probe={notices:0,triggered:0,active:false};
  new MutationObserver(records=>{
    probe.active ||= !!document.documentElement?.dataset.render||records.some(r=>r.oldValue==='webgpu');
  }).observe(document,{attributes:true,attributeFilter:['data-render'],attributeOldValue:true,subtree:true});
  document.addEventListener('oxi-notice',()=>probe.notices++);
  const real=window.fetch;
  window.fetch=async (url,options)=>{
    const path=new URL(url,location.href).pathname;
    if(path.endsWith('/gpu/manifest.json')){
      if(mode==='interrupt'){
        probe.triggered++;
        throw new TypeError('Test interruption');
      }
      if(mode==='stale'){
        probe.triggered++;
        const data=await (await real(url,options)).json();
        data.nodes.module.revision='previous';
        return Response.json(data);
      }
      if(mode==='delay'&&!probe.triggered){
        probe.triggered++;
        await new Promise(resolve=>{probe.release=resolve});
        // Simulate an endpoint that ignores the cancellation signal.
        return real(url);
      }
    }
    if(path.endsWith('/gpu/runtime_bg.wasm')){
      if(mode==='mime'){
        probe.triggered++;
        return new Response(new Uint8Array(1),{headers:{'Content-Type':'text/html'}});
      }
      if(mode==='corrupt'){
        probe.triggered++;
        return new Response(new Uint8Array(10),{headers:{'Content-Type':'application/wasm'}});
      }
    }
    return real(url,options);
  };
  if(mode==='device'){
    GPUAdapter.prototype.requestDevice=async function(){
      probe.triggered++;
      throw new DOMException('Injected rejection','OperationError');
    };
  }
  if(mode==='shader'){
    const realShader=GPUDevice.prototype.createShaderModule;
    GPUDevice.prototype.createShaderModule=function(descriptor){
      probe.triggered++;
      return realShader.call(this,{...descriptor,code:'invalid shader'});
    };
  }
  if(mode==='late'){
    const submit=GPUQueue.prototype.submit;
    const pop=GPUDevice.prototype.popErrorScope;
    let submitted=false;
    GPUQueue.prototype.submit=function(buffers){
      submit.call(this,buffers);
      submitted=true;
    };
    GPUDevice.prototype.popErrorScope=async function(){
      const result=await pop.call(this);
      if(submitted&&!probe.triggered++){
        await new Promise(resolve=>setTimeout(resolve,90));
        return new GPUValidationError('Delayed validation failure');
      }
      return result;
    };
  }
}
await withBrowser(async tab=>{
  await tab.viewport(1280,800);
  await tab.send('Network.enable');
  await tab.send('Network.setBlockedURLs',{urls:['https://api.github.com/*']});
  await tab.send('Page.addScriptToEvaluateOnNewDocument',{source:'('+inject+')()'});
  for(const fault of ['interrupt','stale','mime','corrupt','device','shader','late','delay']){
    const url=new URL('docs/?render=webgpu&fault='+fault+'#installation',base);
    await tab.open(url);
    await tab.waitFor('window.probe?.triggered>0');
    if(fault==='delay'){
      await tab.eval("document.querySelector('#mode').click();document.querySelector('#mode').click()");
      await tab.waitFor('window.oxiMetrics?.()?.readyAt');
      await tab.eval('probe.release()');
      await tab.waitFor('new Promise(resolve=>setTimeout(()=>resolve(true),160))');
      assert(await tab.eval("probe.notices===0&&document.querySelectorAll('canvas.website-surface').length===1"));
      continue;
    }
    await tab.waitFor('probe.notices>0 && !document.querySelector("#mode[aria-busy]")');
    assert(await tab.eval(`!probe.active&&!document.querySelector('canvas.website-surface,#gpu-extent,textarea[data-oxiview-editor]') &&
        document.querySelector('main h1').offsetHeight>0 && !location.search.includes('render=') && location.hash==='#installation'`),fault);
    console.log('Kept Web during '+fault);
  }
  console.log('Ignored delayed completion after cancellation and rapid reselection.');
});
