export function validateGraph({revision,nodes}) {
  const visiting=new Set(),done=new Set();
  function visit(key){
    const item=nodes[key];
    if(!Object.hasOwn(nodes,key)||!revision||item.revision!==revision)throw Error('Unmatched release '+key);
    if(visiting.has(key))throw Error('Dependency cycle '+key);
    if(!/^[\w./-]+$/.test(item.path)||item.path.startsWith('/')||item.path.includes('..')||
       !/^[a-f0-9]{64}$/.test(item.sha256)||!Number.isSafeInteger(item.bytes)||item.bytes<1||
       ![2,3,4].includes(item.phase))throw Error('Invalid resource '+key);
    if(done.has(key))return;
    visiting.add(key);
    for(const dep of item.dependencies){
      visit(dep);
      if(nodes[dep].phase>item.phase)throw Error('Dependency crosses a later phase');
    }
    visiting.delete(key);
    done.add(key);
  }
  Object.keys(nodes).forEach(visit);
}

export function ordered(root,manifest,signal,load=fetch){
  validateGraph(manifest);
  let phase=1;
  const tasks=new Map();
  function url(key){
    const record=manifest.nodes[key];
    const result=new URL(record.path,root);
    result.searchParams.set('v',record.sha256);
    return result;
  }
  function request(key){
    const record=manifest.nodes[key];
    if(!record||record.phase>phase)throw Error('Resource not eligible '+key);
    if(!tasks.has(key)){
      const job=Promise.all(record.dependencies.map(request)).then(async()=>{
        signal.throwIfAborted();
        if(record.type==='text/javascript')return import(url(key).href);
        const integrity='sha256-'+btoa(String.fromCharCode(...record.sha256.match(/../g).map(h=>parseInt(h,16))));
        const response=await load(url(key),{signal,integrity});
        const mime=response.headers.get('Content-Type')?.split(';')[0];
        if(!response.ok||record.type!==mime)throw Error('Invalid response for '+record.path);
        return response;
      });
      tasks.set(key,job);
    }
    return tasks.get(key);
  }
  return {
    begin(next){
      if(next!==phase+1||next>4)throw Error('Invalid load phase');
      phase=next;
    },
    request,url
  };
}

export async function loadSite(root,signal) {
  const response=await fetch(new URL('gpu/manifest.json',root),{cache:'no-cache',signal});
  if(!response.ok)throw Error('Missing website manifest');
  const manifest=await response.json();
  const loader=ordered(root,manifest,signal);
  loader.begin(2);
  const bindings=Promise.all([loader.request('runtime'),loader.request('module')]).then(async ([api,module])=>{
    const start=performance.now();
    await api.default({module_or_path:module});
    return {api,compileMs:performance.now()-start};
  });
  const fonts=document.documentElement.lang==='zh-CN'?['sans','mono','cjk']:['sans','mono'];
  const [{api,compileMs},{attach},faces]=await Promise.all([
    bindings,loader.request('browser'),
    Promise.all(fonts.map(async key=>new Uint8Array(await (await loader.request(key)).arrayBuffer())))
  ]);
  signal.throwIfAborted();
  return {api,attach,faces,loader,manifest,compileMs};
}
