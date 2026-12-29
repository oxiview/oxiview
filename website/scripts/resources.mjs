// The site and both demos have separate dependency roots. All paths in a
// release are relative, so the same build works at a nested deployment URL.
import {createHash} from 'node:crypto';
import {readFileSync,writeFileSync,existsSync,copyFileSync,readdirSync} from 'node:fs';
import {join,dirname,extname} from 'node:path';
import {brotliCompressSync,constants,gzipSync} from 'node:zlib';
import {symbols} from '../src/ui.mjs';
import {validateGraph} from '../src/loader.js';

const types={'.wasm':'application/wasm','.js':'text/javascript','.json':'application/json',
  '.ttf':'font/ttf','.otf':'font/otf','.png':'image/png'};
const hash=b=>createHash('sha256').update(b).digest('hex');

export function resources(out,images={}) {
  const nodes={};
  function add(key,path,phase,dependencies=[]){
    const bytes=readFileSync(join(out,path));
    nodes[key]={path,phase,dependencies,type:types[extname(path)],bytes:bytes.length,sha256:hash(bytes)};
  }
  add('editor','gpu/editor.js',2);
  const host=join(out,'gpu/browser.js');
  writeFileSync(host,readFileSync(host,'utf8').replace("'./editor.js'","'./editor.js?v="+nodes.editor.sha256+"'"));
  add('browser','gpu/browser.js',2,['editor']);
  add('runtime','gpu/runtime.js',2);
  add('module','gpu/runtime_bg.wasm',2);
  add('sans','assets/fonts/WebsiteSans.ttf',2);
  add('mono','assets/fonts/WebsiteMono.ttf',2);
  add('cjk','assets/fonts/WebsiteCJK.ttf',2);
  add('search','search.json',3);
  add('searchZh','zh/search.json',3);
  for(const [folder,name] of [['luminous','luminous'],['widgets','gallery']]){
    const base='demos/'+folder+'/';
    for(const suffix of ['.js','_bg.wasm'])add(folder+suffix,base+name+suffix,4);
    add(folder,base+'main.js',4,[folder+'.js',folder+'_bg.wasm']);
  }
  const coverage=readFileSync(join(out,'assets/fonts/coverage.txt'),'utf8');
  const revision=hash(JSON.stringify([nodes,images,symbols,coverage])).slice(0,16);
  for(const record of Object.values(nodes))record.revision=revision;
  const manifest={revision,nodes,images,symbols,coverage};
  validateGraph(manifest);
  writeFileSync(join(out,'gpu/manifest.json'),JSON.stringify(manifest));
  return revision;
}

export function compress(out){
  for(const file of readdirSync(out,{recursive:true})){
    if(!/\.(wasm|js|ttf|otf|css|json)$/.test(file))continue;
    const path=join(out,file),bytes=readFileSync(path);
    if(bytes.length<4000)continue;
    const old=join(dirname(out),'dist',file);
    const same=existsSync(old)&&readFileSync(old).equals(bytes);
    for(const suffix of ['.br','.gz']){
      if(same&&existsSync(old+suffix)){copyFileSync(old+suffix,path+suffix);continue}
      writeFileSync(path+suffix,suffix==='.br'
        ?brotliCompressSync(bytes,{params:{[constants.BROTLI_PARAM_QUALITY]:9}})
        :gzipSync(bytes,{level:9}));
    }
  }
}
