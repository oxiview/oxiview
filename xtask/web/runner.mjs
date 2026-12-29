// Opt-in local runner. The exported app never depends on the test server.
import {mkdir, mkdtemp, copyFile, readFile, readdir, writeFile, cp, rename, rm} from 'node:fs/promises';
import {resolve, join, extname, basename} from 'node:path';
import {spawnSync, spawn} from 'node:child_process';
import {createServer} from 'node:http';
import {randomUUID} from 'node:crypto';
import {existsSync} from 'node:fs';
import {homedir, release, cpus} from 'node:os';
import {once} from 'node:events';

const mode=process.argv[2], app=process.argv[3] ?? 'widget-gallery';
const luminous=app==='luminous-precision';
const probes=['verify','smoke'].includes(mode);
const root=resolve('target/xtask/web',luminous?'luminous-precision':'');
// Never replace the deployable site with an instrumented build.
const dist=join(root,probes?'probe-dist':'dist');
const target='wasm32-unknown-unknown', profile=mode==='debug'?'debug':'release';
const cargo=process.env.CARGO || 'cargo';
function run(command,args,env=process.env) {
  const result=spawnSync(command,args,{env,encoding:'utf8',maxBuffer:32<<20});
  if (result.error || result.status!==0) {
    const diagnostics=result.stdout?.split('\n').filter(l=>l.includes('"compiler-message"')).map(l=>JSON.parse(l).message.rendered).join('\n');
    throw Error(result.error?.message || diagnostics || result.stderr || result.stdout);
  }
  return result.stdout.trim();
}
async function copyAssets(temp){
  if(luminous){
    const fonts=join('examples',app,'fonts');
    for(const name of await readdir(fonts)){
      if(/(?:OFL.*\.txt|\.ttf)$/.test(name))await copyFile(join(fonts,name),join(temp,name));
    }
    await cp(join('examples',app,'src/gallery_view/art'),join(temp,'art'),{recursive:true});
  }else{
    const noto='crates/oxiview-text/tests/fonts';
    for(const name of ['NotoSans.ttf','NotoSans-OFL.txt'])await copyFile(join(noto,name),join(temp,name));
    for(const name of ['EditingFixture.otf','OFL.txt']){
      await copyFile(join('examples/markdown-editor-oxi/tests/fonts',name),join(temp,name));
    }
  }
}
async function build(){
  if(app!=='widget-gallery' && !(luminous && ['build','debug'].includes(mode)))throw Error('Unsupported web target: '+app);
  await mkdir(root,{recursive:true});
  const lock=await readFile('Cargo.lock','utf8');
  const version=/name = "wasm-bindgen"\nversion = "([^"]+)"/.exec(lock)?.[1];
  const local=join(homedir(),'.local','share','oxiview','wasm-bindgen-cli-'+version,'bin',process.platform==='win32'?'wasm-bindgen.exe':'wasm-bindgen');
  const bindgen=process.env.WASM_BINDGEN || (existsSync(local)?local:'wasm-bindgen');
  if(!version || run(bindgen,['--version'])!=='wasm-bindgen '+version)throw Error('Set WASM_BINDGEN to the path of wasm-bindgen '+version);
  const flags=['--locked','--target',target,'-p',app];
  if(probes)flags.push('--features','web-probes');
  const tree=run(cargo,['tree',...flags,'-e','normal,features']);
  await writeFile(join(root,'target-tree.txt'),tree+'\n');
  if(/oxiview-(?:render-cpu|platform-headless)|notify v|parley feature "system"/.test(tree))throw Error('Desktop dependency in WASM tree');
  // Vello's strip rasterizer dispatches to the WASM SIMD kernel at compile
  // time. Scope it to the showcase target and respect explicit build flags.
  const env={...process.env};
  if(profile==='release'){
    // Scope size optimization to browser artifacts, leaving desktop profiles intact.
    env.CARGO_PROFILE_RELEASE_OPT_LEVEL ??= 's';
    env.CARGO_PROFILE_RELEASE_LTO ??= 'thin';
    env.CARGO_PROFILE_RELEASE_CODEGEN_UNITS ??= '1';
  }
  if(luminous && profile==='release'){
    env.CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS ??= '-C target-feature=+simd128';
  }
  const log=run(cargo,['build',...flags,'--lib','--message-format=json',...(profile==='release'?['--release']:[])],env);
  const artifact=app.replaceAll('-','_')+'.wasm';
  const wasm=log.split('\n').flatMap(line=>JSON.parse(line).filenames??[]).find(f=>basename(f)===artifact);
  if(!wasm)throw Error('Missing library artifact: '+artifact);
  const temp=await mkdtemp(join(root,'stage-'));
  try {
    run(bindgen,[wasm,'--target','web','--out-name',luminous?'luminous':'gallery','--out-dir',temp,'--no-typescript',...(profile==='release'?['--remove-name-section']:[])]);
    await cp(join('examples',app,'web'),temp,{
      recursive:true,
      filter:path=>probes||!['counter.js','performance.js','checks.js'].includes(basename(path)),
    });
    for (const name of ['editor.js','browser.js']) await copyFile(join('crates/oxiview-platform-web',name),join(temp,name));
    await copyAssets(temp);
    await rm(dist,{recursive:true,force:true});
    await rename(temp,dist);
  } finally {await rm(temp,{recursive:true,force:true});}
  console.log('Exported '+dist);
  return {rust:run('rustc',['--version']),bindgen:version,profile,revision:run('git',['rev-parse','HEAD']),dirty:!!run('git',['status','--porcelain']),os:process.platform+' '+release()+' '+process.arch,cpu:cpus()[0]?.model};
}
async function verify(meta){
  const smoke=mode==='smoke';
  if(smoke && process.env.OXIVIEW_CONFIRMED!=='1')throw Error('Desktop readiness confirmation is required');
  const chrome=process.env.CHROME || (process.platform==='darwin'?'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome':'google-chrome');
  const token=randomUUID(), base='/gallery-'+token+'/', mime={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.ttf':'font/ttf','.otf':'font/otf'};
  const files={}, requests=[];
  let done;
  const received=new Promise(ok=>{done=ok});
  const server=createServer(async(req,res)=>{
    try{
      const path=new URL(req.url,'http://localhost').pathname;
      if(!path.startsWith(base)) {res.writeHead(404).end();return}
      if(req.method==='POST' && path===base+'result'){
        let raw='';for await(const chunk of req){raw+=chunk;if(raw.length>2e6)throw Error('Oversize report')}
        const result=JSON.parse(raw);res.end('ok');done(result);return;
      }
      const name=path.slice(base.length)||'index.html';
      if(!/^[a-zA-Z0-9_.-]+$/.test(name))throw Error('invalid asset path');
      const data=await readFile(join(dist,name));files[name]=data.length;requests.push(name);
      res.writeHead(200,{'Content-Type':mime[extname(name)]||'text/plain','Content-Length':data.length,'Cache-Control':'no-store'}).end(data);
    }catch {res.writeHead(404).end()}
  });
  const scratch=join(homedir(),'.tmp','codex-oxiview-web');
  await mkdir(scratch,{recursive:true});const userData=await mkdtemp(join(scratch,'profile-'));
  server.listen(0,'127.0.0.1'); await once(server,'listening');
  const url='http://127.0.0.1:'+server.address().port+base+'?'+mode;
  const proc=spawn(chrome,[...smoke?[]:['--headless'],'--no-first-run','--use-mock-keychain','--password-store=basic','--no-default-browser-check','--disable-background-networking','--window-size=1280,720','--force-device-scale-factor=1','--user-data-dir='+userData,'--app='+url],{stdio:['ignore','ignore','pipe']});
  let diagnostics='';proc.stderr.on('data',b=>diagnostics=(diagnostics+b).slice(-4000));
  proc.on('error',e=>done({error:e.message}));proc.once('exit',code=>done({error:'Browser closed: '+code}));
  const timer=setTimeout(()=>done({error:'Browser timed out'}),smoke?300000:150000);
  try {
    const data=await received;
    const report={...meta,mode,files,requests,...data};
    if (data.error) report.diagnostics=diagnostics;
    await writeFile(join(root,'report.json'),JSON.stringify(report,null,2)+'\n');
    console.log(JSON.stringify(data).slice(0,2000));
    if(!data.pass || data.error) process.exitCode=1;
  }finally{
    clearTimeout(timer);server.closeAllConnections();server.close();
    if(proc.pid && proc.exitCode===null){
      const exit=once(proc,'exit');proc.kill();const watchdog=setTimeout(()=>proc.kill('SIGKILL'),4000);
      await exit;clearTimeout(watchdog);
    }
    await rm(userData,{recursive:true,force:true,maxRetries:5,retryDelay:100});
  }
}
try{
  const meta=await build();
  if(probes)await verify(meta);
}catch(error){console.error(error.message);process.exitCode=2;}
