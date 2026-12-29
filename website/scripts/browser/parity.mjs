// node website/scripts/browser/parity.mjs <local-site-url> <outside-output-dir> [--full]
// One disposable browser, bounded batches of same-document history changes. Only the
// comparison samples need PNG readback. The route sweep uses submission data.
import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import {mkdir, realpath, writeFile} from 'node:fs/promises';
import {isAbsolute, join, relative, resolve, sep} from 'node:path';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';
import {examples} from '../../content/examples.mjs';
import {linear} from '../../content/linear.mjs';
import {luminous} from '../../content/luminous.mjs';
import {route} from '../../src/ui.mjs';
import {withBrowser} from './chrome.mjs';
import {review} from './review.mjs';

const [address, directory, flag, ...extra] = process.argv.slice(2);
assert(address && directory && (!flag || flag === '--full') && !extra.length,
  'Usage: node website/scripts/browser/parity.mjs <baseurl> <outputDir> [--full]');
const full = flag === '--full';
const base = new URL(address);
assert(['http:', 'https:'].includes(base.protocol) && ['127.0.0.1','localhost','[::1]'].includes(base.hostname)
  && !base.username && !base.password, 'A loopback site is required for the fixed animation clock');
if (!base.pathname.endsWith('/')) base.pathname += '/';
base.search = base.hash = '';
const workspace = fileURLToPath(new URL('../../../', import.meta.url));
function outside(path) {
  const tail = relative(workspace, path);
  assert(isAbsolute(tail) || tail === '..' || tail.startsWith('..' + sep),
    'Choose a review directory outside the repository');
}
outside(resolve(directory));
await mkdir(directory, {recursive:true});
const output = await realpath(directory);
outside(output);
const run = promisify(execFile);
await run('magick', ['-version']);

const frameTime = 1.25;
const pages = ['', 'docs/', 'design/', 'components/', 'examples/'];
const all = [...pages, ...[...linear, ...luminous, ...examples].map(route)];
assert.equal(new Set(all).size, all.length, 'Duplicate page in the catalog');
assert(all.length >= 90, 'Incomplete catalog');
const smoke = [...pages, 'components/button/', 'components/border-trail/',
  'examples/example-luminous-precision/', 'examples/example-widget-gallery/'];
const paths = full ? all : smoke;
const desktop = [1440, 920, 1];
const screens = [[320,720], [390,844], [768,1024], [1024,768], [1440,920]];
const subjects = ['docs/', 'design/', 'components/', 'examples/', 'components/button/',
  'examples/example-luminous-precision/', 'components/border-trail/', 'components/text-field/'];
const modes = [['en','dark'], ['zh','light'], ['en','light'], ['zh','dark']];
const report = {
  base:base.href, full, frameTime, expected:paths.length * modes.length,
  pages:[], comparisons:[], errors:[],
};
const started = performance.now();
const save = () => writeFile(join(output, 'report.json'), JSON.stringify(report, null, 2)+'\n');

function samples(index) {
  // Every full cohort includes both DPRs at every width. Pin one desktop
  // and one phone home page, rotating the other eight routes between sizes.
  const matrix = screens.flatMap(([w,h]) => [1,2].map(dpr => [w,h,dpr]));
  const quick = [[8,6], [3,1], [8,5], [3,4]];
  const secondary = ['components/button/', 'docs/', 'design/', 'examples/'];
  let next = index * 2;
  const chosen = full ? matrix.map((_, i) => i) : quick[index];
  return chosen.map((i, n) => {
    const [width,height,dpr] = matrix[i];
    const path = full ? (i === 8 || i === 3 ? '' : subjects[next++ % subjects.length])
      : (n === 0 ? '' : secondary[index]);
    assert(all.includes(path), 'Unknown comparison page ' + path);
    const stem = [...modes[index], path.slice(0,-1).replaceAll('/','-') || 'home',
      width+'x'+height+'@'+dpr+'x'].join('-');
    return {path,width,height,dpr,stem};
  });
}

function destination(language, path, gpu) {
  const url = new URL((language === 'zh' ? 'zh/' : '') + path, base);
  url.searchParams.set('time', String(frameTime));
  if (gpu) url.searchParams.set('render', 'webgpu');
  return url;
}

function setupDocument(theme) {
  // Only a temporary profile is used. Keep the same repository metadata
  // throughout the comparison even if the public GitHub count changes.
  localStorage.setItem('oxi-theme', theme);
  history.scrollRestoration = 'manual';
}

