// Browser tests dispatch DOM input through the same listeners as a normal session.
import {liveSessions} from './browser.js';
import {check_gallery} from './gallery.js';

function checkpoint(step,snapshot){
    check_gallery(step,JSON.stringify(snapshot));
}

const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const check=(value,message)=>{if(!value)throw Error(message);};
async function until(test,label,ms=5000){
    const end=performance.now()+ms;
    while(!test()){
        if(performance.now()>end)throw Error('Timeout: '+label);
        await sleep(12);
    }
}
function key(key,code=key,mods={}){
    for (const type of ['keydown','keyup'])document.activeElement.dispatchEvent(new KeyboardEvent(type,{key,code,bubbles:true,cancelable:true,...mods}));
}
function mouse(canvas,type,x,y){
    const rect=canvas.getBoundingClientRect();
    canvas.dispatchEvent(new PointerEvent(type,{clientX:x+rect.left,clientY:y+rect.top,isPrimary:true,button:0,pointerId:1,bubbles:true,cancelable:true}));
}
function center(box){
    const [x,y,right,bottom]=box;
    return [(x+right)/2,(y+bottom)/2];
}
function click(canvas,box){
    const p=center(box);
    for(const type of ['pointermove','pointerdown','pointerup'])mouse(canvas,type,...p);
}
async function testAnchor(canvas,app,editor) {
    const start=window.scrollY, oldHeight=document.body.style.minHeight;
    const anchor=editor.getBoundingClientRect();
    const [x,y,right,bottom]=app.snapshot().boxes.name;
    const origin=canvas.getBoundingClientRect();
    const localX=anchor.left-origin.left-canvas.clientLeft;
    const localY=anchor.top-origin.top-canvas.clientTop;
    check(localX>=x-1&&localX<=right+1&&localY>=y-1&&localY<=bottom+1,'caret inside name field');
    try {
        document.body.style.minHeight='calc(100vh + 160px)';
        window.scrollTo(0,start+32);
        await until(()=>window.scrollY>start && editor.getBoundingClientRect().top<anchor.top,'scrolled caret');
        const moved=editor.getBoundingClientRect(), bounds=canvas.getBoundingClientRect();
        check(Math.abs(moved.left-bounds.left-canvas.clientLeft-localX)<1 &&
            Math.abs(moved.top-bounds.top-canvas.clientTop-localY)<1,'candidate anchor after page scroll');
        click(canvas,app.snapshot().boxes.name);
        check(app.snapshot().focus==='name' && document.activeElement===editor,'scrolled pointer mapping');
    } finally {
        window.scrollTo(0,start);
        document.body.style.minHeight=oldHeight;
        await new Promise(resolve=>requestAnimationFrame(resolve));
    }
}

function refocus(editor,app) {
    key('Tab');
    check(app.snapshot().focus==='numbers','editor lost focus');
    key('Tab','Tab',{shiftKey:true});
    check(document.activeElement===editor && app.snapshot().focus==='name','editor regained focus');
}

async function testClipboard(app,editor) {
    // Shadow the API before dispatching shortcuts. Never touch the system clipboard.
    const previous=Object.getOwnPropertyDescriptor(navigator,'clipboard');
    const original=app.snapshot().name;
    const shortcut=letter=>key(letter.toLowerCase(),'Key'+letter,{ctrlKey:true});
    const selected=()=>editor.selectionStart===0 && editor.selectionEnd===original.length;
    let contents='', writes=0, reads=0;
    const write=text=>{writes++;contents=text;return Promise.resolve();};
    const mock={
        writeText(){writes++;return Promise.reject(new DOMException('Denied','NotAllowedError'));},
        readText(){reads++;return Promise.resolve(contents);}
    };
    Object.defineProperty(navigator,'clipboard',{configurable:true,value:mock});
    try {
        shortcut('A');shortcut('X');
        check(writes===1,'cut started synchronously');
        await sleep(0);
        check(app.snapshot().name===original && selected(),'denied cut preserved selection');
        let resolveWrite;
        mock.writeText=()=>new Promise(resolve=>{resolveWrite=resolve;});
        shortcut('X');
        key('ArrowLeft');
        check(!selected(),'selection changed before write reply');
        resolveWrite();
        await sleep(0);
        check(app.snapshot().name===original && editor.value===original,'stale cut ignored');
        let resolveRead;
        const read=mock.readText;
        mock.readText=()=>new Promise(resolve=>{resolveRead=resolve;});
        shortcut('V');
        refocus(editor,app);
        resolveRead('late');
        await sleep(0);
        check(app.snapshot().name===original && editor.value===original,'paste ignored after refocus');

        mock.writeText=write;
        mock.readText=read;
        shortcut('A');shortcut('C');
        await sleep(0);
        check(contents===original && writes===2 && selected(),'copy preserved selection');
        shortcut('X');
        await until(()=>app.snapshot().name==='','successful cut');
        check(contents===original && writes===3,'cut wrote selected text');
        shortcut('V');
        await until(()=>app.snapshot().name===original,'successful paste');
        check(reads===1 && editor.value===original,'paste applied once');
    } finally {
        if(previous)Object.defineProperty(navigator,'clipboard',previous);
        else delete navigator.clipboard;
    }
}

