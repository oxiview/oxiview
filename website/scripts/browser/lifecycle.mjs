// Real, disposable hardware sessions. All fault injection is confined to this page.
import assert from 'node:assert/strict';
import {setTimeout as sleep} from 'node:timers/promises';
import {withBrowser} from './chrome.mjs';

const base=new URL(process.argv[2]||'http://127.0.0.1:4173/');
assert(['localhost','127.0.0.1'].includes(base.hostname));
const here=path=>new URL(path,base);
const active="document.documentElement.dataset.render==='webgpu' && window.oxiTest && window.oxiMetrics()?.readyAt";
const clean="!document.querySelector('html[data-render],canvas.website-surface,#gpu-extent,textarea[data-oxiview-editor],#mode[aria-busy]')&&!window.oxiTest";
const toggle="document.querySelector('#mode').click()";
const select=selector=>'document.querySelector('+JSON.stringify(selector)+')';
const init=()=>{
  window.failures=[];
  window.demos=[];
  addEventListener('message',e=>{
    if(e.origin===location.origin&&e.data?.type==='oxiview-demo')demos.push(e.data.status);
  });
  document.addEventListener('oxi-notice',e=>failures.push(e.detail));
};
await withBrowser(async tab=>{
  const {send,eval:run,waitFor:wait}=tab;
  const errors=[];
  tab.on('Runtime.exceptionThrown',e=>errors.push(e.exceptionDetails.exception?.description||e.exceptionDetails.text));
  tab.on('Runtime.consoleAPICalled',e=>{if(e.type==='warning')console.log('Browser warning',e.args[0].value,e.args[1]?.description||e.args[1]?.value)});
  await send('Network.enable');
  await send('Network.setBlockedURLs',{urls:['https://api.github.com/*']});
  await send('Page.addScriptToEvaluateOnNewDocument',{source:'('+init+')()'});
  await tab.viewport(1350,820);
  const key=async(key,modifiers=0)=>{
    for(const type of ['keyDown','keyUp'])await send('Input.dispatchKeyEvent',{type,key,modifiers});
  };
  async function click(id){
    const box=`oxiTest.regions().filter(([_,k])=>k==='${id}').at(-1)?.[0]`;
    await wait(box);
    const {x,y,w,h}=await run(box);
    for(const type of ['mousePressed','mouseReleased'])await send('Input.dispatchMouseEvent',
      {type,x:x+w/2,y:y+h/2,button:'left',clickCount:1});
  }
  await tab.open(here('components/?time=1.25'));
  await wait("document.querySelector('#mode')?.onclick");
  await run(`${toggle};${toggle}`);
  await wait(clean);
  await run("window.scrollTo(0,1320)");
  for(let i=0;i<20;i++){
    await run(toggle);
    await wait(active);
    assert.equal(await run("document.querySelectorAll('canvas.website-surface').length"),1);
    assert.equal(await run("document.querySelectorAll('textarea[data-oxiview-editor]').length"),1);
    await click('mode');
    await wait(clean);
    assert(Math.abs(await run('scrollY')-1320)<45,'Lost scroll anchor');
  }
  assert.deepEqual(await run('failures'),[]);
  console.log('Twenty round trips and cancellation passed.');
  // A pending edit during a temporarily zero-sized mount stays on the document.
  await run(`window.scrollTo(0,0);const sheet=document.createElement('style');
    sheet.textContent='canvas.website-surface{width:0!important;height:0!important}';
    document.head.append(sheet);${toggle}`);
  await wait("document.querySelector('canvas.website-surface')");
  await sleep(240);
  assert(!await run('document.documentElement.dataset.render'));
  await run(`const field=${select('[data-filter-text]')};field.focus();
    field.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));sheet.remove()`);
  await sleep(350);
  assert(!await run('document.documentElement.dataset.render'));
  await send('Input.insertText',{text:'button'});
  await run("field.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}))");
  await wait(active);
  assert(await run("field.value==='button' && document.activeElement===field && location.search.includes('q=button')"));
  await click('search');
  await wait("document.querySelector('#finder[open] #query:focus')");
  await send('Input.insertText',{text:'按钮'});
  await wait("document.querySelector('#results a[aria-selected=true]')");
  await key('Enter');
  await wait("location.pathname.endsWith('/components/button/') && document.querySelector('.detail')");
  await wait("document.querySelector('.code-tab')");
  await run("document.querySelectorAll('.code-tab')[1].click()");
  await run("oxiNavigate('docs/')");
  await run("history.back()");
  await wait("document.querySelectorAll('.code-tab')[1]?.getAttribute('aria-pressed')==='true'");
  await run("history.forward()");
  await wait("location.pathname.endsWith('/docs/') && document.querySelector('[data-live]')");
  await tab.viewport(390,844,2);
  await wait('document.querySelector("canvas.website-surface").height===1688');
  await click('menu');
  await wait("document.querySelector('#nav.open')");
  await click('menu');
  await wait("!document.querySelector('#nav.open')");
  await send('Emulation.setTouchEmulationEnabled',{enabled:true});
  const touch=(type,y)=>send('Input.dispatchTouchEvent',{type,touchPoints:y?[{x:190,y}]:[]});
  await touch('touchStart',625);
  for(let y=600;y>=350;y-=25){await touch('touchMove',y);await sleep(24)}
  await sleep(150);
  await touch('touchEnd');
  await wait('oxiMetrics().scrollY>100');
  await wait(`new Promise(resolve=>{
    const y=scrollY;
    setTimeout(()=>resolve(scrollY===y&&oxiMetrics().scrollY===y),120);
  })`);
  await send('Emulation.setTouchEmulationEnabled',{enabled:false});
  await tab.viewport(1350,820);
  await wait('document.querySelector("canvas.website-surface").height===820');
  assert(await run("document.querySelector('link[rel=canonical]').href===location.origin+location.pathname"));
  await run('window.scrollTo(0,0)');
  await wait('oxiMetrics().scrollY===0');
  console.log('Zero size, composition, search, code tabs, Back, Forward and responsive menu passed.');
  for(const app of ['luminous','widgets']){
    await run(`demos.length=0;${select('[data-live='+app+']')}.click()`);
    await wait("demos.includes('ready')",20000);
    await sleep(240);
    const before=await run('oxiMetrics().submissions');
    await sleep(280);
    assert.equal(await run('oxiMetrics().submissions'),before,'The background site kept painting');
    await click('viewer-close');
    await wait("!document.querySelector('#stage iframe,#viewer[open]')");
    console.log(app+' signalled ready and closed.');
  }
  await run("window.scrollTo(0,384)");
  await wait("oxiMetrics().scrollY===384");
  const gen=await run('oxiMetrics().generation');
  await run('oxiTest.lose()');
  await wait(`window.oxiMetrics()?.recoveries===1 && oxiMetrics().generation>${gen} && !oxiMetrics().gpu.pendingValidation`);
  assert.equal(await run('oxiMetrics().scrollY'),384);
  await run(toggle);
  await wait(clean);
  await run('history.back()');
  await wait("location.pathname.endsWith('/components/button/') && document.querySelector('.detail')");
  await tab.open(here('design/?render=webgpu&time=1.25&rejectRecovery=1'));
  await wait(active);
  await run('oxiTest.lose()');
  await wait(clean);
  assert(await run("failures.length===1 && !location.search.includes('render=') && document.querySelector('.swatches')"));
  console.log('Device replacement and rejected replacement passed.');
  await tab.open(here('design/?time=1.25&render=webgpu'));
  await wait(active);
  await run("document.querySelector('.icon-board button:last-child').focus({preventScroll:true})");
  await wait("oxiMetrics().scrollY>0 && oxiTest.regions().some(([b,k])=>k===document.activeElement.dataset.oxiId && b.y>70)");
  await click('lang');
  await wait("location.pathname.endsWith('/zh/design/') && document.documentElement.lang==='zh-CN' && window.oxiMetrics?.()?.readyAt");
  await run("document.querySelector('#theme').click()");
  await wait("document.documentElement.dataset.theme==='light'");
  await run("document.querySelector('[data-system=luminous]').click()");
  await wait("location.hash==='#luminous'");
  await run("document.dispatchEvent(new KeyboardEvent('keydown',{key:'f',ctrlKey:true,bubbles:true}))");
  await wait(clean);
  assert(await run("location.hash==='#luminous' && document.querySelector('[data-system=luminous]').getAttribute('aria-pressed')==='true'"));
  console.log('Locale, theme, touch, anchors and the browser Find exit passed.');
  assert.deepEqual(errors,[]);
});
