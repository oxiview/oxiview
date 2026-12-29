// Run against a complete local build. Exercise unavailable acceleration without
// requiring a hardware GPU, changing browser settings or using a real profile.
import assert from 'node:assert/strict';
import {withBrowser} from './chrome.mjs';

const base = new URL(process.argv[2] || 'http://127.0.0.1:4173/');
if (!base.pathname.endsWith('/')) base.pathname += '/';
base.search = base.hash = '';
const readable = `document.querySelector('main h1')?.getBoundingClientRect().height > 0 &&
    !document.querySelector('html[data-render="webgpu"], #gpu-extent, canvas.website-surface, textarea[data-oxiview-editor]')`;

// Install before the document's module graph starts. The mock never creates a
// device. With "blocked" the preflight passes, then CDP rejects the real module.
function instrument() {
  const mode = new URLSearchParams(location.search).has('render') ? 'disabled' : 'available';
  const stats = window.__probe = {adapters:0, devices:0, notices:0, mode};
  document.addEventListener('oxi-notice', () => stats.notices++);
  const gpu = {
    async requestAdapter() {
      stats.adapters++;
      if (stats.mode === 'null') return null;
      if (stats.mode === 'rejected') throw Error('Test adapter refused');
      const fallback = stats.mode === 'fallback';
      return {
        info: {isFallbackAdapter:fallback}, isFallbackAdapter:fallback,
        limits: {
          maxStorageBuffersPerShaderStage:8, maxStorageTexturesPerShaderStage:4,
          maxTextureDimension2D:8192, maxComputeInvocationsPerWorkgroup:256,
          maxStorageBufferBindingSize:stats.mode === 'low-limits' ? 1024 : 134217728,
        },
        async requestDevice() {
          stats.devices++;
          throw Error('Unexpected device creation');
        },
      };
    },
  };
  Object.defineProperty(navigator, 'gpu', {get: () => stats.mode === 'disabled' ? undefined : gpu});
  const wasm = window.WebAssembly;
  Object.defineProperty(window, 'WebAssembly', {get: () => stats.mode === 'no-wasm' ? undefined : wasm});
}

await withBrowser(async tab => {
  const requests = [];
  const blocked = new Set();
  await tab.viewport(1280, 800);
  await tab.send('Network.enable');
  await tab.send('Network.setCacheDisabled', {cacheDisabled:true});
  tab.on('Network.requestWillBeSent', e => requests.push({id:e.requestId, path:new URL(e.request.url).pathname}));
  tab.on('Network.loadingFailed', e => {
    if (e.blockedReason === 'inspector') blocked.add(e.requestId);
  });
  const block = (...urls) => tab.send('Network.setBlockedURLs', {urls:['https://api.github.com/*', ...urls]});
  await block();
  await tab.send('Page.addScriptToEvaluateOnNewDocument', {source:'(' + instrument + ')()'});
  // A failed manifest, an early capability rejection and a blocked WASM
  // fetch can all show the same fallback. Identify the failed request itself.
  function checkBlocked(batch, asset) {
    const path = new URL(asset,base).pathname;
    assert(batch.some(r => r.path === path && blocked.has(r.id)), 'Expected CDP to block ' + path);
  }
  const wasm = batch => batch.filter(r => r.path.endsWith('.wasm')).map(r => r.path);
  const checkDocument = async () => {
    assert(await tab.eval(readable), 'The normal document must remain available');
    assert.equal(await tab.eval('__probe.devices'), 0, 'Unexpected device request');
    assert.equal(await tab.eval("new URLSearchParams(location.search).has('render')"), false);
  };
  await tab.open(base);
  await tab.waitFor("document.querySelector('#mode')?.onclick");
  await checkDocument();
  assert.equal(await tab.eval('__probe.adapters'), 0, 'Default navigation requested an adapter');
  assert.deepEqual(wasm(requests), [], 'Default navigation fetched a WASM module');

  await tab.open(new URL('?render=webgpu#content',base));
  await tab.waitFor('__probe.notices > 0');
  await checkDocument();
  assert.equal(await tab.eval('__probe.adapters'), 0, 'Unavailable API requested an adapter');
  assert.deepEqual(wasm(requests), [], 'Unavailable API still fetched a module');

  const failures = {manifest:'gpu/manifest.json', blocked:'gpu/runtime_bg.wasm'};
  const cases = ['disabled','no-wasm','null','rejected','fallback','low-limits',...Object.keys(failures)];
  for (const mode of cases) {
    const start = requests.length;
    if (failures[mode]) await block('*/' + failures[mode] + '*');
    const before = await tab.eval('({...__probe})');
    await tab.eval(`__probe.mode = "${mode}"; document.querySelector('#mode').click()`);
    await tab.waitFor(`__probe.notices > ${before.notices} && !document.querySelector('#mode[aria-busy="true"]')`);
    await checkDocument();
    assert.equal(await tab.eval('location.hash'), '#content', mode);
    assert.equal(await tab.eval('__probe.adapters'), before.adapters + Number(!['disabled','no-wasm'].includes(mode)), mode);
    const batch = requests.slice(start);
    if (failures[mode]) checkBlocked(batch,failures[mode]);
    else assert(!batch.some(r => r.path.endsWith('/gpu/manifest.json')), 'Unexpected manifest fetch for ' + mode);
    assert.deepEqual(wasm(batch), mode === 'blocked' ? [new URL(failures[mode],base).pathname] : [], mode);
  }

  // The docs provide real launchers for both demos. Test the early fallback,
  // then let their own loaders start with the WASM response blocked.
  await block('*.wasm*');
  await tab.open(new URL('docs/', base));
  for (const mode of ['disabled', 'blocked']) {
    for (const app of ['widgets', 'luminous']) {
      const selector = `[data-live="${app}"]`;
      const start = requests.length;
      await tab.eval(`__probe.mode = "${mode}"; document.querySelector('${selector}').click()`);
      await tab.waitFor(`document.querySelector('#viewer[open] .demo-fallback img')?.naturalWidth > 0`);
      assert(await tab.eval(`!document.querySelector('#stage iframe') &&
        document.querySelector('.demo-fallback a')?.hash === '#source' &&
        document.querySelector('.demo-fallback img').src === new URL(document.querySelector('${selector}').dataset.preview, location.href).href`));
      const batch = requests.slice(start);
      const binary = app === 'widgets' ? 'demos/widgets/gallery_bg.wasm' : 'demos/luminous/luminous_bg.wasm';
      if (mode === 'blocked') checkBlocked(batch,binary);
      else assert(!batch.some(r => r.path.includes('/demos/')), 'Unexpected demo request for ' + app);
      assert.deepEqual(wasm(batch), mode === 'blocked' ? [new URL(binary,base).pathname] : [], app);
      await tab.eval("document.querySelector('#viewer [data-close]').click()");
      await tab.waitFor("!document.querySelector('#viewer[open], #stage > *')");
      await checkDocument();
    }
  }
  console.log('Verified default and deep-link startup, ' + cases.length + ' rejected switches and both demo fallbacks.');
}, {args:['--disable-gpu']});
