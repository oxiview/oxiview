// A private Chrome DevTools pipe and a disposable profile keep the probes
// independent of open browser windows, network ports and third-party clients.
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {mkdir, mkdtemp, rm} from 'node:fs/promises';
import {homedir} from 'node:os';
import {join} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';

const chrome = process.env.CHROME || (process.platform === 'darwin'
  ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
  : process.platform === 'win32' ? 'chrome.exe' : 'google-chrome');

function protocol(browser) {
  let next = 0, buffer = '', closed;
  const pending = new Map(), listeners = new Map();
  function abort(error) {
    closed = error;
    for (const {timer, reject} of pending.values()) {
      clearTimeout(timer);
      reject(error);
    }
    pending.clear();
  }
  browser.on('error', abort);
  browser.on('exit', () => abort(Error('Headless Chrome exited')));
  browser.stdio[3].on('error', abort);
  browser.stdio[4].on('error', abort).setEncoding('utf8').on('data', chunk => {
    buffer += chunk;
    let end;
    while ((end = buffer.indexOf('\0')) !== -1) {
      const message = JSON.parse(buffer.slice(0, end));
      buffer = buffer.slice(end + 1);
      if (message.method) {
        for (const fn of listeners.get(message.method) || []) fn(message.params, message.sessionId);
        continue;
      }
      const request = pending.get(message.id);
      if (!request) continue;
      clearTimeout(request.timer);
      pending.delete(message.id);
      if (message.error) request.reject(Error(request.method + ' failed. ' + message.error.message));
      else request.resolve(message.result);
    }
  });
  function send(method, params = {}, sessionId) {
    if (closed) return Promise.reject(closed);
    return new Promise((resolve, reject) => {
      const id = ++next;
      const timer = setTimeout(() => {
        pending.delete(id);
        reject(Error('No response from Chrome for ' + method));
      }, 30000);
      pending.set(id, {method, timer, resolve, reject});
      browser.stdio[3].write(JSON.stringify({id, method, params, sessionId}) + '\0');
    });
  }
  function on(method, fn) {
    if (!listeners.has(method)) listeners.set(method, new Set());
    listeners.get(method).add(fn);
    return () => listeners.get(method).delete(fn);
  }
  return {send, on};
}

async function createTab(cdp) {
  const {targetId} = await cdp.send('Target.createTarget', {url:'about:blank'});
  const {sessionId} = await cdp.send('Target.attachToTarget', {targetId, flatten:true});
  const send = (method, params) => cdp.send(method, params, sessionId);
  const on = (method, fn) => cdp.on(method, (event, id) => { if (id === sessionId) fn(event); });
  await send('Page.enable');
  await send('Runtime.enable');
  await send('Page.setLifecycleEventsEnabled', {enabled:true});

  async function evaluate(expression) {
    const {result, exceptionDetails} = await send('Runtime.evaluate', {
      expression, awaitPromise:true, returnByValue:true,
    });
    if (exceptionDetails) throw Error(exceptionDetails.exception?.description || exceptionDetails.text);
    return result.value;
  }
  async function waitFor(expression, timeout = 15000) {
    const end = performance.now() + timeout;
    do {
      if (await evaluate('Promise.resolve((' + expression + ')).then(Boolean)')) return;
      await sleep(40);
    } while (performance.now() < end);
    throw Error('Timed out waiting for ' + expression);
  }
  async function open(url) {
    // A previously loaded document may still report readyState=complete
    // while the new navigation is in flight. Match the new loader instead.
    const loaded = new Set();
    const remove = on('Page.lifecycleEvent', event => {
      if (event.name === 'load') loaded.add(event.loaderId);
    });
    try {
      const {loaderId, errorText} = await send('Page.navigate', {url:String(url)});
      if (errorText) throw Error('Could not load ' + url + '. ' + errorText);
      const end = performance.now() + 20000;
      while (loaderId && !loaded.has(loaderId)) {
        if (performance.now() > end) throw Error('Timed out loading ' + url);
        await sleep(25);
      }
    } finally { remove(); }
  }
  const viewport = (width, height, dpr = 1) => send('Emulation.setDeviceMetricsOverride',
    {width, height, deviceScaleFactor:dpr, mobile:false});
  const shot = async () => Buffer.from((await send('Page.captureScreenshot', {format:'png'})).data, 'base64');
  return {send, on, eval:evaluate, waitFor, open, viewport, shot};
}

export async function withBrowser(callback, options = {}) {
  const dir = join(homedir(), '.tmp', 'oxiview-browser');
  await mkdir(dir, {recursive:true});
  const profile = await mkdtemp(join(dir, 'test-'));
  const browser = spawn(chrome, [
    '--headless', '--remote-debugging-pipe', '--no-first-run', '--no-default-browser-check',
    '--disable-background-networking', '--force-color-profile=srgb',
    '--use-mock-keychain', '--password-store=basic',
    ...(options.args || []), '--user-data-dir=' + profile, 'about:blank',
  ], {stdio:['ignore','ignore','ignore','pipe','pipe']});
  const cdp = protocol(browser);
  try {
    return await callback(await createTab(cdp));
  } finally {
    if (browser.pid && browser.exitCode === null && browser.signalCode === null) {
      const done = once(browser, 'exit');
      const watchdog = setTimeout(() => browser.kill('SIGKILL'), 3000);
      try {
        await cdp.send('Browser.close').catch(() => browser.kill());
        await done;
      } finally { clearTimeout(watchdog); }
    }
    await rm(profile, {recursive:true, force:true, maxRetries:5});
  }
}
