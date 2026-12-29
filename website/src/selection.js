// The Rust layout owns hit testing and highlights. A native range mirrors
// only the completed selection for browser copy commands and context menus.
export function textSelection(surface,on,hit){
  const {canvas,refs,state,signal,wasm}=surface;
  let drag,mirror,suppress=false,raf=0;
  function retire(){
    cancelAnimationFrame(raf);
    raf=0;
    drag=null;
  }
  function removeMirror(){
    if(!mirror)return;
    if(mirror.contains(getSelection()?.anchorNode))getSelection().removeAllRanges();
    mirror.remove();
    mirror=null;
  }
  function clear(){
    retire();
    removeMirror();
    if(surface.active&&wasm.clear_selection())surface.redraw();
  }
  function publish(){
    removeMirror();
    const value=wasm.selected_text();
    if(!value)return;
    const selection=getSelection();
    if(!selection)return;
    mirror=document.createElement('span');
    mirror.className='sr';
    mirror.ariaHidden='true';
    mirror.style.whiteSpace='pre';
    mirror.textContent=value;
    document.body.append(mirror);
    const range=document.createRange();
    range.selectNodeContents(mirror);
    selection.removeAllRanges();
    selection.addRange(range);
  }
  function editorAt(input,x,y,clicks){
    return wasm.editor_span(input.value,x,y,clicks);
  }
  function down(e){
    if(!surface.active||e.button!==0||e.sourceCapabilities?.firesTouchEvents)return;
    suppress=false;
    const key=hit(e);
    const el=refs.get(key);
    const x=e.clientX,y=e.clientY;
    const clicks=e.detail||1;
    if(el?.matches('input')){
      e.preventDefault();
      clear();
      inputStart(el,x,y,clicks,e.shiftKey);
      return;
    }
    if(state.search||state.viewer||el?.matches('button')||e.ctrlKey||e.metaKey||e.altKey){
      clear();
      return;
    }
    if(e.shiftKey&&mirror&&!el){
      e.preventDefault();
      wasm.select_text(x,y,1,true);
      surface.redraw();
      publish();
      suppress=true;
      return;
    }
    clear();
    if(!wasm.select_text(x,y,clicks,false))return;
    if(document.activeElement?.matches('input'))document.activeElement.blur();
    e.preventDefault();
    drag={x,y,firstX:x,firstY:y,clicks};
    if(clicks>1){
      suppress=true;
      surface.redraw();
    }
  }
  function inputStart(input,x,y,clicks,extend){
    const [start,end]=editorAt(input,x,y,clicks);
    const anchor=extend&&document.activeElement===input?input.selectionStart:start;
    input.focus({preventScroll:true});
    input.setSelectionRange(Math.min(anchor,end),Math.max(anchor,end),end<anchor?'backward':'forward');
    drag={input,anchor,firstX:x,firstY:y,clicks};
    surface.refresh();
  }
  function adjust(){
    if(wasm.select_text(drag.x,drag.y,1,true))surface.redraw();
  }
  function edgeScroll(){
    raf=0;
    if(!drag||!surface.active||drag.input)return;
    const top=innerWidth<=850?63:73;
    const dy=Math.min(30,Math.max(-30,drag.y<top?drag.y-top:drag.y-innerHeight+12));
    if(dy<=0&&drag.y>=top)return;
    const before=scrollY;
    window.scrollBy({top:dy,behavior:'instant'});
    if(scrollY!==before){
      adjust();
      raf=requestAnimationFrame(edgeScroll);
    }
  }
  function move(e){
    if(!drag||!surface.active)return;
    if(!(e.buttons&1)){up();return}
    const x=e.clientX,y=e.clientY;
    if(!drag.moved&&Math.hypot(x-drag.firstX,y-drag.firstY)<3)return;
    e.preventDefault();
    drag.moved=true;
    suppress=true;
    if(drag.input){
      const {input,anchor,firstY}=drag;
      const [end]=editorAt(input,x,firstY,1);
      input.setSelectionRange(Math.min(anchor,end),Math.max(anchor,end),end<anchor?'backward':'forward');
      surface.refresh();
      return;
    }
    drag.x=x;
    drag.y=y;
    canvas.style.cursor='text';
    adjust();
    if(!raf)raf=requestAnimationFrame(edgeScroll);
  }
  function up(e){
    if(!drag)return;
    if(surface.active&&!drag.input){
      if(drag.moved&&e){drag.x=e.clientX;drag.y=e.clientY;adjust()}
      if(drag.moved||drag.clicks>1)publish();
      else wasm.clear_selection();
    }
    retire();
  }
  on(canvas,'mousedown',down);
  on(window,'mousemove',move);
  on(window,'mouseup',up);
  on(window,'blur',retire);
  on(window,'resize',clear);
  on(window,'oxi-route',clear);
  on(document,'input',e=>{if(!drag?.input&&e.target.matches?.('input'))clear()});
  on(document,'focusin',e=>{if(!drag?.input&&e.target.matches?.('input'))clear()});
  on(document,'keydown',e=>{if(e.key==='Escape'&&!e.isComposing)clear()});
  on(document,'copy',e=>{
    if(!mirror||!e.clipboardData||!mirror.contains(getSelection()?.anchorNode))return;
    e.clipboardData.setData('text/plain',mirror.textContent);
    e.preventDefault();
  });
  signal.addEventListener('abort',()=>{retire();removeMirror()},{once:true});
  return {
    dragging:()=>!!drag,
    consumeClick(e){
      const block=suppress&&e.detail>0;
      suppress=false;
      if(block)e.preventDefault();
      return block;
    }
  };
}
