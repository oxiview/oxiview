// Compile a third independent browser application without changing the native profile.
import {spawnSync} from 'node:child_process';
import {join, basename} from 'node:path';
import {homedir} from 'node:os';
import {readFileSync, existsSync, mkdirSync, copyFileSync} from 'node:fs';

export function runtime(root, out) {
  const run=(exe,args)=>{
    const p=spawnSync(exe,args,{cwd:root,encoding:'utf8',maxBuffer:32<<20});
    if(p.error || p.status!==0){
      const diagnostics=p.stdout?.split('\n').filter(l=>l.includes('"compiler-message"')).map(l=>JSON.parse(l).message.rendered).join('\n');
      throw Error(p.error?.message||diagnostics||p.stderr||p.stdout);
    }
    return p.stdout.trim();
  };
  const version=/name = "wasm-bindgen"\nversion = "([^"]+)"/.exec(readFileSync(join(root,'Cargo.lock'),'utf8'))?.[1];
  const local=join(homedir(),'.local','share','oxiview','wasm-bindgen-cli-'+version,'bin',process.platform==='win32'?'wasm-bindgen.exe':'wasm-bindgen');
  const cli=process.env.WASM_BINDGEN || (existsSync(local)?local:'wasm-bindgen');
  if(!version||run(cli,['--version'])!=='wasm-bindgen '+version)throw Error('Required wasm-bindgen '+version);
  const args=['--locked','--target','wasm32-unknown-unknown','-p','oxiview-site'];
  const tree=run(process.env.CARGO||'cargo',['tree',...args,'-e','normal,features']);
  if(/oxiview-(?:render-cpu|platform-headless|luminous)|notify v|parley feature "system"/.test(tree))throw Error('Unexpected site dependency');
  const log=run(process.env.CARGO||'cargo',['build',...args,'--profile','website','--lib','--message-format=json']);
  const wasm=log.split('\n').flatMap(line=>JSON.parse(line).filenames??[]).find(f=>basename(f)==='oxiview_site.wasm');
  if(!wasm)throw Error('Missing website artifact');
  mkdirSync(out,{recursive:true});
  run(cli,[wasm,'--target','web','--out-name','runtime','--out-dir',out,'--no-typescript','--remove-name-section']);
  for(const file of ['browser.js','editor.js'])copyFileSync(join(root,'crates/oxiview-platform-web',file),join(out,file));
}
