// Share content and actionable semantic nodes. Never sample a screenshot,
// computed CSS, client rectangles or the browser's text wrapping here.
import {codeData,tiles,libraryData} from './library-data.js';

const one=(s,root=document)=>root.querySelector(s);
const all=(s,root=document)=>[...root.querySelectorAll(s)];
const text=el=>el?.textContent.trim()||'';
const action=el=>el?.dataset.oxiId||'';
const link=el=>({action:action(el),text:text(el),current:el?.hasAttribute('aria-current')});
const links=selector=>all(selector).map(link);

function shelf(name){
  const section=one(name);
  return {title:text(one('h2',section)),link:link(one('.textlink',section))};
}

function home(manifest) {
  const title=one('.intro h1');
  return {
    line1:title.firstChild.textContent,line2:text(one('span',title)),
    lead:text(one('.intro p')),
    release:{...link(one('.release')),text:text(one('.release span+span'))},
    actions:links('.hero-actions a'),
    install:{...link(one('.install')),text:one('.install').dataset.clip},
    glass:{
      title:text(one('#perf-title')),device:text(one('.perf-meta p')),link:link(one('.perf-meta a')),
      results:all('.perf-strip dl div').map(el=>({label:text(one('dt',el)),value:text(one('dd',el))}))
    },
    shelf:shelf('.shelf'),
    spots:all('.spotlight').map(el=>({...link(one('a',el)),play:action(one('.play-link',el))})),
    features:{
      overline:text(one('.features .overline')).toUpperCase(),
      title:text(one('.features h2')),
      rows:all('.row-feature').map(el=>({title:text(one('h3',el)),desc:text(one('p',el))})),
      code:codeData(one('.features .codebox')),link:link(one('.features a'))
    },
    examples:shelf('.example-shelf'),tiles:tiles(manifest),
    banner:{label:text(one('.design-banner .overline')).toUpperCase(),
      desc:text(one('.design-banner p')),link:link(one('.design-banner a'))}
  };
}

const fixed={
  skip:'.skip',brand:'.bar .brand',git:'.bar .gitlink',x:'.bar .xlink',lang:'#language',theme:'#theme',
  search:'[data-search]',menu:'#open-nav',mode:'#mode',query:'#query',escape:'#finder [data-close]',
  'foot-brand':'.foot .brand','foot-git':'.foot .gitlink','foot-x':'.foot .xlink',
  'viewer-close':'#viewer [data-close]',pop:'#pop',zoom:'#zoom',
  mit:'.license a:first-child',apache:'.license a:last-child',
};

let next=0;
export function project(manifest,refs){
  refs.clear();
  for(const [key,selector] of Object.entries(fixed)){
    const el=one(selector);
    if(el)el.dataset.oxiId=key;
  }

  all('main [data-copy]').forEach((el,i)=>el.dataset.oxiId='copy-'+i);
  for(const el of all('a,button,input')){
    const id=el.dataset.oxiId||'a'+(++next);
    el.dataset.oxiId=id;
    refs.set(id,el);
  }
  const field=one('#query');
  const finder=one('#finder');
  return {
    icons:manifest.symbols,
    zh:document.documentElement.lang==='zh-CN',
    light:document.documentElement.dataset.theme==='light',
    shortcut:text(one('[data-shortcut]')),
    nav:links('#nav a'),footer:links('.foot nav a'),stars:text(one('[data-stars]')),
    menu:one('#nav').classList.contains('open'),
    notice:text(one('.notice')),skip:text(one('.skip')),
    home:one(".hero")?home(manifest.images):null,
    page:libraryData(manifest.images),
    viewer:one('#viewer').open?{title:text(one('#demo-name')),pop:text(one('#pop')),
      zoom:one('#zoom').hidden?null:text(one('#zoom'))}:null,
    search:finder.open?{
      hint:field.placeholder,value:field.value,empty:text(one('.empty',finder))||(!one('#results a')?text(one('#results')):''),
      before:field.value.slice(0,field.selectionStart),through:field.value.slice(0,field.selectionEnd),
      results:all('#results a').map(el=>({action:action(el),text:text(one('.finder-label',el)),
        icon:el.dataset.icon,heading:(el.dataset.heading||'').toUpperCase(), active:el.getAttribute('aria-selected')==='true'}))
    }:null
  };
}
