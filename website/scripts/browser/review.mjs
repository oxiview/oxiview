// Offline viewer for the actual matched PNGs emitted by parity.mjs.
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';

export async function review(directory,report){
  const pairs=report.comparisons.slice().sort((a,b)=>b.mae-a.mae);
  const options=pairs.map(p=>`<option>${p.stem}</option>`).join('');
  const rows=pairs.map(p=>`<article hidden>
    <p>Mean absolute channel error <b>${p.mae.toFixed(2)} / 255</b> ·
    Pixels above 16 in any channel <b>${(100*p.fractionAbove16).toFixed(1)}%</b> ·
    ${p.width} × ${p.height} CSS px at ${p.dpr}×</p>
    <section>${[['Web',p.web],['WebGPU',p.webgpu],['Absolute difference',p.diff]].map(([label,file])=>
      `<figure><figcaption>${label}</figcaption><a href="./${file}"><img data-path="./${file}" alt="${label}"></a></figure>`
    ).join('')}</section></article>`).join('\n');
  await writeFile(join(directory,'index.html'),`<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>oxiview · WebGPU review</title>
<style>
body{font:15px/1.6 system-ui,sans-serif;color:#e8e6fd;background:#0c0d13;margin:3vw}
h1{font-size:clamp(24px,3vw,36px);letter-spacing:-.04em;margin:0}
p,figcaption{color:#abaac0}b{color:#e8e6fd}a{color:#c2b3ff}
nav{display:flex;align-items:center;gap:10px;flex-wrap:wrap}
select,button{color:inherit;border:1px solid #3f4056;background:#191927;padding:9px 15px;border-radius:8px;font:inherit;max-width:100%}
figure{margin:0;min-width:0}figcaption{margin-bottom:6px}
img{display:block;width:100%;object-fit:contain;max-height:70vh;background:#171822}
section{display:grid;grid-template-columns:repeat(3,1fr);gap:1.3vw}
@media(max-width:830px){section{grid-template-columns:1fr}}
</style></head><body>
<h1>oxiview · WebGPU review</h1>
<p>${report.pages.length} route checks · ${pairs.length} image pairs · Ordered by largest difference ·
<a href="./report.json">Measurements</a></p>
<nav><button id="prev" aria-label="Previous">←</button><select aria-label="Image pair">${options}</select><button id="next" aria-label="Next">→</button></nav>
${rows}
<script>
const select=document.querySelector('select');
const rows=[...document.querySelectorAll('article')];
function show(n){
  const i=(n+rows.length)%rows.length;
  select.selectedIndex=i;
  rows.forEach((row,k)=>row.hidden=k!==i);
  for(const img of rows[i].querySelectorAll('img[data-path]')){
    img.src=img.dataset.path;
    img.removeAttribute('data-path');
  }
}
select.onchange=()=>show(select.selectedIndex);
document.querySelector('#prev').onclick=()=>show(select.selectedIndex-1);
document.querySelector('#next').onclick=()=>show(select.selectedIndex+1);
show(0);
</script></body></html>`);
}
