// This is an early rejection only. The Rust renderer verifies device formats
// and the actual submitted surface before ownership can change.
export async function capable(host=globalThis, simd=false) {
  if(!host.isSecureContext || !host.navigator.gpu || !host.WebAssembly)return false;
  if(simd && !host.WebAssembly.validate(Uint8Array.of(
    0,97,115,109,1,0,0,0,1,5,1,96,0,1,123,3,2,1,0,10,10,1,8,0,65,0,253,15,253,98,11
  )))return false;
  try {
    const a=await host.navigator.gpu.requestAdapter();
    if(!a||a.isFallbackAdapter||a.info?.isFallbackAdapter)return false;
    const l=a.limits;
    return l.maxStorageBuffersPerShaderStage>=2 && l.maxStorageTexturesPerShaderStage>=1 &&
      l.maxTextureDimension2D>=2048 && l.maxComputeInvocationsPerWorkgroup>=64 &&
      l.maxStorageBufferBindingSize>=65536;
  } catch { return false; }
}

export function standby(expire,limit=20000) {
  let remaining=limit, last=performance.now();
  const watch=setInterval(()=>{
    const now=performance.now();
    if(!document.hidden && innerWidth>0 && innerHeight>0)remaining-=now-last;
    last=now;
    if(remaining<=0){clearInterval(watch);expire()}
  },200);
  return ()=>clearInterval(watch);
}

export function validDemo(e,frame,ticket,origin){
  return !!frame && e.origin===origin && e.source===frame.contentWindow &&
    e.data?.type==='oxiview-demo' && e.data.ticket===ticket;
}