async function liveComposition(editor,app) {
    const previous=document.title, original=app.snapshot().name;
    const events=new AbortController();
    const listen=(type,handler)=>editor.addEventListener(type,handler,{signal:events.signal});
    let started=false, updated=false, commits=0, invalid=false;
    key('a','KeyA',{ctrlKey:true});
    document.title='Use your Chinese IME to enter 中文 once in Workspace name · oxiview';
    try {
        listen('compositionstart',event=>{
            if(!event.isTrusted || commits)invalid=true;
            started=true;
        });
        listen('compositionupdate',event=>{
            if(!event.isTrusted || !started || app.snapshot().name!==original)invalid=true;
            if(event.data)updated=true;
        });
        listen('compositionend',event=>{
            if(!event.isTrusted || !started)invalid=true;
            if(event.data) {
                commits++;
                if(event.data!=='中文' || !updated)invalid=true;
            }
            started=false;
        });
        await until(()=>invalid || commits>0,'trusted Chinese IME confirmation',90000);
        await sleep(150);
        check(!invalid && commits===1 && app.snapshot().name==='中文' && editor.value==='中文',
            'expected a single trusted Chinese IME commit');
        key('z','KeyZ',{ctrlKey:true});
        check(app.snapshot().name===original,'one undo after live composition');
        return {trusted:true,preedit:true,commits,undoSteps:1};
    } finally {
        events.abort();
        document.title=previous;
    }
}

