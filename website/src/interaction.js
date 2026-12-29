import {textSelection} from './selection.js';
// The renderer publishes its own action map. Browser integration handles
// focus, IME, page scrolling, user activation and platform link gestures.
export function interaction(surface,signal){
  const {canvas,refs,state}=surface;
  const on=(target,type,handler,options={})=>target.addEventListener(type,handler,{...options,signal});
  const owns=()=>surface.active;
  const hit=e=>surface.wasm.hit(e.clientX,e.clientY);
  const update=()=>{if(surface.active)surface.refresh()};
  const scene=()=>surface.frame;
  const toPan=(x,y,dx,dy)=>{
    const found=scene()?.scrollers.find(([b])=>x>=b.x&&x<b.x+b.w&&y>=b.y&&y<b.y+b.h);
    if(!found)return false;
    const [,id,max,vertical]=found;
    const prev=state.pan[id]||0;
    const delta=vertical?dy:dx||dy;
    const next=Math.max(0,Math.min(max,prev+delta));
    if((next===prev||(!vertical&&Math.abs(dy)>Math.abs(dx)))&&!state.search)return false;
    state.pan[id]=next;
    surface.save?.();
    surface.invalidate();
    return true;
  };
  let remainder=0;
  on(canvas,'wheel',e=>{
    if(!owns()||e.ctrlKey||e.metaKey)return;
    const unit=e.deltaMode===1?16:e.deltaMode===2?innerHeight:1;
    if(toPan(e.clientX,e.clientY,e.deltaX*unit,e.deltaY*unit)||state.search||state.viewer){
      e.preventDefault();
      return;
    }
    if(!e.cancelable||!e.deltaY||e.shiftKey)return;
    // Use the browser's scroll range, but submit this offset on the next
    // frame rather than waiting for an asynchronous compositor notification.
    e.preventDefault();
    // Fractional trackpad deltas can otherwise round to zero on every event.
    const target=window.scrollY+remainder+e.deltaY*unit;
    window.scrollTo({top:target,behavior:'instant'});
    scrollPage();
    remainder=Math.abs(target-window.scrollY)<1?target-window.scrollY:0;
  },{passive:false});
  let touch;
  on(canvas,'touchstart',e=>{touch=e.touches.length===1?e.touches[0]:null},{passive:true});
  on(canvas,'touchmove',e=>{
    if(!touch||e.touches.length!==1||!owns())return;
    const prev=touch;
    touch=e.touches[0];
    if(toPan(prev.clientX,prev.clientY,prev.clientX-touch.clientX,prev.clientY-touch.clientY)||state.search)e.preventDefault();
  },{passive:false});
  const selection=textSelection(surface,on,hit);
  function pointer(x,y){
    if(!owns()||state.reduced||state.search||state.viewer||x<0||y<0){
      if(!state.pointer)return;
      state.pointer=null;
    }else{
      if(state.pointer?.[0]===x&&state.pointer[1]===y)return;
      state.pointer=[x,y];
    }
    surface.motion();
  }
  function hover(key){
    if(key===state.hot)return;
    state.hot=key;
    canvas.style.cursor=refs.get(key)?.matches('input')?'text':(refs.has(key)||key==='query-clear')?'pointer':'';
    if(state.search&&refs.get(key)?.role==='option'){
      refs.get(key).dispatchEvent(new PointerEvent('pointermove'));
    }
    if(!state.reduced){
      const to=key==='hero-stack'?1:0;
      if(to!==(surface.to??0)){
        surface.to=to;
        const start=performance.now(),from=state.hover||0;
        const step=now=>{
          if(!owns()||surface.to!==to)return;
          state.hover=from+(to-from)*(1-Math.max(0,1-(now-start)/580)**3);
          surface.motion();
          if(now-start<580)requestAnimationFrame(step);
        };
        requestAnimationFrame(step);
      }
    }
    surface.motion();
  }
  on(canvas,'pointermove',e=>{
    if(!owns()||e.pointerType==='touch')return;
    if(selection.dragging())return;
    pointer(e.clientX,e.clientY);
    const key=hit(e);
    hover(key);
    if(!key)canvas.style.cursor=surface.wasm.text_at(e.clientX,e.clientY)?'text':'';
  });
  const leave=()=>{pointer(-1,-1);hover('')};
  on(canvas,'pointerleave',leave);
  on(window,'blur',leave);
  on(document,'visibilitychange',()=>{if(document.hidden)leave()});
  const activate=e=>{
    if(!owns()||e.button===2||selection.consumeClick(e))return;
    const key=hit(e);
    if(key==='query-clear'){
      const query=refs.get('query');
      query.value='';
      query.dispatchEvent(new Event('input',{bubbles:true}));
      query.focus({preventScroll:true});
      return;
    }
    const el=refs.get(key);
    if(!el){
      if(state.menu)refs.get('menu').click();
      return;
    }
    if((e.ctrlKey||e.metaKey||e.button===1||e.shiftKey)&&el.href){
      window.open(el.href,'_blank','noopener,noreferrer');
      return;
    }
    if(el.matches('input')){
      el.focus({preventScroll:true});
      return;
    }
    el.click();
    if(el.matches('.code-tab'))surface.save?.();
    if(key!=='menu'&&document.querySelector('#nav.open'))refs.get('menu').click();
    queueMicrotask(update);
  };
  on(canvas,'click',activate);
  on(canvas,'auxclick',activate);
  function scrollPage(){
    if(!owns()||state.scroll===window.scrollY)return;
    remainder=0;
    state.scroll=window.scrollY;
    surface.save?.();
    surface.motion();
  }
  on(window,'scroll',scrollPage,{passive:true});
  on(viewerNode(),'close',update);
  function viewerNode(){return document.getElementById('viewer')}
  on(document,'input',update);
  on(document,'selectionchange',()=>{if(document.activeElement?.matches('input'))update()});
  on(document,'focusin',e=>{
    if(!owns())return;
    const key=e.target.dataset?.oxiId;
    state.focus=key||'';
    surface.reveal=key;
    const y=scene()?.anchors[key];
    if(Number.isFinite(y)&&!e.target.closest('.mast, dialog')&&(y<window.scrollY+76||y>window.scrollY+innerHeight-60)){
      window.scrollTo(0,Math.max(0,y-110));
    }
    update();
  });
  on(document,'focusout',()=>{state.focus='';queueMicrotask(update)});
  on(document,'keydown',e=>{
    if(!owns()||e.isComposing)return;
    if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='f'){surface.exit();return}
    if(e.key==='Escape'&&state.viewer){refs.get('viewer-close')?.click();return}
    if(e.key==='Escape'&&state.search){refs.get('escape')?.click();return}
    if(e.key==='Tab'&&state.search){
      e.preventDefault();
      refs.get(document.activeElement===refs.get('query')?'escape':'query')?.focus({preventScroll:true});
    }
    queueMicrotask(update);
  },{capture:true});
  function modality(){
    const dialog=document.querySelector('dialog[open]');
    for(const el of document.querySelectorAll('body>:is(.mast,main,footer,.skip)'))el.inert=!!dialog;
  }
  modality();
  const observer=new MutationObserver(()=>{modality();update()});
  for(const el of document.querySelectorAll('header,main,footer,#finder,#viewer,.notice')){
    observer.observe(el,{childList:true,subtree:true,attributes:true,attributeFilter:['open','hidden','aria-pressed','aria-selected','class','placeholder']});
  }
  observer.observe(document.documentElement,{attributes:true,attributeFilter:['data-theme','lang']});
  signal.addEventListener('abort',()=>{
    observer.disconnect();
    for(const el of document.querySelectorAll('body>:is(.mast,main,footer,.skip)'))el.inert=false;
  },{once:true});
  const rm=matchMedia('(prefers-reduced-motion: reduce)');
  on(rm,'change',()=>{state.reduced=rm.matches;state.pointer=null;surface.invalidate()});
  on(document,'compositionstart',()=>{surface.composing=true});
  on(document,'compositionend',()=>{surface.composing=false;update()});
}
