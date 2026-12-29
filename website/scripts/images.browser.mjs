// Optional headless browser check for actual PNG/WebP decoding and straight-alpha delivery.
import {strict as assert} from 'node:assert';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {mkdirSync, mkdtempSync, readFileSync, rmSync} from 'node:fs';
import {createServer} from 'node:http';
import {homedir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {prepareAssets} from './assets.mjs';

const site = fileURLToPath(new URL('../', import.meta.url));
const chrome = process.env.CHROME || (process.platform === 'darwin'
  ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' : 'google-chrome');
const scratch = process.env.LINEAR_EXPORT_ROOT || join(homedir(), '.tmp');
mkdirSync(scratch, {recursive: true});
const profile = mkdtempSync(join(scratch, 'oxiview-images-'));
const key = 'assets/linear/get-started.webp';
const record = prepareAssets(site, {thumbnails: false})[key];
const html = `<!doctype html><html><meta charset="utf-8"><script type="module">
import {ImagePool} from './images.js';
async function check() {
  const alpha = 'assets/alpha.png', page = '${key}';
  const canvas = new OffscreenCanvas(2, 1);
  const rgba = new Uint8ClampedArray([255,0,0,128, 0,0,0,0]);
  canvas.getContext('2d').putImageData(new ImageData(rgba, 2, 1), 0, 0);
  const png = await canvas.convertToBlob({type:'image/png'});
  const manifest = {[alpha]:{width:2,height:1},[page]:${JSON.stringify(record)}};
  return new Promise((resolve,reject)=>{
    const result = {};
    const pool = new ImagePool({root: new URL('.',location.href),manifest,dpr:2,
      fetch: (url,opts)=>url.endsWith(alpha)?new Response(png):fetch(url,opts),
      onError:(_,e)=>reject(e),deliver(key,width,height,pixels){
        if (!pixels) return;
        if (key===alpha) result.alpha=Array.from(pixels);
        else result.page=[width,height,pixels.length];
        if (result.alpha && result.page) {
          pool.dispose();
          resolve(result);
        }
      }
    });
    pool.update([{key:alpha,width:2,height:1},{key:page,width:2060,height:5162}]);
  });
}
check().catch(e=>({error:String(e)})).then(result=>fetch('./report',{method:'POST',body:JSON.stringify(result)}));
</script></html>`;
let finish;
const complete = new Promise(resolve=>{finish=resolve});
const server = createServer((req,res)=>{
  if(req.url==='/check/')return res.writeHead(200,{'Content-Type':'text/html'}).end(html);
  if(req.url==='/check/images.js')return res.writeHead(200,{'Content-Type':'text/javascript'}).end(readFileSync(join(site,'src/images.js')));
  if(req.url==='/check/'+key)return res.writeHead(200,{'Content-Type':'image/webp'}).end(readFileSync(join(site,key)));
  if(req.url==='/check/report' && req.method==='POST'){
    let result='';
    req.on('data',chunk=>{if(result.length<1024)result+=chunk;});
    req.on('end',()=>{res.end();finish(result);});
    return;
  }
  res.writeHead(404).end();
});
server.listen(0,'127.0.0.1');
await once(server,'listening');
const proc=spawn(chrome,['--headless','--use-mock-keychain','--password-store=basic','--no-first-run','--disable-background-networking',
  '--user-data-dir='+profile,'http://127.0.0.1:'+server.address().port+'/check/'],{stdio:'ignore'});
const closed=once(proc,'close').catch(()=>{});
proc.on('error',e=>finish(JSON.stringify({error:e.message})));
const timeout=setTimeout(()=>finish('{"error":"Decode timed out"}'),15000);
try {
  const report=JSON.parse(await complete);
  if(report.error)throw Error(report.error);
  assert.deepEqual(report.alpha,[255,0,0,128,0,0,0,0]);
  const [w,h,bytes]=report.page;
  assert.ok(h<=4096 && w*h<=4194304 && h>w && bytes===4*w*h);
  console.log('Straight-alpha PNG and large WebP OK',report);
} finally {
  clearTimeout(timeout);
  server.closeAllConnections();
  server.close();
  proc.kill();
  await closed;
  rmSync(profile,{recursive:true,force:true});
}
