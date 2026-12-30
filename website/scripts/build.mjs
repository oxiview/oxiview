import {cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync, statSync, renameSync, readdirSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {dirname, join, resolve, relative} from 'node:path';
import {spawnSync} from 'node:child_process';
import {guide,glassResults} from './content.mjs';
import {prepareAssets} from './assets.mjs';
import {resources,compress} from './resources.mjs';
import {runtime} from './runtime.mjs';
import {linear} from '../content/linear.mjs';
import {luminous} from '../content/luminous.mjs';
import {examples} from '../content/examples.mjs';
import {layout} from '../src/layout.mjs';
import {catalog,detail} from '../src/catalog.mjs';
import {home} from '../src/home.mjs';
import {docs} from '../src/docs.mjs';
import {design} from '../src/design.mjs';
import {category,localized,route} from '../src/ui.mjs';

const site=fileURLToPath(new URL('../',import.meta.url));
const repoRoot=resolve(site,'..');
const out=join(site,'.stage-'+process.pid);
const dist=join(site,'dist');
const read=path=>readFileSync(join(repoRoot,path),'utf8');
const checking=process.argv.includes('--check');
const live=!checking&&!process.argv.includes('--static');
const items=[...luminous,...linear,...examples];
const repo=JSON.parse(read('website/content/repository.json'));
const reference={...guide(read),glass:glassResults(read)};
if(new Set(items.map(i=>i.id)).size!==items.length) throw Error('Duplicate case ID');
const fileFor = item=>item.rustSource || item.source;
const find=id=>{
  const item=items.find(i=>i.id===id);
  if(!item)throw Error('Missing case '+id);
  return item;
};
function write(path,body){
  mkdirSync(dirname(join(out,path)),{recursive:true});
  writeFileSync(join(out,path),body);
}
const copy=(a,b)=>cpSync(join(repoRoot,a),join(out,b),{recursive:true});
function newerThan(path,stamp){
  const state=statSync(path);
  if(state.isFile()) return state.mtimeMs>stamp;
  return readdirSync(path,{withFileTypes:true}).some(entry=>!entry.isSymbolicLink() && newerThan(join(path,entry.name),stamp));
}
function buildDemo(name,folder,module) {
  const dir='target/xtask/web/'+(folder==='widgets'?'':'luminous-precision/')+'dist';
  const wasm=join(repoRoot,dir,module+'_bg.wasm');
  const inputs=['Cargo.lock','Cargo.toml','crates','xtask/web/runner.mjs','examples/'+name];
  if(process.argv.includes('--force')||!existsSync(wasm)||inputs.some(p=>newerThan(join(repoRoot,p),statSync(wasm).mtimeMs))){
    console.log('Building the '+name+' WebGPU demo…');
    const run=spawnSync(process.execPath,['xtask/web/runner.mjs','build',name],{cwd:repoRoot,stdio:'inherit'});
    if(run.status!==0)throw Error('WebGPU build failed. Check the Rust and wasm-bindgen prerequisites or use npm run build:static.');
  }
  copy(dir,'demos/'+folder);
}
function build() {
  mkdirSync(out,{recursive:true});
  if(live){
    buildDemo('widget-gallery','widgets','gallery');
    buildDemo('luminous-precision','luminous','luminous');
    runtime(repoRoot, join(out,'gpu'));
    for(const file of ['mode.js','selection.js','projection.js','interaction.js','library-data.js','navigation.js'])copy('website/src/'+file,file);
    copy('website/src/loader.js','loader.js');
    copy('website/src/images.js','images.js');
  }
  copy('website/assets','assets');
  for (const license of ['LICENSE-MIT','LICENSE-APACHE']) copy(license,license+'.txt');
  for(const name of ['Inter.ttf','Inter-OFL.txt','JetBrainsMono.ttf','JetBrainsMono-OFL.txt']){
    copy('examples/luminous-precision/fonts/'+name,'assets/'+name);
  }
  copy('website/src/site.js','site.js');
  copy('website/src/glow.js','glow.js');
  copy('website/src/capability.js','capability.js');
  write('site.css',['base','home','library','glow'].map(s=>read('website/src/'+s+'.css')).join('\n'));
  write('.nojekyll','');
  for(const item of items){
    if(!existsSync(join(out,item.image))) throw Error('Missing preview '+item.image);
    for (const file of [fileFor(item), item.oxiSource].filter(Boolean)) {
      if(!/^(examples|crates)\/[\w/.-]+$/.test(file)||relative(repoRoot,resolve(repoRoot,file)).startsWith('..')) throw Error('Unexpected source '+file);
      write('source/'+file+'.txt',read(file));
    }
  }
  const assets=live?prepareAssets(out):{};
  function responsive(html,root){
    return html.replace(/<img ([^>]*?)src="([^"]+\.webp)"/g,(tag,before,path)=>{
      const asset=assets[path.slice(root.length)];
      if(!asset?.variants?.length)return tag;
      const choices=[...asset.variants,asset].map(v=>root+v.path+' '+v.width+'w');
      const sizes=before.includes('loading')||path.endsWith('alpine-ridge.webp')
        ?'(max-width: 650px) 90vw, (max-width: 1020px) 46vw, 400px':'(max-width: 960px) 90vw, 860px';
      return tag+' srcset="'+choices.join(', ')+'" sizes="'+sizes+'"';
    });
  }
  for(const zh of [false,true]){
    const locale=zh?'zh/':'';
    const t=(a,b)=>zh?b:a;
    const pages=new Map([['',home],['docs/',docs],['components/',ctx=>catalog(ctx,'components')],['examples/',ctx=>catalog(ctx,'examples')],['design/',design]]);
    for(const item of items) pages.set(route(item),ctx=>detail(ctx,item));
    const index=[];
    for (const [path,render] of pages){
      const depth=(locale+path).split('/').filter(Boolean).length;
      const root=depth?'../'.repeat(depth):'./';
      const ctx={zh,path,root,items,repo,t,...reference,live,find,fileFor,read,url:key=>root+locale+key};
      const page=render(ctx);
      write(locale+path+'index.html',responsive(layout(ctx,page),root));
      const item=items.find(i=>route(i)===path);
      index.push({
        href:locale+path,
        name:page.title||t('Overview','概览'),
        group:item?category(item.section,zh):'oxiview',
        keywords:item?[item.title,item.titleZh,item.id,item.group,item.groupZh].join(' '):path+' '+(page.desc||'')
      });
    }
    write(locale+'search.json',JSON.stringify(index));
  }
  if(checking){
    // Reuse the same output checks without publishing over a running preview.
    const run=spawnSync(process.execPath,[join(site,'scripts/check.mjs'),out],{stdio:'inherit'});
    if(run.error)throw run.error;
    if(run.status!==0)throw Error('Website content check failed');
    return;
  }
  if(live)resources(out,assets);
  compress(out);
  // Only replace a previously generated site once both language trees are complete.
  rmSync(dist,{recursive:true,force:true});
  renameSync(out,dist);
  console.log(`Built ${items.length} cases in English and Chinese in website/dist${live?' with both WebGPU demos':''}.`);
}
try{build()}finally{rmSync(out,{recursive:true,force:true})}
