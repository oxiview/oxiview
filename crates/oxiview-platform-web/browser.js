// Canvas ownership and DOM translation. All widget state and painting live in Rust.
import {textBridge} from './editor.js';

let nextId=1;
const owners=new WeakMap();
let registrations=0;
export function liveSessions(){return registrations;}

export async function attach(canvas,initialize,options={}){
    const id=nextId++, lifetime=new AbortController(), signal=lifetime.signal;
    if(owners.has(canvas)) throw Error('Canvas is already in use');
    owners.set(canvas,id);
    const current=()=>!signal.aborted && owners.get(canvas)===id;
    let wasm=null,raf=0,timer=0,waking=false,active=false,hidden=document.hidden;
    let validating=false, presented=false, verifyingRecovery=false;
    let pendingSize=true, suspended=false, paused=false, lastFrame, interval=1000/60, editor,observer;
    let last={frame:false,timer:null}, capture=null;
    const backlog=[];
    const stats={frames:0,paints:0,submissions:0,latency:null,paintMs:0,lastSubmit:0,recoveries:0,errors:[],registration:id};
    const listen=(el,type,fn,opts={})=>el.addEventListener(type,fn,{...opts,signal});
    const reduce=matchMedia('(prefers-reduced-motion: reduce)');
    const dark=matchMedia('(prefers-color-scheme: dark)');
    function cancel(){
        if(raf)cancelAnimationFrame(raf);
        if(timer)clearTimeout(timer);
        timer=raf=0;
    }
    function dispose(){
        if(signal.aborted)return;
        cancel();
        lifetime.abort();
        observer?.disconnect();
        if(capture!==null && canvas.hasPointerCapture(capture))canvas.releasePointerCapture(capture);
        backlog.length=0;
        if(owners.get(canvas)===id)owners.delete(canvas);
        registrations--;
        if(wasm){wasm.dispose();wasm.free();wasm=null;}
        canvas.style.cursor='';
    }
    registrations++;
    const retire=()=>{
        if(wasm)dispose();
        else lifetime.abort();
    };
    options.signal?.addEventListener('abort',retire,{once:true,signal});
    try{
        if(options.signal?.aborted)throw new DOMException('Cancelled','AbortError');
        wasm=await initialize(id,current);
        if(!current())throw new DOMException('Cancelled','AbortError');
    }catch(error){
        if(signal.aborted){
            if(wasm){wasm.dispose();wasm.free();}
            if(owners.get(canvas)===id){owners.delete(canvas);registrations--;}
        }else dispose();
        if(options.signal?.aborted)throw new DOMException('Cancelled','AbortError');
        throw error;
    }
    function fail(error){
        if(!current())return;
        stats.errors.push(String(error));
        try { dispose(); } catch (cleanup) {stats.errors.push(String(cleanup));}
        options.onError?.(error);
    }
    function schedule(){
        if(!current()||paused||hidden||validating)return;
        if(timer){clearTimeout(timer);timer=0;}
        if(!raf&&(pendingSize||(!suspended&&last.frame)))raf=requestAnimationFrame(tick);
        if(last.timer!==null)timer=setTimeout(()=>{timer=0;drain(null);},Math.max(0,Math.ceil(last.timer)));
    }
    async function recover(){
        if(paused||!current())return;
        if(options.validated && (!presented || validating || verifyingRecovery)){
            fail(Error('Device lost during startup or recovery'));
            return;
        }
        verifyingRecovery=true;
        paused=true;
        cancel();
        const start=performance.now();
        options.onRecovering?.();
        try{
            await wasm.recover(!!options.failReplacement);
            if(!current())return;
            if(options.loseReplacement)wasm.lose();
            paused=false;
            pendingSize=true;
            stats.recoveryStart=start;
            send({kind:'redraw'});
        }catch(error){fail(error);}
    }
    // A submitted frame can still fail asynchronous error scopes. Hold new
    // frame requests until the first submitted frame has cleared all scopes.
    function validateFirst(){
        if(!current())return;
        try{
            if(JSON.parse(wasm.device()).pendingValidation){
                timer=setTimeout(validateFirst,4);
                return;
            }
            update(wasm.poll());
            if(!current())return;
            validating=false;
            if(!presented)options.onReady?.();
            else options.onRecovered?.();
            presented=true;
            verifyingRecovery=false;
            schedule();
        }catch(error){fail(error);}
    }
    function update(raw){
        last=JSON.parse(raw);
        if(last.lost){void recover();return;}
        if(stats.submissions!==last.submissions){
            stats.lastSubmit=performance.now();
            if(options.onSubmit)queueMicrotask(()=>{
                if(current())try{options.onSubmit();}catch(error){fail(error);}
            });
            stats.latency=wasm.latency?.()??null;
            if(options.validated && (!stats.submissions || verifyingRecovery) && !validating){
                validating=true;
                cancel();
                queueMicrotask(validateFirst);
            }else if(!stats.submissions)options.onReady?.();
            if(stats.recoveryStart!==undefined){
                stats.recoveryMs=stats.lastSubmit-stats.recoveryStart;
                delete stats.recoveryStart;
                stats.recoveries++;
            }
        }
        Object.assign(stats,{paints:wasm.paints?.()??last.submissions,submissions:last.submissions,acks:last.acks,waits:last.waits,generation:last.generation});
        for(const cmd of last.commands){
            if(cmd.cursor)canvas.style.cursor=cmd.cursor;
            else editor.command(cmd);
        }
    }
    function drain(message){
        if(!current())return;
        if(message)backlog.push(message);
        if(active||paused)return;
        active=true;
        try{
            if(!backlog.length) update(wasm.poll());
            let budget=256;
            while(backlog.length&&budget-- && !paused){
                const event=backlog.shift();
                if(event.kind==='frame'){
                    const t=performance.now();
                    update(wasm.frame(event.width,event.height,event.scale,t,interval));
                    stats.paintMs=performance.now()-t;
                }else update(wasm.input(JSON.stringify(event)));
            }
            if(backlog.length&&!paused)wake();
        }catch(error){fail(error);}
        finally{active=false;}
        schedule();
    }
    function send(message){drain({time:performance.now(),...message});}
    function wake(){
        if(waking||!current())return;
        waking=true;
        queueMicrotask(()=>{waking=false;drain(null);});
    }
    function tick(time){
        raf=0;
        if(!current()||paused||hidden||validating)return;
        stats.frames++;
        if(lastFrame && time-lastFrame>2 && time-lastFrame<50)interval=time-lastFrame;
        lastFrame=time;
        const bounds=canvas.getBoundingClientRect(),dpr=options.dpr?.()||devicePixelRatio;
        const width=Math.round(bounds.width*dpr), height=Math.round(bounds.height*dpr);
        const resized=width!==canvas.width || height!==canvas.height || dpr!==stats.dpr || pendingSize;
        if(resized){
            pendingSize=false;
            stats.dpr=dpr;
            if(width!==canvas.width)canvas.width=width;
            if(height!==canvas.height)canvas.height=height;
        }
        suspended=!width||!height;
        send({kind:'frame',width,height,scale:resized?dpr:0});
    }
    function sizeChanged(){
        const b=canvas.getBoundingClientRect(),dpr=options.dpr?.()||devicePixelRatio;
        if(Math.round(b.width*dpr)!==canvas.width||Math.round(b.height*dpr)!==canvas.height||stats.dpr!==dpr){
            pendingSize=true;schedule();
        }
    }
    function interrupt(){
        if(capture!==null){
            const pointer=capture;
            capture=null;
            if(canvas.hasPointerCapture(pointer))canvas.releasePointerCapture(pointer);
            send({kind:'pointercancel'});
        }
        editor.blur();
    }
    function visibility(value){
        hidden=!value;
        if(hidden){interrupt();cancel();lastFrame=undefined;}
        else pendingSize=true;
        send({kind:'visible',visible:!hidden});
    }
    function preferences(){send({kind:'preferences',dark:dark.matches,reduced:reduce.matches});}
    function pointer(e){
        if(options.acceptInput && !options.acceptInput())return;
        if(!e.isPrimary && e.type!=='wheel')return;
        const bounds=canvas.getBoundingClientRect();
        const x=e.clientX-bounds.left-canvas.clientLeft, y=e.clientY-bounds.top-canvas.clientTop;
        const kind=e.type;
        if(kind==='pointerdown'){
            e.preventDefault();
            if(document.activeElement!==editor.element)canvas.focus({preventScroll:true});
            if(e.isTrusted){canvas.setPointerCapture(e.pointerId);capture=e.pointerId;}
        }
        if(kind==='wheel'){
            if(e.ctrlKey||e.metaKey)return;
            e.preventDefault();
            const unit=e.deltaMode===1?16:e.deltaMode===2?bounds.height:1;
            send({kind,x,y,dx:e.deltaX*unit,dy:e.deltaY*unit,time:e.timeStamp});
        }else{
            send({kind,x,y,button:e.button,time:e.timeStamp});
            if(kind==='pointerup'||kind==='pointercancel')capture=null;
        }
    }
    function key(e){
        if(options.acceptInput && !options.acceptInput())return;
        if(editor.key(e)||e.isComposing||e.keyCode===229)return;
        const mapping=options.shortcut?.(e);
        if(!mapping&&(e.ctrlKey||e.metaKey||e.altKey))return;
        if(!mapping&&!['Tab','ArrowUp','ArrowDown','ArrowLeft','ArrowRight','Home','End','PageUp','PageDown','Enter','Escape',' '].includes(e.key))return;
        e.preventDefault();
        send({kind:e.type,code:e.code,key:e.key,shift:e.shiftKey,control:e.ctrlKey,alt:e.altKey,meta:e.metaKey,repeat:e.repeat,time:e.timeStamp,...mapping});
    }
    editor=textBridge(canvas,send,signal);
    if(options.editorLabel)editor.element.setAttribute('aria-label',options.editorLabel);
    listen(window,'oxiview-wake-'+id,wake);
    for(const type of ['pointerdown','pointermove','pointerup','pointercancel','pointerleave','wheel'])listen(canvas,type,pointer,{passive:false});
    listen(canvas,'lostpointercapture',e=>{if(capture===e.pointerId){capture=null;send({kind:'pointercancel'});}});
    for(const target of [canvas,editor.element]){
        listen(target,'keydown',key);
        listen(target,'keyup',key);
        listen(target,'focusout',e=>{
            if(e.relatedTarget!==canvas&&e.relatedTarget!==editor.element){interrupt();send({kind:'activate',active:false});}
        });
        listen(target,'focusin',e=>{if(e.relatedTarget!==canvas&&e.relatedTarget!==editor.element)send({kind:'activate',active:true});});
    }
    listen(window,'blur',()=>{interrupt();send({kind:'activate',active:false});});
    listen(window,'focus',()=>send({kind:'activate',active:true}));
    listen(document,'visibilitychange',()=>visibility(!document.hidden));
    listen(window,'resize',sizeChanged);
    listen(dark,'change',preferences);listen(reduce,'change',preferences);
    observer=new ResizeObserver(sizeChanged);observer.observe(canvas);
    function watchDpr(){listen(matchMedia('(resolution: '+devicePixelRatio+'dppx)'),'change',()=>{sizeChanged();watchDpr();},{once:true});}
    watchDpr();
    preferences();
    if(!options.deferFocus)canvas.focus({preventScroll:true});
    schedule();
    return {send,dispose,stats,visibility,resize:sizeChanged,snapshot:()=>JSON.parse(wasm.snapshot()),
        retry:()=>wasm.retry(),lose:()=>wasm.lose(),device:()=>JSON.parse(wasm.device())};
}

// A demo in an iframe reports its own startup, including late GPU errors.
// The parent checks origin, source and this unique navigation ticket.
export function reportDemo(status){
    const ticket=new URLSearchParams(location.search).get('ticket');
    if(window.parent!==window && ticket){
        window.parent.postMessage({type:'oxiview-demo',status,ticket},location.origin);
    }
}
