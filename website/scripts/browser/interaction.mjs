// Real mouse and keyboard input in an isolated, window-free Chrome profile.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {withBrowser} from './chrome.mjs';

const base=new URL(process.argv[2]||'http://127.0.0.1:4173/');
assert(['127.0.0.1','localhost'].includes(base.hostname));
const out=process.argv[3];
if(out)await mkdir(out,{recursive:true});
await withBrowser(async tab=>{
  const {send,eval:run,waitFor:wait}=tab;
  const errors=[];
  tab.on('Runtime.exceptionThrown',({exceptionDetails:e})=>errors.push(e.exception?.description||e.text));
  tab.on('Runtime.consoleAPICalled',({type,args})=>{
    if(type==='error')errors.push(args.map(a=>a.value||a.description).join(' '));
  });
  await tab.viewport(1440,920);
  await send('Network.enable');
  await send('Network.setBlockedURLs',{urls:['https://api.github.com/*']});
  const mouse=(type,x,y,buttons=0,clickCount=1)=>send('Input.dispatchMouseEvent',
    {type,x,y,buttons,button:type==='mouseMoved'&&!buttons?'none':'left',clickCount});
  async function click(x,y,n=1){
    await mouse('mouseMoved',x,y);
    for(let count=1;count<=n;count++){
      await mouse('mousePressed',x,y,1,count);
      await mouse('mouseReleased',x,y,0,count);
    }
  }
  async function drag(x,y,endX,endY){
    await mouse('mouseMoved',x,y);
    await mouse('mousePressed',x,y,1);
    for(let i=1;i<=6;i++)await mouse('mouseMoved',x+(endX-x)*i/6,y+(endY-y)*i/6,1);
    await mouse('mouseReleased',endX,endY);
    await delay(90);
  }
  async function key(key,modifiers=0){
    for(const type of ['keyDown','keyUp'])await send('Input.dispatchKeyEvent',{type,key,modifiers,windowsVirtualKeyCode:key==='Escape'?27:75});
  }
  async function capture(stem){
    if(out)await writeFile(join(out,stem+'.png'),await tab.shot());
  }
  async function load(gpu,language='en'){
    await tab.open(new URL((language==='zh'?'zh/':'')+'?time=1.25'+(gpu?'&render=webgpu':''),base));
    if(gpu)await wait('window.oxiMetrics?.()?.readyAt && window.oxiTest');
    await run('document.fonts.ready.then(()=>true)');
    await delay(160);
  }
  async function compareChrome(gpu){
    const mode=gpu?'gpu':'web';
    await load(gpu);
    for(const theme of ['dark','light']){
      // Hover between the first two previews, below the performance strip.
      const [x,y]=await run(`(()=>{
        const {right,top}=document.querySelector('.spotlight').getBoundingClientRect();
        return [right+6,top+35];
      })()`);
      await mouse('mouseMoved',x,y);
      await delay(220);
      await capture(mode+'-'+theme+'-rim');
      if(gpu){
        const before=await run('oxiMetrics().submissions');
        await delay(170);
        assert.equal(await run('oxiMetrics().submissions'),before,'Stationary pointer scheduled extra frames');
      }else assert(await run("document.querySelectorAll('.spotlight[data-pointer-light]').length>=2"));
      await key('k',4);
      await wait("document.querySelector('#finder[open] #query:focus') && document.querySelector('#results a[aria-selected=true]')");
      for(const suffix of ['empty','filtered']){
        if(suffix==='filtered')await send('Input.insertText',{text:'glass'});
        if(!gpu)await run("document.getAnimations().forEach(a=>{a.pause();a.currentTime=1250})");
        await delay(130);
        await capture(mode+'-'+theme+'-'+suffix);
        assert(await run("!!document.querySelector('#results a[aria-selected=true]')"));
      }
      await key('Escape');
      await wait("!document.querySelector('#finder[open]')");
      if(theme==='dark'){
        await run("document.querySelector('#theme').click()");
        await delay(150);
      }
    }
    assert.deepEqual(errors,[]);
  }
  await compareChrome(false);
  await run("document.querySelector('#theme').click()");
  await compareChrome(true);
  await run("document.querySelector('#theme').click()");
  console.log('Both themes and palettes captured. The shared pointer light settles.');
  await click(230,213,2);
  await delay(70);
  const selected=()=>run('getSelection().toString()');
  assert.equal(await selected(),'Native');
  const copied=await run(`(()=>{
    const clipboardData=new DataTransfer();
    document.dispatchEvent(new ClipboardEvent('copy',{bubbles:true,cancelable:true,clipboardData}));
    return clipboardData.getData('text/plain');
  })()`);
  assert.equal(copied,'Native');
  await capture('gpu-word');
  await drag(121,380,440,441);
  const paragraph=await run("document.querySelector('.intro p').textContent.trim()");
  assert.equal(await selected(),paragraph);
  await capture('gpu-paragraph');
  await drag(440,441,121,380);
  assert.equal(await selected(),paragraph);
  await key('Escape');
  assert.equal(await selected(),'');
  await key('k',4);
  await wait("document.querySelector('#finder[open] #query:focus')");
  await send('Input.insertText',{text:'optical glass'});
  await delay(150);
  await click(506,140,2);
  assert.equal(await run("query.value.slice(query.selectionStart,query.selectionEnd)"),'optical');
  await key('Escape');
  console.log('Double click, reverse drag, multiline copy, input selection and Escape passed.');
  await run("oxiNavigate('docs/')");
  await wait("document.querySelector('.codebox') && oxiTest.regions().some(([b,k])=>k==='copy-0')");
  await click(455,565,2);
  assert.equal(await selected(),'cargo');
  await drag(433,566,820,589);
  const code=await run("document.querySelector('.codebox pre:not([hidden]) code').textContent");
  assert.equal(await selected(),code);
  await capture('gpu-code');
  await key('k',4);
  await wait("document.querySelector('#finder[open] #query:focus')");
  for(let i=0;i<17;i++)await key('ArrowDown');
  await wait("oxiTest.regions().some(([b,k])=>k===document.querySelector('#hit-17')?.dataset.oxiId&&b.h>=37)");
  await send('Input.insertText',{text:'glass'});
  await wait("oxiTest.regions().some(([b,k])=>k===document.querySelector('#hit-0')?.dataset.oxiId&&b.h>=37)");
  await key('Escape');
  await send('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'reduce'}]});
  await delay(180);
  await mouse('mouseMoved',760,580);
  await delay(150);
  const still=await run('oxiMetrics().submissions');
  await mouse('mouseMoved',810,580);
  await delay(160);
  assert.equal(await run('oxiMetrics().submissions'),still);
  await send('Emulation.setEmulatedMedia',{features:[]});
  console.log('Code, keyboard scrolling, query reset and reduced motion passed.');
  await load(true,'zh');
  await click(155,217,2);
  const word=await selected();
  assert(word && await run('document.querySelector(".intro h1").textContent.includes('+JSON.stringify(word)+')'));
  await capture('gpu-zh-word');
  await run("oxiNavigate('docs/')");
  await wait("!getSelection().toString() && document.querySelector('.prose')");
  assert.deepEqual(errors,[]);
  console.log('Chinese word boundaries and cleanup after route changes passed.');
},{args:['--hide-scrollbars']});
