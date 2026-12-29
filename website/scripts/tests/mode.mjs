import assert from 'node:assert/strict';
import {capable,validDemo} from '../../src/capability.js';

const limits={maxStorageBuffersPerShaderStage:2,maxStorageTexturesPerShaderStage:1,
  maxTextureDimension2D:2048,maxComputeInvocationsPerWorkgroup:64,maxStorageBufferBindingSize:65536};
const host={isSecureContext:true,WebAssembly,navigator:{gpu:{requestAdapter:async()=>({limits})}}};
assert(await capable(host,true));
assert(!await capable({...host,isSecureContext:false}));
assert(!await capable({...host,navigator:{}}));
for(const candidate of [null,{limits,isFallbackAdapter:true},{limits:{...limits,maxTextureDimension2D:256}}]){
  host.navigator.gpu.requestAdapter=async()=>candidate;
  assert(!await capable(host));
}
host.navigator.gpu.requestAdapter=async()=>{throw Error('denied')};
assert(!await capable(host));
const frame={contentWindow:{}};
const event={origin:'https://local.invalid',source:frame.contentWindow,data:{type:'oxiview-demo',ticket:'ok'}};
assert(validDemo(event,frame,'ok',event.origin));
assert(!validDemo(event,frame,'retired',event.origin));
assert(!validDemo(event,frame,'ok','https://other.invalid'));
assert(!validDemo({...event,source:{}},frame,'ok',event.origin));
console.log('Capability and demo ownership checks passed.');
