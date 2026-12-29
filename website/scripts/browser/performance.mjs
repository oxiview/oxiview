// node website/scripts/browser/performance.mjs BASE_URL [result.json]
// Run alone. Times measure navigation-relative milliseconds through submission.
// Cold runs clear HTTP cache in one isolated process.
import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {setTimeout as sleep} from 'node:timers/promises';
import {withBrowser} from './chrome.mjs';

const base = new URL(process.argv[2] || 'http://127.0.0.1:4173/');
if (!base.pathname.endsWith('/')) base.pathname += '/';
base.search = base.hash = '';
const gesture=process.argv.includes('--gesture');
const report = {
  input:gesture?'Browser-synthesized wheel gesture':'Individual trusted wheel events',
  base:base.href, date:new Date().toISOString(), viewport:[1440,900,1],
  network:'Unthrottled. HTTP cache disabled and cleared for each cold load. One prime before warm loads.',
  loads:[], summary:{}, errors:[],
};
const check = (ok, reason) => { if (!ok) report.errors.push(reason); };
const sum = values => values.reduce((a,b) => a + b, 0);

function stats(values) {
  const sorted = values.filter(Number.isFinite).sort((a,b) => a-b);
  const n = sorted.length;
  if (!n) return {n};
  return {n, median:(sorted[Math.floor((n-1)/2)] + sorted[Math.floor(n/2)]) / 2,
    p95:sorted[Math.ceil(n * 0.95)-1], max:sorted[n-1]};
}

// Observe the exact ownership transition separately from GPU submission.
function observe() {
  performance.setResourceTimingBufferSize(2000);
  const probe = window.__perf = {notices:[], hidden:document.hidden};
  document.addEventListener('visibilitychange', () => { probe.hidden ||= document.hidden; });
  document.addEventListener('oxi-notice', e => probe.notices.push(String(e.detail)));
  new MutationObserver(() => {
    if (document.querySelector('#mode[aria-busy="true"]')) probe.intent ??= performance.now();
    if (document.documentElement?.dataset.render === 'webgpu' && !probe.activated) {
      probe.activated = performance.now();
    }
  }).observe(document, {subtree:true, attributes:true, attributeFilter:['aria-busy','data-render']});
}

function timing() {
  const nav = performance.getEntriesByType('navigation')[0];
  const metrics = document.documentElement.dataset.render === 'webgpu' ? window.oxiMetrics?.() : null;
  const {downlink,effectiveType,rtt} = navigator.connection ?? {};
  return {...window.__perf, metrics, firstSubmit:metrics?.firstSubmit, interactive:metrics?.readyAt,
    compileMs:metrics?.compileMs, deviceMs:metrics?.gpu?.deviceMs,
    timeOrigin:performance.timeOrigin,
    observedUntil:performance.now(), connection:{downlink,effectiveType,rtt},
    domInteractive:nav.domInteractive, load:nav.loadEventEnd,
    fcp:performance.getEntriesByName('first-contentful-paint')[0]?.startTime,
    resources:[nav,...performance.getEntriesByType('resource')].map(r => ({
      url:r.name, start:r.startTime, response:r.responseStart, end:r.responseEnd,
      protocol:r.nextHopProtocol, transfer:r.transferSize, encoded:r.encodedBodySize,
      decoded:r.decodedBodySize, type:r.initiatorType, status:r.responseStatus,
    }))};
}

// CDP sees even failed requests and transfer sizes redacted by cross-origin
// Resource Timing. Use the renderer's own clock for phase boundaries.
function track(tab) {
  const requests = new Map();
  tab.on('Network.requestWillBeSent', ({requestId,request,wallTime,type}) => {
    if (/^https?:/.test(request.url)) requests.set(requestId, {url:request.url, wallTime,type});
  });
  tab.on('Network.responseReceived', ({requestId,response}) => {
    const r = requests.get(requestId);
    if (r) Object.assign(r, {encoding:response.headers['Content-Encoding'] ?? response.headers['content-encoding'],
      status:response.status, cached:r.cached || response.fromDiskCache || response.fromServiceWorker});
  });
  tab.on('Network.requestServedFromCache', ({requestId}) => {
    const r = requests.get(requestId);
    if (r) r.cached = true;
  });
  tab.on('Network.loadingFinished', ({requestId,encodedDataLength}) => {
    const r = requests.get(requestId);
    if (r) r.wireBytes = encodedDataLength;
  });
  tab.on('Network.loadingFailed', ({requestId,errorText}) => {
    const r = requests.get(requestId);
    if (r) r.error = errorText;
  });
  return requests;
}