// Executed in the page. Pause all animations after the fonts and visible
// images have resolved, preserving their authored delays and timing curves.
async function settleWeb({width, height, dpr, theme, language, time}) {
  const next = () => new Promise(requestAnimationFrame);
  await document.fonts.ready;
  await next();
  const visible = Array.from(document.images).filter(image => {
    const r = image.getBoundingClientRect();
    return r.width && r.height && r.bottom > 0 && r.top < innerHeight;
  });
  await Promise.all(visible.map(image => image.decode()));
  for (const animation of document.getAnimations()) {
    animation.pause();
    animation.currentTime = time * 1000;
  }
  await next();
  await next();
  const html = document.documentElement;
  if (html.dataset.render === 'webgpu' || !document.querySelector('main h1')
      || html.dataset.theme !== theme || !html.lang.startsWith(language)
      || innerWidth !== width || innerHeight !== height || devicePixelRatio !== dpr) {
    throw Error('Unexpected Web page state at ' + location.href);
  }
}

// A path is site-relative without the language prefix. Each transition must
// commit a new frame. A resize necessarily redraws, but does not change paths.
async function settleGPU({path,width,height,dpr,theme,language,first}) {
  const before = window.oxiMetrics();
  const changing = !first && before.path !== path;
  const baseline = changing ? before.submissions : 0;
  if (changing) await window.oxiNavigate(path);
  const deadline = performance.now() + 7000;
  let stable = 0, state;
  do {
    await new Promise(requestAnimationFrame);
    const html = document.documentElement;
    const m = window.oxiMetrics();
    const canvas = document.querySelector('canvas.website-surface');
    if (html.dataset.render !== 'webgpu' || !m || !canvas) throw Error('Lost the WebGPU surface');
    const box = canvas.getBoundingClientRect();
    state = {path:m.path, submissions:m.submissions, hits:m.hits,
      width:canvas.width, height:canvas.height, dpr:devicePixelRatio,
      images:m.images?.visible, pending:m.images?.inFlight};
    if (m.errors?.length || m.images?.errors || m.images?.failed || m.device?.lost) {
      throw Error('Rendering failure ' + JSON.stringify(m));
    }
    const ready = html.dataset.theme === theme && html.lang.startsWith(language)
      && m.path === path && Number.isInteger(m.hits) && m.hits > 0 && m.submissions > baseline
      && m.images?.inFlight === 0 && innerWidth === width && innerHeight === height
      && Math.abs(box.width - html.clientWidth) <= 1 && Math.abs(box.height - height) <= 1
      && canvas.width === html.clientWidth*dpr && canvas.height === height*dpr && devicePixelRatio === dpr;
    // A final image delivery can invalidate the frame during this same turn.
    stable = ready ? stable+1 : 0;
    if (stable >= 2) return state;
  } while (performance.now() < deadline);
  throw Error('Frame failed to settle ' + JSON.stringify(state));
}

async function capture(tab, sample, mode) {
  const png = await tab.shot();
  const file = sample.stem + '.' + mode + '.png';
  assert.equal(png.readUInt32BE(16), sample.width * sample.dpr, file + ' width');
  assert.equal(png.readUInt32BE(20), sample.height * sample.dpr, file + ' height');
  await writeFile(join(output, file), png);
  return file;
}

async function difference(pair) {
  // ImageMagick returns the absolute differences as 8-bit sRGB channel
  // values. No threshold, crop or alignment is applied to the saved diff.
  const diff = pair.stem + '.diff.png';
  const pixels = pair.width * pair.height * pair.dpr ** 2;
  const {stdout} = await run('magick', [
    '-limit','thread','2',join(output,pair.web),join(output,pair.webgpu),
    '-alpha','off','-colorspace','sRGB','-compose','difference','-composite',
    '-depth','8','-strip','-define','png:compression-level=2',
    '-write',join(output,diff),'rgb:-',
  ], {encoding:'buffer', maxBuffer:pixels*3+65536, env:{...process.env,MAGICK_TEMPORARY_PATH:output}});
  assert.equal(stdout.length,pixels*3,'Unexpected RGB data for '+pair.stem);
  let absolute = 0, squared = 0, above16 = 0, peak = 0;
  for (let i = 0; i < stdout.length; i += 3) {
    const r = stdout[i], g = stdout[i+1], b = stdout[i+2];
    absolute += r + g + b;
    squared += r*r + g*g + b*b;
    const max = Math.max(r,g,b);
    if (max > 16) above16++;
    peak = Math.max(peak,max);
  }
  return {diff, mae:absolute/stdout.length, rmse:Math.sqrt(squared/stdout.length),
    peak, fractionAbove16:above16/pixels};
}

