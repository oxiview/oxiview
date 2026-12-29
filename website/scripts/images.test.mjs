// The network and decoder are deterministic doubles. Feed the same real WebP
// header, manifest and decoded-pixel contracts as the browser adapter.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync, mkdtempSync, mkdirSync, copyFileSync, rmSync} from 'node:fs';
import {homedir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {spawnSync} from 'node:child_process';
import {ImagePool, imageInfo} from '../src/images.js';
import {prepareAssets} from './assets.mjs';

const site = fileURLToPath(new URL('../', import.meta.url));
const key = 'assets/linear/button.webp', long = 'assets/linear/get-started.webp';
const root = 'https://local.test/docs/site/';
const manifest = prepareAssets(site, {thumbnails: false});
const bytes = readFileSync(join(site, key));
const response = (body=bytes, type='image/webp') => new Response(body, {headers: {'content-type': type}});
const decode = (_, {width, height}) => new Uint8Array(width * height * 4);
const box = (key, width=112) => ({key, width, height: 64});
function make(overrides = {}) {
  const deliveries = [], errors = [], urls = [];
  const pool = new ImagePool({root, manifest, dpr: 1, decode,
    fetch: async (url, options) => {
      assert.equal(options.mode, 'cors');
      assert.equal(options.credentials, 'omit');
      assert.equal(options.redirect, 'error');
      urls.push(url);
      return response();
    },
    deliver: (...args) => deliveries.push(args),
    onError: (key, error) => errors.push([key, error.message]), ...overrides,
  });
  return {pool, deliveries, errors, urls};
}
async function idle(pool) {
  for (let i=0; i<500 && pool.stats().inFlight; ++i) await new Promise(r => setTimeout(r,1));
  assert.equal(pool.stats().inFlight, 0);
}

test('relative URL, duplicate requests, release and warm cache', async () => {
  const {pool, deliveries, errors, urls} = make();
  pool.update([box(key), box(key)]);
  pool.update([box(key)]);
  await idle(pool);
  assert.deepEqual(urls, [root+key]);
  assert.deepEqual(errors, []);
  assert.equal(deliveries.length, 1);
  assert.equal(deliveries[0][3].length, deliveries[0][1]*deliveries[0][2]*4);
  pool.update([]);
  assert.deepEqual(deliveries[1], [key, 0, 0, null]);
  pool.update([box(key)]);
  assert.equal(pool.stats().cacheHits, 1);
  assert.equal(urls.length, 1);
  pool.dispose();
  assert.equal(pool.stats().decodedBytes, 0);
  assert.equal(pool.stats().visibleBytes, 0);
});

test('remote images require HTTPS and an explicit trusted origin', async () => {
  const allowed = 'https://images.test/item.webp';
  const rejected = ['http://images.test/item.webp', '//images.test/item.webp',
    'https://user:pass@images.test/file', 'https://images.test.other/path',
    'assets/../../private', 'assets/%2e%2E/x', 'data:image/png,xyz'];
  const records = Object.fromEntries([...rejected,allowed].map(path => [path, {...manifest[key], path}]));
  const {pool, urls, errors} = make({manifest:records,allowedOrigins:['https://images.test']});
  pool.update([...rejected,allowed].map(path => box(path)));
  await idle(pool);
  assert.deepEqual(urls,[allowed]);
  assert.equal(errors.length,rejected.length);
});

test('retry is explicit and corrupt images cannot reach the decoder', async () => {
  const corrupt = Buffer.from(bytes);
  corrupt[corrupt.length-1] ^= 1;
  let attempts=0;
  const {pool,deliveries,errors}=make({fetch: async()=>response(++attempts===1?corrupt:bytes)});
  pool.update([box(key)]);
  await idle(pool);
  pool.update([box(key)]);
  assert.equal(attempts, 1);
  assert.match(errors[0][1], /integrity/);
  assert.equal(deliveries.length,0);
  pool.retry(key);
  await idle(pool);
  assert.equal(attempts,2);
  assert.equal(deliveries.length,1);
});

test('missing, truncated, mislabeled, oversized and blocked responses fail without publishing', async () => {
  for (const settings of [
    {fetch: async()=>new Response(null,{status:404})},
    {fetch: async()=>response(bytes.subarray(0,20))},
    {fetch: async()=>response(bytes,'text/plain')},
    {fetch: async()=>response(new Uint8Array(bytes.length+1)), maxBytes: bytes.length},
    {maxPixels: 1024},
    {fetch: async()=>{throw Error('CORS');}},
    {decode: async()=>{throw Error('Invalid pixel data');}},
  ]) {
    const {pool,deliveries,errors}=make(settings);
    pool.update([box(key)]);
    await idle(pool);
    assert.equal(deliveries.length,0);
    assert.equal(errors.length,1);
  }
});

test('a late decode cannot overwrite a new request for the same key', async () => {
  const pending=[];
  const {pool,deliveries,errors}=make({decode: (...args)=>new Promise(resolve=>{
    pending.push(()=>resolve(decode(...args).fill(pending.length)));
  })});
  const tick=()=>new Promise(r=>setTimeout(r,1));
  const until=async n=>{for(let i=0;i<500&&pending.length<n;i++)await tick();assert.equal(pending.length,n);};
  pool.update([box(key)]);
  await until(1);
  pool.update([]);
  pool.update([box(key)]);
  await until(2);
  pending[1]();
  await tick();
  pending[0]();
  await idle(pool);
  assert.equal(deliveries.length,1);
  assert.equal(pool.stats().cancelled,1);
  assert.deepEqual(errors,[]);
});

test('concurrency cap, byte eviction, alias coalescing and lifetime cancellation', async () => {
  const signal=new AbortController();
  const records={...manifest, mirror:manifest[key], alt:{...manifest[key], path:key+'?variant=1'}};
  const {pool,urls,deliveries}=make({manifest:records,concurrency:1,cacheBytes:65536,signal:signal.signal});
  pool.update([box(key),box('mirror'),box('alt')]);
  assert.equal(pool.stats().inFlight,1);
  await idle(pool);
  assert.equal(deliveries.length,3);
  assert.equal(urls.length,2);
  pool.update([box('alt')]);
  pool.update([]);
  pool.update([box('alt')]);
  await idle(pool);
  assert.ok(pool.stats().evictions > 0);
  assert.ok(pool.stats().peakDecodedBytes<=65536);
  signal.abort();
  assert.equal(pool.stats().visibleBytes,0);
  assert.equal(pool.stats().cached,0);
});

test('build outputs, DPR selection, preserved stack alpha dimensions and tall page bounds', async t => {
  const base = process.env.LINEAR_EXPORT_ROOT || join(homedir(),'.tmp');
  mkdirSync(base,{recursive:true});
  const out=mkdtempSync(join(base,'oxiview-assets-'));
  t.after(()=>rmSync(out,{recursive:true,force:true}));
  const plate='assets/stack/plate.webp';
  for(const path of [key,long,plate]) {
    const target=join(out,path);
    mkdirSync(join(target,'..'),{recursive:true});
    copyFileSync(join(site,path===plate?key:path),target);
  }
  const records=prepareAssets(out);
  const enabled=spawnSync('cwebp',['-version']).status===0;
  assert.equal(records[key].variants.length,enabled?3:0);
  assert.equal(records[plate].variants.length,0);
  assert.deepEqual(imageInfo(bytes),{width:2060,height:1576,type:'image/webp'});
  let dpr=1;
  const {pool,deliveries,errors}=make({manifest:records,dpr:()=>dpr,fetch:async url=>
    response(readFileSync(join(out,url.slice(root.length))))});
  pool.update([box(key,300)]);
  await idle(pool);
  dpr=2;
  pool.update([box(key,300)]);
  await idle(pool);
  assert.ok(deliveries[0][1] < deliveries[1][1]);
  pool.update([box(plate)]);
  await idle(pool);
  assert.deepEqual(deliveries.at(-1).slice(0,3),[plate,2060,1576]);
  pool.update([box(long,2060)]);
  await idle(pool);
  assert.deepEqual(errors,[]);
  const [path,w,h]=deliveries.at(-1);
  assert.equal(path,long);
  assert.ok(h<=4096 && w*h<=4194304);
  assert.ok(Math.abs(w/h - 2060/5162)<0.001);
  pool.dispose();
});