function summarizeLoad(sample, requests) {
  const resources = sample.resources;
  delete sample.resources;
  const manifest = resources.find(r => new URL(r.url).pathname.endsWith('/gpu/manifest.json'));
  sample.waterfall = Array.from(requests.values(), ({wallTime, ...request}) => {
    const index = resources.findIndex(r => r.url === request.url);
    const r = index < 0 ? {start:wallTime*1000 - sample.timeOrigin} : resources.splice(index,1)[0];
    const phase = r.start >= sample.interactive ? 3 : r.start >= manifest?.start ? 2 :
      r.start >= sample.intent ? 1 : 0;
    return {...r,...request,phase, wasm:new URL(request.url).pathname.endsWith('.wasm')};
  });
  const wasm = sample.waterfall.filter(r => r.wasm);
  const bytes = entries => sum(entries.map(r => r.wireBytes ?? r.transfer ?? 0));
  sample.pending = sample.waterfall.filter(r => r.wireBytes == null && !r.error).map(r => r.url);
  sample.wireBytes = bytes(sample.waterfall);
  sample.activationBytes = bytes(sample.waterfall.filter(r => r.phase === 1 || r.phase === 2));
  sample.wasmBytes = bytes(wasm);
  sample.wasmRequests = wasm.length;
  const module = wasm[0];
  if (module?.end > module?.response && module.response && sample.wasmBytes && module.encoded)
    sample.wasmMbps = module.encoded * 8 / (module.end-module.response) / 1000;
  if (module?.end && sample.firstSubmit) sample.afterWasmMs = sample.firstSubmit-module.end;
  if (sample.firstSubmit) sample.validationMs = sample.interactive-sample.firstSubmit;
}

async function load(tab, requests, kind, path) {
  report.phase = kind + ' navigation ' + (report.loads.length+1);
  const gpu = kind !== 'web', cold = kind === 'cold' || !gpu;
  const sample = {kind, url:new URL(path,base).href};
  report.loads.push(sample);
  // Detach the previous renderer before timing another independent navigation.
  if (gpu) await tab.open('about:blank');
  await tab.send('Network.setCacheDisabled', {cacheDisabled:cold});
  if (cold) await tab.send('Network.clearBrowserCache');
  requests.clear();
  try {
    await tab.open(sample.url);
    if (gpu) await tab.waitFor('__perf.activated || __perf.notices.length',22000);
    await sleep(400);
    const deadline = performance.now() + 1200;
    while (performance.now() < deadline && [...requests.values()].some(r => !r.error && r.wireBytes == null))
      await sleep(50);
  } finally {
    Object.assign(sample, await tab.eval('(' + timing + ')()'));
    summarizeLoad(sample, requests);
  }
  check(!sample.hidden, report.phase + ' was hidden');
  if (!gpu) {
    assert(await tab.eval('document.querySelector("main h1")?.offsetHeight && !__perf.activated'),
      'Normal Web homepage missing or switched to WebGPU');
    check(sample.wasmRequests === 0, 'Normal Web homepage requested WASM');
    return;
  }
  assert(sample.activated && sample.metrics, report.phase + ' did not activate. ' + sample.notices.join(' '));
  assert(sample.firstSubmit > 0 && sample.interactive >= sample.firstSubmit,
    'Missing first submit or invalid readyAt during ' + report.phase);
  check(!sample.metrics.errors?.length && !sample.metrics.images?.failed && !sample.metrics.gpu?.lost,
    report.phase + ' reported rendering, image or device errors');
  check(sample.wasmRequests === 1 && sample.waterfall.some(r => r.wasm && r.url.startsWith(new URL('gpu/',base).href)),
    report.phase + ' expected exactly one site WASM request');
  if (cold) check(sample.wasmBytes > 0, report.phase + ' lacked a measurable cold WASM transfer');
  if(kind==='cold'){
    const deferred=sample.waterfall.filter(r=>/\/(?:demos|source)\/|WebsiteCJK|search\.json|\/assets\/(?:linear|luminous|examples)\//.test(r.url));
    check(!deferred.length, 'Early resources '+deferred.map(r=>r.url).join(', '));
    check(sample.wasmBytes<=4*1024*1024,'Cold site module exceeded 4 MiB');
    check(sample.activationBytes-sample.wasmBytes<=1.5*1024*1024,'Additional resources exceeded 1.5 MiB');
    check(sample.waterfall.filter(r=>r.wasm).every(r=>r.phase===2),'Module outside phase 2');
  }
  if (kind === 'warm') check(sample.wasmBytes === 0 || sample.waterfall.some(r => r.wasm && r.cached),
    report.phase + ' downloaded the module again with an already primed cache');
}

async function settled(tab) {
  const end = performance.now() + 6000;
  const snapshot = () => tab.eval('({at:performance.now(), ...window.oxiMetrics()})');
  let before = await snapshot();
  do {
    await sleep(800);
    const after = await snapshot();
    if (!after.images?.inFlight && before.frames === after.frames && before.submissions === after.submissions)
      return after;
    before = after;
  } while (performance.now() < end);
  throw Error('No settled interval with reduced motion. Last sample ' + JSON.stringify(before));
}

// Each pass is monotone. Accumulate the actual trusted event deltas so a
// single submitted viewport can satisfy several coalesced wheel events.
function watchWheels() {
  const canvas = document.querySelector('canvas.website-surface');
  const b = canvas.getBoundingClientRect();
  const x = Math.round(b.left + b.width * 0.6), y = Math.round(b.top + b.height * 0.6);
  if (document.elementFromPoint(x,y) !== canvas) throw Error('Wheel target is not the active canvas');
  const {scrollY:origin,height} = window.oxiMetrics();
  const max = Math.min(Math.round(height-innerHeight), document.scrollingElement.scrollHeight-innerHeight);
  if (!(max > innerHeight && Math.abs(window.scrollY-origin) < 1))
    throw Error('Catalog extent or submitted offset invalid. ' + JSON.stringify({max,height,origin,y:window.scrollY}));
  let target = origin;
  const events = [], samples = [];
  function wheel(e) {
    if (e.isTrusted && e.target === canvas) {
      const capture = performance.now();
      const dy = e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? innerHeight : 1);
      const before = target;
      target = Math.min(max,Math.max(0,target+dy));
      events.push({time:e.timeStamp, capture, dy, before, target});
    }
  }
  addEventListener('wheel',wheel,{capture:true,passive:true});
  let raf;
  function sample() {
    const m = window.oxiMetrics();
    if (samples.at(-1)?.submissions !== m.submissions) {
      samples.push({submissions:m.submissions, submit:m.lastSubmit, paintMs:m.paintMs,
        offset:m.scrollY, bytes:m.bytes, atlas:m.gpu.atlasBytes, standalone:m.gpu.standaloneBytes, decoded:m.images?.decodedBytes, visible:m.images?.visible});
    }
    raf = requestAnimationFrame(sample);
  }
  sample();
  window.__finishWheels = () => {
    cancelAnimationFrame(raf);
    removeEventListener('wheel',wheel,true);
    return {events,samples};
  };
  return {x,y,origin,max};
}

