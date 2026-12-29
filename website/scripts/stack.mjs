// Run node website/scripts/stack.mjs with Chrome and cwebp installed.
// CHROME can override the executable. STACK_REVIEW optionally keeps the raw
// transparent PNGs and a static reference outside the published asset tree.
// Rust draws the moving strokes and the hover translations at runtime.
import {spawn, execFileSync} from 'node:child_process';
import {once} from 'node:events';
import {mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {homedir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {stack} from '../src/stack.mjs';

const output = fileURLToPath(new URL('../assets/stack/', import.meta.url));
const home = readFileSync(new URL('../src/home.css', import.meta.url), 'utf8');
const chrome = process.env.CHROME || (process.platform === 'darwin'
  ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
  : process.platform === 'win32' ? 'chrome.exe' : 'google-chrome');
const scratch = process.env.STACK_TEMP || join(homedir(), '.tmp', 'oxiview-stack');
const dpr = 2;
// Logical x, y, width, height relative to the original 720 x 530 SVG. The
// offsets keep the full cast shadows, including the area below the viewBox.
const layers = {
  grid: [-48, -16, 832, 592],
  traces: [-48, -16, 832, 592],
  base: [48, 184, 624, 424],
  middle: [0, 0, 720, 530],
  top: [48, -7, 624, 424],
};
// Preserve the thin isometric lines exactly. The foreground edges and logo
// need more color precision than the diffuse lighting behind the plates.
const quality = {traces: [67, 85], base: [89, 80], middle: [87, 85], top: [92, 84]};
const [left, top] = layers.grid;
const width = 832, height = 624;
const markup = `<!doctype html><style>${home}
  body { margin: 0; overflow: hidden; background: transparent; }
  .diagram { left: ${-left}px; top: ${-top}px; width:720px; height:530px; pointer-events:none; }
  .stack * { animation:none !important; transition:none !important; }
  .stack .trace,.stack .gleam { display:none !important; }
</style><div class="diagram">${stack()}</div>`;

// A private DevTools pipe keeps the exporter independent of running browsers,
// ports, network access, fonts and the local development server.
function protocol(browser) {
  const pending = new Map();
  let sequence = 0, buffer = '';
  browser.stdio[4].setEncoding('utf8').on('data', chunk => {
    buffer += chunk;
    let end;
    while ((end = buffer.indexOf('\0')) !== -1) {
      const reply = JSON.parse(buffer.slice(0, end));
      buffer = buffer.slice(end + 1);
      const request = pending.get(reply.id);
      if (!request) continue;
      pending.delete(reply.id);
      clearTimeout(request.timer);
      if (reply.error) request.reject(Error(reply.error.message));
      else request.resolve(reply.result);
    }
  });
  function abort(error) {
    for (const request of pending.values()) {
      clearTimeout(request.timer);
      request.reject(error);
    }
    pending.clear();
  }
  browser.on('error', abort);
  browser.on('exit', () => abort(Error('Headless Chrome exited early')));
  return (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = ++sequence;
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(Error('No response from Chrome for ' + method));
    }, 15000);
    pending.set(id, {resolve, reject, timer});
    browser.stdio[3].write(JSON.stringify({id, method, params, sessionId}) + '\0');
  });
}

// Runs in the isolated headless document. Visibility preserves the size of
// the SVG mask even when the base grid or the six wiring paths are hidden.
async function select(theme, layer) {
  document.documentElement.dataset.theme = theme;
  const svg = document.querySelector('.stack');
  const field = svg.querySelector(':scope > g[mask]');
  const groups = {
    grid: [field.firstElementChild, field.querySelector(':scope > g')],
    traces: [...field.querySelectorAll(':scope > path[stroke]:not(.trace)'),
      ...svg.querySelectorAll(':scope > circle, :scope > ellipse')],
    base: [svg.querySelector('.plate-0')],
    middle: [svg.querySelector('.plate-1')],
    top: [svg.querySelector('.plate-2')],
  };
  if (groups.traces.length !== 23) throw Error('Unexpected wiring in the stack SVG');
  for (const [name, nodes] of Object.entries(groups)) {
    for (const el of nodes) el.style.visibility = layer === name || layer === 'reference' ? 'visible' : 'hidden';
  }
  await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
}

async function exportLayers(profile) {
  const browser = spawn(chrome, [
    '--headless', '--remote-debugging-pipe', '--no-first-run', '--no-default-browser-check',
    '--use-mock-keychain', '--password-store=basic',
    '--disable-background-networking', '--disable-gpu', '--force-color-profile=srgb',
    '--user-data-dir=' + profile, 'about:blank',
  ], {stdio:['ignore','ignore','ignore','pipe','pipe']});
  const send = protocol(browser);
  try {
    const {targetId} = await send('Target.createTarget', {url:'about:blank'});
    const {sessionId} = await send('Target.attachToTarget', {targetId, flatten:true});
    const page = (method, params) => send(method, params, sessionId);
    await page('Emulation.setDeviceMetricsOverride', {width,height,deviceScaleFactor:dpr,mobile:false});
    await page('Emulation.setDefaultBackgroundColorOverride', {color:{r:0,g:0,b:0,a:0}});
    const {frameTree} = await page('Page.getFrameTree');
    await page('Page.setDocumentContent', {frameId:frameTree.frame.id, html:markup});
    for (const theme of ['dark','light']) {
      const captures = {...layers};
      if (process.env.STACK_REVIEW) captures.reference = [left, top, width, height];
      for (const [layer, [x,y,w,h]] of Object.entries(captures)) {
        const {exceptionDetails} = await page('Runtime.evaluate', {
          expression: `(${select.toString()})('${theme}','${layer}')`, awaitPromise:true,
        });
        if (exceptionDetails) throw Error(exceptionDetails.exception?.description || exceptionDetails.text);
        const {data} = await page('Page.captureScreenshot', {
          format:'png', clip:{x:x-left,y:y-top,width:w,height:h,scale:1},
        });
        const image = Buffer.from(data, 'base64');
        if (image.readUInt32BE(16) !== w*dpr || image.readUInt32BE(20) !== h*dpr || image[25] !== 6) {
          throw Error('Expected a transparent 2x RGBA layer for ' + layer);
        }
        const name = theme + '-' + layer;
        if (process.env.STACK_REVIEW) writeFileSync(join(process.env.STACK_REVIEW, name + '.png'),image);
        if (layer === 'reference') continue;
        const png = join(profile, name+'.png');
        writeFileSync(png,image);
        const encoding = layer === 'grid' ? ['-lossless','-q','92'] : [
          '-q', String(quality[layer][0]), '-alpha_q', String(quality[layer][1]), '-alpha_filter', 'best',
        ];
        execFileSync('cwebp', ['-quiet','-m','6',...encoding,'-metadata','none',png,'-o',join(output,name+'.webp')]);
      }
    }
  } finally {
    if (browser.pid && browser.exitCode === null && browser.signalCode === null) {
      const done = once(browser, 'exit');
      await send('Browser.close').catch(() => browser.kill());
      await done;
    }
  }
}

mkdirSync(scratch, {recursive:true});
mkdirSync(output, {recursive:true});
if (process.env.STACK_REVIEW) mkdirSync(process.env.STACK_REVIEW, {recursive:true});
const profile = mkdtempSync(join(scratch,'headless-'));
try {
  await exportLayers(profile);
} finally {
  rmSync(profile, {recursive:true,force:true});
}
