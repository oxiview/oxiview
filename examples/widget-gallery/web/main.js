import init,* as api from './gallery.js';
import {attach,liveSessions,reportDemo} from './browser.js';

const canvas=document.getElementById('gallery');
// Only the loopback runner may request diagnostics. A static deployment
// never posts measurements or editor state.
const probe=typeof api.boot_probe==='function' && location.hostname==='127.0.0.1' && /^\/gallery-[a-f0-9-]+\/$/.test(location.pathname)
    && ['?verify','?smoke'].includes(location.search);
const report={browser:navigator.userAgent,secure:isSecureContext,dpr:devicePixelRatio,errors:[],tests:[]};
let finished=false;
async function finish(data){
    if(finished)return;
    finished=true;
    if(probe)await fetch('./result',{method:'POST',body:JSON.stringify(data)});
    else if(data.error){document.title='Widget Gallery · '+data.error;console.error(data.error);}
}
function fail(error){reportDemo('failed');finish({...report,error:String(error?.stack||error)});}
addEventListener('error',e=>{report.errors.push(e.message);fail(e.error||e.message);});
addEventListener('unhandledrejection',e=>{report.errors.push(String(e.reason));fail(e.reason);});
async function font(file){
    const response=await fetch(new URL(file,import.meta.url));
    if(!response.ok)throw Error('Missing font '+file);
    return new Uint8Array(await response.arrayBuffer());
}
let fonts;
async function mount(target,options={}){
    const [latin,cjk]=await fonts;
    const mode=options.counter?'counter':options.large?'performance':probe?'replay':'gallery';
    return attach(target,(id,current)=>api.start(target.id,id,latin,cjk,mode,current),{onError:fail,...options});
}
// A unique serving path and no-store responses isolate each run. Reload the
// whole module graph to include navigation, font download and device startup.
async function coldStart(){
    const key=location.pathname+'cold';
    const loads=JSON.parse(sessionStorage.getItem(key)||'[]');
    if(loads.length===5){
        report.coldLoads=loads;
        sessionStorage.removeItem(key);
        return false;
    }
    const session=await mount(canvas);
    try{
        const deadline=performance.now()+15000;
        while(!session.stats.submissions || session.device().pendingValidation!==0){
            if(performance.now()>deadline)throw Error('Cold start timed out');
            await new Promise(resolve=>setTimeout(resolve,10));
        }
        const entries=[...performance.getEntriesByType('navigation'), ...performance.getEntriesByType('resource')];
        const assets=entries.map(entry=>({
            name:new URL(entry.name).pathname.split('/').at(-1)||'index.html',
            rawBytes:entry.decodedBodySize,
            transferredBytes:entry.transferSize,
        }));
        loads.push({firstSubmitMs:session.stats.lastSubmit,deviceMs:session.device().deviceMs,
            fontMs:report.fontMs,assets});
    }finally{
        session.dispose();
    }
    sessionStorage.setItem(key,JSON.stringify(loads));
    location.reload();
    return true;
}
async function launch(){
    const start=performance.now();
    fonts=Promise.all([font('./NotoSans.ttf'),font('./EditingFixture.otf')]).then(files=>{
        report.fontMs=performance.now()-start;
        return files;
    });
    await init();
    if(probe){
        if(await coldStart())return;
        report.builds=(await navigator.userAgentData?.getHighEntropyValues(['fullVersionList']))?.fullVersionList;
        const adapter=await navigator.gpu?.requestAdapter();
        if(!adapter || adapter.info.isFallbackAdapter)throw Error('A hardware WebGPU adapter is required');
        report.adapter={vendor:adapter.info.vendor,architecture:adapter.info.architecture,description:adapter.info.description};
        report.boot=JSON.parse(await api.boot_probe(canvas.id,false));
        try {await api.boot_probe(canvas.id,true);}
        catch (e) {report.rejectedDevice={stage:'requestDevice',message:String(e)};}
        if(!report.rejectedDevice?.message.includes('device request failed')||liveSessions())throw Error('Expected one failed device request before scheduling');
        report.tests.push('boot');
        report.scenes=JSON.parse(await api.scene_probe(canvas.id));
        report.tests.push('scenes');
        const {exercise}=await import('./checks.js');
        await exercise(canvas,mount,report);
        await finish({...report,pass:true});
    }else{
        const lifetime=new AbortController();
        addEventListener('pagehide',()=>{lifetime.abort();reportDemo('disposed');},{once:true});
        try {await mount(canvas,{signal:lifetime.signal,validated:true,onReady:()=>reportDemo('ready')});}
        catch(error){if(!lifetime.signal.aborted)throw error;}
    }
}
launch().catch(fail);