async function sweep(tab, interval, pass, wake) {
  const {x,y,origin,max} = await tab.eval('(' + watchWheels + ')()');
  const end = wake ? origin + (origin >= 120 ? -120 : 120) : pass % 2 ? 0 : max;
  const count = wake ? 1 : 48;
  const step = i => Math.round((end-origin)*i/count);
  if(gesture&&!wake){
    const speed=Math.round(Math.abs(origin-end)*1000/(count*interval));
    await tab.send('Input.synthesizeScrollGesture',{x,y,yDistance:origin-end,speed,
      gestureSourceType:'mouse',preventFling:true});
  }else{
    const start = performance.now();
    await Promise.all(Array.from({length:count}, async (_,i) => {
      const wait = start+i*interval-performance.now();
      if (wait > 0) await sleep(wait);
      await tab.send('Input.dispatchMouseEvent',{type:'mouseWheel', x,y, deltaX:0, deltaY:step(i+1)-step(i)});
    }));
  }
  // Drain the last scroll and image updates before reversing direction.
  // Intentional pauses are outside the moving-frame gap measurement.
  await sleep(250);
  const {events,samples} = await tab.eval('__finishWheels()');
  const missed = samples.at(-1).submissions-samples[0].submissions-(samples.length-1);
  const moving = samples.filter((s,i) => i && s.offset !== samples[i-1].offset);
  for (const event of events) {
    const direction = Math.sign(event.target-event.before);
    if (!direction) continue;
    const next = moving.find(s => s.submit >= event.capture && direction*(s.offset-event.target) >= -0.5);
    if (next) Object.assign(event, {submission:next.submissions, submit:next.submit,
      latency:next.submit-event.time, captureMs:next.submit-event.capture});
  }
  const gaps = moving.slice(1).map((s,i) => s.submit-moving[i].submit);
  const reached = samples.at(-1).offset;
  check(Math.abs(reached-end) <= 1 && events.length > 0 && Math.abs(events.at(-1).target-end) <= 1,
    report.phase + ' pass ' + (pass+1) + ' expected offset ' + end + ', observed ' + reached);
  return {origin,end,max,sent:count,missed,events,samples,gaps};
}

