import assert from 'node:assert/strict';
import {ordered,validateGraph} from '../../src/loader.js';

const entry=(path,phase,...dependencies)=>({revision:'test',dependencies,phase,path,
  type:'application/json',bytes:1,sha256:'6'.repeat(64)});
const release={revision:'test',nodes:{a:entry('a',2),b:entry('b',2,'a'),s:entry('s',3),d:entry('d',4)}};
const calls=[];
const controller=new AbortController();
const queue=ordered('https://example.invalid/sub/',release,controller.signal,async url=>{
  calls.push(url.pathname);
  return Response.json({});
});
assert.throws(()=>queue.request('a'));
queue.begin(2);
await Promise.all([queue.request('b'),queue.request('b')]);
assert.deepEqual(calls,['/sub/a','/sub/b']);
assert.throws(()=>queue.request('s'));
assert.throws(()=>queue.begin(4));
queue.begin(3);
await queue.request('s');
assert.throws(()=>queue.request('d'));
controller.abort();
queue.begin(4);
await assert.rejects(queue.request('d'));
assert.equal(calls.length,3);
for(const replacement of [entry('a',2,'b'),entry('a',2,'d'),entry('a',2,'missing'),
  {...entry('a',2),revision:'other'},entry('../unsafe',2)]){
  assert.throws(()=>validateGraph({...release,nodes:{...release.nodes,a:replacement}}));
}
console.log('Ordered loading and revision checks passed.');
