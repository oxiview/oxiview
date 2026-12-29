import {createServer} from 'node:http';
import {fileURLToPath} from 'node:url';
import {resolve,sep,extname} from 'node:path';
import {createReadStream,existsSync,statSync} from 'node:fs';

if(process.argv.includes('--build')) await import('./build.mjs');
const root=fileURLToPath(new URL('../dist/',import.meta.url));
if(!existsSync(root+'index.html')) throw Error('Run npm run build or npm run build:static first.');
const prefix=process.env.OXIVIEW_SITE_BASE||'/';
if(!/^\/(?:[\w-]+\/)*$/.test(prefix))throw Error('Use a directory such as /oxiview/ for OXIVIEW_SITE_BASE');
const port=Number(process.env.PORT||4173);
const types={html:'text/html',css:'text/css',js:'text/javascript',webp:'image/webp',svg:'image/svg+xml',ttf:'font/ttf',wasm:'application/wasm',txt:'text/plain',json:'application/json',otf:'font/otf'};
createServer((req,res)=>{
  const fail=(code)=>res.writeHead(code).end();
  if(!['GET','HEAD'].includes(req.method))return fail(405);
  try{
    const url=new URL(req.url,'http://localhost');
    if(!url.pathname.startsWith(prefix))return fail(404);
    const path=decodeURIComponent(url.pathname.slice(prefix.length-1));
    if(path.includes('\0') || path.includes('\\'))return fail(400);
    let file=resolve(root,'.'+path);
    if(file+sep!==root&&!file.startsWith(root))return fail(403);
    if(statSync(file).isDirectory()){
      if(!path.endsWith('/')){
        if(!/^\/[^/]/.test(url.pathname))return fail(400);
        return res.writeHead(301,{Location:url.pathname+'/'+url.search}).end();
      }
      file=resolve(file,'index.html');
    }
    const type=types[extname(file).slice(1)]||'application/octet-stream';
    const accepted=(req.headers['accept-encoding']||'').split(',').map(v=>v.trim()).filter(v=>!v.match(/;\s*q=0(?:\.0*)?$/)).map(v=>v.split(';')[0]);
    const encoding=accepted.includes('br')&&existsSync(file+'.br')?'br':
      accepted.includes('gzip')&&existsSync(file+'.gz')?'gzip':null;
    if(encoding){
      file+=encoding==='br'?'.br':'.gz';
      res.setHeader('Content-Encoding',encoding);
    }
    res.setHeader('Vary','Accept-Encoding');
    const stat=statSync(file);
    const etag='W/"'+stat.size+'-'+stat.mtimeMs+'"';
    res.setHeader('ETag',etag);
    if(req.headers['if-none-match']===etag)return res.writeHead(304).end();
    const immutable=/^[0-9a-f]{64}$/.test(url.searchParams.get('v')||'')||/(?:^|\/)assets\/thumbs\/[a-f0-9]{24}-/.test(url.pathname);
    res.writeHead(200,{'Content-Type':type+(type.startsWith('text/')?'; charset=utf-8':''),'Content-Length':stat.size,'Cache-Control':immutable?'public, max-age=31536000, immutable':'no-cache','X-Content-Type-Options':'nosniff'});
    if(req.method==='HEAD')return res.end();
    createReadStream(file).on('error',()=>res.destroy()).pipe(res);
  }catch(err){fail(err.code==='ENOENT'?404:400)}
}).listen(port,'127.0.0.1',()=>console.log('oxiview website · http://127.0.0.1:'+port+prefix));