async function scroll(tab, interval, wake=false) {
  const passes = [];
  for (let i=0; i<(wake ? 1 : 5); i++) passes.push(await sweep(tab,interval,i,wake));
  const events = passes.flatMap(p => p.events);
  const frames = passes.flatMap(p => p.samples.slice(1));
  const gaps = passes.flatMap(p => p.gaps);
  const run = {passes, sent:sum(passes.map(p => p.sent)), trusted:events.length,
    missedSubmissions:sum(passes.map(p => p.missed))};
  run.latency = stats(events.map(e => e.latency));
  run.deliveryMs = stats(events.map(e => e.capture-e.time));
  run.captureMs = stats(events.map(e => e.captureMs));
  run.paint = stats(frames.map(s => s.paintMs));
  run.gaps = stats(gaps);
  run.over1_5T = gaps.filter(g => g > interval * 1.5).length;
  run.peakBytes = stats(frames.map(s => s.bytes)).max;
  run.peakGpuTextures = stats(frames.map(s => s.atlas+s.standalone)).max;
  check(frames.every(s => s.standalone <= 64*1024*1024 && s.decoded <= 32*1024*1024),'Image budget exceeded');
  run.peakDecoded = stats(frames.map(s => s.decoded)).max;
  run.matchedSubmissions = new Set(events.map(e => e.submission).filter(Number.isFinite)).size;
  check(events.length > 0 && run.latency.n === events.length, report.phase + ' has missing trusted wheel responses');
  check(run.missedSubmissions === 0, report.phase + ' missed submissions between observations');
  return run;
}

async function interaction(tab) {
  report.phase = 'refresh calibration';
  assert(await tab.eval("matchMedia('(prefers-reduced-motion: reduce)').matches"), 'Motion preference not applied');
  await settled(tab);
  report.refresh = await tab.eval('new Promise(resolve => { const frames = []; function tick(t) {' +
    'frames.push(t); if (frames.length < 46) requestAnimationFrame(tick);' +
    'else resolve(frames.slice(1).map((t,i) => t-frames[i])); } requestAnimationFrame(tick); })');
  const T = report.summary.refresh = stats(report.refresh);
  assert(T.median > 0, 'No observed refresh interval');
  report.phase = 'catalog scroll';
  const run = report.scroll = await scroll(tab, T.median);
  check(run.latency.n >= 60 && run.gaps.n >= 30, 'Insufficient wheel or frame samples');
  check(run.latency.p95 <= 2*T.median, 'Wheel timestamp to submit p95 exceeded 2T');
  check(run.paint.p95 <= T.median, 'Paint to submit p95 exceeded T');
  report.phase = 'settled idle';
  const before = await settled(tab);
  await sleep(30050);
  const after = await tab.eval('({at:performance.now(), ...window.oxiMetrics()})');
  report.idle = {before,after,elapsed:after.at-before.at,
    frames:after.frames-before.frames, submissions:after.submissions-before.submissions};
  check(report.idle.elapsed >= 30000 && report.idle.frames === 0 && report.idle.submissions === 0,
    'Reduced motion idle failed. Expected 30 seconds with zero frames and submissions');
  report.phase = 'active wake';
  const wake = report.wake = await scroll(tab, T.median, true);
  check(wake.passes[0].samples.at(-1).submissions > after.submissions && wake.latency.n === 1,
    'Trusted wheel did not wake the idle site');
  check(await tab.eval('!__perf.hidden && document.documentElement.dataset.render === "webgpu"'),
    'Catalog became hidden or left WebGPU during the measurement');
}

try {
  await withBrowser(async tab => {
    await tab.viewport(...report.viewport);
    report.browser = await tab.eval('navigator.userAgent');
    await tab.send('Network.enable');
    await tab.send('Page.addScriptToEvaluateOnNewDocument', {source:'(' + observe + ')()'});
    const requests = track(tab);
    await load(tab,requests,'web','./');
    for (const kind of ['cold','cold','cold','cold','cold','prime','warm','warm','warm'])
      await load(tab,requests,kind,'?render=webgpu');
    await tab.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-reduced-motion',value:'reduce'}]});
    await load(tab,requests,'components','components/?render=webgpu');
    await interaction(tab);
    report.phase = 'complete';
  });
} catch (error) {
  report.errors.push((report.phase ?? 'startup') + ' failed. ' + error.message);
}
for (const kind of ['cold','warm']) {
  const samples = report.loads.filter(r => r.kind === kind);
  const fields = ['fcp','firstSubmit','interactive','validationMs','compileMs','deviceMs','afterWasmMs',
    'wasmMbps','wasmBytes','activationBytes','wireBytes'];
  report.summary[kind] = Object.fromEntries(fields.map(k => [k,stats(samples.map(s => s[k]))]));
}
report.ok = !report.errors.length;
if (!report.ok) {
  process.exitCode = 1;
  console.error(report.errors.join('\n'));
}
const json = JSON.stringify(report,null,2);
if (process.argv[3] && process.argv[3]!=='--gesture') {
  await writeFile(process.argv[3],json+'\n');
  console.log(JSON.stringify({ok:report.ok,summary:report.summary,file:process.argv[3]}));
} else console.log(json);