async function testEditor(canvas,app,report){
    const snap=app.snapshot;
    const editor=document.querySelector('textarea[data-oxiview-editor]');
    check(editor===document.activeElement,'editor focus');
    await testAnchor(canvas,app,editor);
    report.tests.push('page-scroll-anchor');
    if(location.search==='?smoke'){
        report.imeEvidence=await liveComposition(editor,app);
        report.liveIme=true;
        report.tests.push('live-ime');
    }
    const composition=(type,data)=>editor.dispatchEvent(new CompositionEvent(type,{data,bubbles:true}));
    const input=(type,text)=>editor.dispatchEvent(new InputEvent(type,{inputType:'insertText',data:text,bubbles:true,cancelable:true}));
    key('a','KeyA',{ctrlKey:true});
    composition('compositionstart','');composition('compositionupdate','中');
    check(snap().name==='Studio!','preedit modified committed text');
    composition('compositionend','中文');input('input','中文');
    check(snap().name==='中文' && !snap().invalid,'composition committed once');
    key('z','KeyZ',{ctrlKey:true});check(snap().name==='Studio!','one undo');
    key('z','KeyZ',{ctrlKey:true,shiftKey:true});check(snap().name==='中文','redo');
    key('a','KeyA',{ctrlKey:true});
    composition('compositionstart','');composition('compositionupdate','输入');composition('compositionend','');
    check(snap().name==='中文','cancel');
    key('a','KeyA',{ctrlKey:true});
    composition('compositionstart','');composition('compositionupdate','输入');
    key('Escape');composition('compositionend','');
    check(snap().name==='中文' && editor.value==='中文','Escape discarded preedit');
    key('a','KeyA',{ctrlKey:true});
    composition('compositionstart','');composition('compositionupdate','输入');
    key('Enter');composition('compositionend','输入');input('input','输入');
    check(snap().name==='输入' && editor.value==='输入','Enter confirmed exactly once');
    key('z','KeyZ',{ctrlKey:true});check(snap().name==='中文','Enter made one history entry');
    key('a','KeyA',{ctrlKey:true});
    composition('compositionstart','');composition('compositionupdate','输入');
    editor.blur();canvas.focus({preventScroll:true});
    refocus(editor,app);
    composition('compositionend','输入');input('input','输入');
    check(snap().name==='中文' && editor.value==='中文','late composition after refocus');
    report.tests.push('composition-escape-enter','stale-composition');
    await testClipboard(app,editor);
    report.tests.push('clipboard-replay');
    key('a','KeyA',{ctrlKey:true});input('beforeinput','Design Studio');
    check(snap().name==='Design Studio'&&!snap().invalid,'text replacement');
    report.tests.push('composition-replay');
    key('Tab');check(snap().focus==='numbers','Tab to numbers');
    key(' ','Space');check(!snap().numbered,'number toggle');
    key('Tab');check(snap().focus==='apply','Tab to Apply');
    key('Enter');checkpoint('pending',snap());
    click(canvas,snap().boxes.finish);checkpoint('finished',snap());
    click(canvas,snap().boxes.reset);checkpoint('reset',snap());
    report.tests.push('apply-finish-reset');
}
async function gallery(canvas,mount,report){
    let dpr=1;
    const app=await mount(canvas,{dpr:()=>dpr});
    try{
        await until(()=>app.stats.submissions>0,'first submission');
        const snap=app.snapshot;
        const initial=snap();
        checkpoint('first',initial);
        report.tests.push('gallery');
        app.send({kind:'preferences',dark:false,reduced:true});
        key('Tab');key('ArrowRight');
        check(snap().appearance===1 && snap().focus==='dark' && snap().reduced,'dark focus and reduced motion');
        key('ArrowLeft');key('Tab');
        check(snap().appearance===0 && snap().focus==='name','light and name focus');
        click(canvas,snap().boxes.apply);
        checkpoint('invalid',snap());
        report.tests.push('keyboard');
        await testEditor(canvas,app,report);
        const [x,y]=center(snap().boxes.thumb);
        mouse(canvas,'pointerdown',x,y);
        mouse(canvas,'pointermove',x,canvas.clientHeight+200);
        mouse(canvas,'pointerup',x,canvas.clientHeight+200);
        checkpoint('last',snap());
        const before=snap().first;
        const [cx,cy]=center(snap().boxes.records);
        canvas.dispatchEvent(new WheelEvent('wheel',{deltaMode:1,deltaY:-10,clientX:cx,clientY:cy,cancelable:true}));
        check(snap().first<before,'line wheel');
        report.tests.push('scrollbar');
        for(const [width,ratio] of [[510,1.25],[728,2],[960,1]]){
            const previous=app.stats.acks;
            canvas.style.width=width+'px';dpr=ratio;app.resize();
            await until(()=>app.stats.acks>previous,'resize '+width);
            check(canvas.width===Math.round(width*dpr)&&snap().stacked===(width<600),'layout and DPR '+width);
            click(canvas,snap().boxes.numbers);
            check(snap().numbered,'pointer mapping '+width);
            click(canvas,snap().boxes.numbers);
        }
        report.tests.push('resize');
        const lastAck=app.stats.acks;
        canvas.style.width='0px';app.resize();
        await until(()=>app.stats.acks===lastAck+1,'zero-size suspension');
        const suspended=app.stats.frames;
        app.send({kind:'redraw'});
        await sleep(100);
        check(app.stats.frames===suspended,'zero-size callbacks');
        canvas.style.width='960px';app.resize();
        await until(()=>app.stats.acks===lastAck+2,'zero-size resume');
        report.tests.push('suspension');
        await until(()=>app.device().pendingValidation===0,'validation');
        const original=snap(),count=app.stats.submissions;
        canvas.style.width='940px';app.resize();app.lose();
        await until(()=>app.stats.recoveries===1,'real device replacement',15000);
        check(app.stats.generation===2&&app.stats.submissions>count&&snap().name===original.name&&snap().numbered===original.numbered&&snap().first===original.first,'preserve state');
        check(app.stats.waits===0,'blocking wait');
        report.recovery={milliseconds:app.stats.recoveryMs,generation:app.stats.generation};
        report.tests.push('recovery');
    } finally {app.dispose();canvas.style.width='';}
}
async function retire(canvas,mount,report){
    const cancel=new AbortController();
    const startup=mount(canvas,{signal:cancel.signal});
    await Promise.resolve();cancel.abort();
    const cancelled=await startup.then(app=>{app.dispose();return false;},error=>error.name==='AbortError');
    check(cancelled && liveSessions()===0,'late startup');
    let failure;
    const failed=await mount(canvas,{failReplacement:true,onError:e=>{failure=String(e);}});
    await until(()=>failed.stats.submissions>0,'mount before loss');
    failed.lose();
    await until(()=>failure,'failed replacement',10000);
    check(failure.includes('injected replacement failure')&&liveSessions()===0,'failure teardown');
    report.tests.push('startup-cancel','failed-replacement');
    let earlyLoss;
    const replaced=await mount(canvas,{loseReplacement:true,onError:e=>{earlyLoss=String(e);}});
    await until(()=>replaced.stats.submissions>0,'mount before double loss');
    replaced.lose();
    await until(()=>earlyLoss,'loss before replacement submission',10000);
    check(earlyLoss.includes('replacement lost before first submission')&&liveSessions()===0,'early loss teardown');
    report.tests.push('early-loss');
    for(let i=0;i<20;i++){
        const app=await mount(canvas);
        await until(()=>app.stats.submissions>0,'cycle '+i);
        await until(()=>app.device().pendingValidation===0,'cycle validation');
        app.dispose();
        check(liveSessions()===0&&!document.querySelector('textarea')&&app.stats.waits===0,'cycle teardown '+i);
    }
    report.cycles=20;report.tests.push('retirement');
}
export async function exercise(canvas,mount,report){
    report.liveIme=null;
    canvas.style.height='720px';canvas.style.width='1280px';
    report.counter=await (await import("./counter.js")).counterChecks(canvas,mount);
    report.tests.push("counter");
    await gallery(canvas,mount,report);
    await retire(canvas,mount,report);
    canvas.style.width='1280px';
    const {measure}=await import('./performance.js');
    report.performance=await measure(mount,canvas);
    check(report.performance.pass,'Timing verification failed: '+(report.performance.error||'inspect metrics'));
    report.tests.push('performance');
}