function watchErrors(tab) {
  const note = reason => report.errors.push({at:report.current, reason});
  tab.on('Log.entryAdded', ({entry}) => {
    if ((entry.level === 'error' && entry.source !== 'network') || /throttling navigation/i.test(entry.text)) note(entry.text);
  });
  tab.on('Runtime.exceptionThrown', ({exceptionDetails:e}) => note(e.exception?.description || e.text));
  tab.on('Runtime.consoleAPICalled', ({type,args}) => {
    const message = args.map(a => a.value ?? a.description).join(' ');
    if (type === 'error' || type === 'assert' || /Failed image|Keeping Web mode|WebGPU validation/i.test(message)) {
      note(message);
    }
  });
  tab.on('Network.responseReceived', ({response}) => {
    if (response.url.startsWith(base.href) && response.status >= 400) note(response.status+' '+response.url);
  });
}

async function verify(tab) {
  report.current = 'Startup';
  watchErrors(tab);
  await tab.send('Log.enable');
  await tab.send('Network.enable');
  await tab.send('Network.setBlockedURLs', {urls:['https://api.github.com/*']});
  for (const [index, [language, theme]] of modes.entries()) {
    const cohort = {language, theme, time:frameTime};
    const samplesHere = samples(index);
    const {identifier} = await tab.send('Page.addScriptToEvaluateOnNewDocument',
      {source:'('+setupDocument.toString()+')('+JSON.stringify(theme)+')'});
    const evaluate = (fn, args) => tab.eval('('+fn.toString()+')('+JSON.stringify({...cohort,...args})+')');
    for (const sample of samplesHere) {
      report.current = sample.stem + ' Web';
      await tab.viewport(sample.width, sample.height, sample.dpr);
      await tab.open(destination(language,sample.path,false));
      await evaluate(settleWeb,sample);
      sample.web = await capture(tab,sample,'web');
    }
    report.current = language+' '+theme+' WebGPU startup';
    await tab.viewport(...desktop);
    await tab.open(destination(language,'',index !== 0));
    if (index === 0) {
      await tab.waitFor('document.querySelector("#mode")?.onclick');
      await tab.eval('document.querySelector("#mode").click()');
    }
    await tab.waitFor(`document.documentElement.dataset.render === 'webgpu' &&
      typeof window.oxiNavigate === 'function' && typeof window.oxiMetrics === 'function'`,25000);
    const [width,height,dpr] = desktop;
    for (const [pageIndex,path] of paths.entries()) {
      // Browsers rate-limit history writes. Start a new document for each
      // batch and verify deep linking as well as in-session navigation.
      if(pageIndex && pageIndex%30===0){
        await tab.open(destination(language,path,true));
        await tab.waitFor('window.oxiMetrics?.()?.readyAt && window.oxiNavigate');
      }
      report.current = language+' '+theme+' '+(path || '/');
      const began = performance.now();
      const state = await evaluate(settleGPU,{path,width,height,dpr,first:path === ''});
      report.pages.push({...cohort,...state,ms:Math.round(performance.now()-began)});
    }
    for (const sample of samplesHere) {
      report.current = sample.stem + ' WebGPU';
      await tab.viewport(sample.width,sample.height,sample.dpr);
      await evaluate(settleGPU,sample);
      sample.webgpu = await capture(tab,sample,'webgpu');
      report.comparisons.push({...cohort,...sample});
    }
    await tab.send('Page.removeScriptToEvaluateOnNewDocument',{identifier});
    console.log(language,theme,paths.length,'routes and',samplesHere.length,'image pairs');
    await save();
  }
}

try {
  await withBrowser(verify, {args:['--hide-scrollbars']});
  // Run comparisons after the browser closes to avoid competing with painting.
  for (const pair of report.comparisons) {
    report.current = pair.stem+' difference';
    Object.assign(pair, await difference(pair));
  }
  delete report.current;
  assert.equal(report.pages.length,report.expected);
  assert.equal(report.comparisons.length,full ? 40 : 8);
  assert.equal(report.errors.length,0,'Browser errors recorded in report.json');
  await review(output,report);
  console.log('Checked', report.pages.length, 'WebGPU pages. Review the differences in', output);
} catch (error) {
  report.failure = [report.current,error.message].filter(Boolean).join(' · ');
  throw error;
} finally {
  report.elapsedSeconds = (performance.now()-started)/1000;
  await save();
}
