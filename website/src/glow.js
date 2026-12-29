// One light source in viewport coordinates. WebGPU has its own scene pass.
const cards='.spotlight,.tile,.design-banner,.detail-art,.codebox,.swatch,.icon-board button,.scale';
const radius=166;

export function installGlow(){
  const html=document.documentElement;
  const reduced=matchMedia('(prefers-reduced-motion: reduce)');
  const field=document.createElement('div');
  field.className='pointer-light';
  field.ariaHidden='true';
  field.hidden=true;
  document.body.append(field);

  let point,frame=0;
  const nearby=new Set();
  const lit=new Set();
  function clearCard(card){
    card.removeAttribute('data-pointer-light');
    card.style.removeProperty('--light-x');
    card.style.removeProperty('--light-y');
    lit.delete(card);
  }
  function reset(){
    point=null;
    cancelAnimationFrame(frame);
    frame=0;
    field.hidden=true;
    for(const card of lit)clearCard(card);
  }
  function active(){
    return !html.dataset.render && !reduced.matches && !document.hidden &&
      !document.querySelector('dialog[open]');
  }
  function render(){
    frame=0;
    if(!point||!active()){reset();return}
    const {x,y}=point;
    // Finish geometry reads before touching styles. Only nearby cards
    // participate, including the neighbors on either side of a gutter.
    const hits=[];
    for(const card of nearby){
      const b=card.getBoundingClientRect();
      if(x>=b.left-radius&&x<=b.right+radius&&y>=b.top-radius&&y<=b.bottom+radius){
        hits.push([card,x-b.left-card.clientLeft,y-b.top-card.clientTop]);
      }
    }
    field.hidden=false;
    field.style.transform='translate3d('+x+'px,'+y+'px,0)';
    for(const card of lit)if(!hits.some(([target])=>target===card))clearCard(card);
    for(const [card,dx,dy] of hits){
      if(!lit.has(card)){
        card.setAttribute('data-pointer-light','');
        lit.add(card);
      }
      card.style.setProperty('--light-x',dx+'px');
      card.style.setProperty('--light-y',dy+'px');
    }
  }
  function schedule(){
    if(point&&!frame)frame=requestAnimationFrame(render);
  }
  const observer=new IntersectionObserver(entries=>{
    for(const entry of entries){
      if(entry.isIntersecting)nearby.add(entry.target);
      else nearby.delete(entry.target);
    }
    schedule();
  },{rootMargin:radius+'px'});

  function sync(){
    reset();
    observer.disconnect();
    nearby.clear();
    if(active())for(const card of document.querySelectorAll(cards))observer.observe(card);
  }
  const mode=new MutationObserver(sync);
  mode.observe(html,{attributes:true,attributeFilter:['data-render']});
  for(const dialog of document.querySelectorAll('dialog')){
    mode.observe(dialog,{attributes:true,attributeFilter:['open']});
  }
  document.addEventListener('pointermove',e=>{
    if(html.dataset.render||reduced.matches)return;
    if(e.pointerType==='touch'||e.clientY<(innerWidth<=850?63:73)){
      if(point)reset();
      return;
    }
    if(point?.x===e.clientX&&point?.y===e.clientY)return;
    point={x:e.clientX,y:e.clientY};
    schedule();
  },{passive:true});
  document.addEventListener('pointerleave',reset);
  document.addEventListener('pointercancel',reset);
  document.addEventListener('visibilitychange',sync);
  document.addEventListener('transitionend',e=>{if(e.propertyName==='transform')schedule()});
  reduced.addEventListener('change',sync);
  addEventListener('scroll',schedule,{passive:true});
  addEventListener('resize',schedule);
  addEventListener('blur',reset);
  addEventListener('pagehide',reset);
  addEventListener('oxi-route',sync);
  sync();
}
