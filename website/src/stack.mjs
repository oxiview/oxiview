// A projected exploded view of the framework layers. The plates share an
// outline. Separate faces and rim strokes give the glass its thickness.
const loop = (n, draw) => Array.from({length:n}, (_,i)=>draw(i)).join('');
const contour = 'M-24 -119 Q0 -132 24 -119 L213 -19 Q248 0 213 19 L24 119 Q0 132 -24 119 L-213 19 Q-248 0 -213 -19Z';
const rim = 'M-230.5 0 Q-230.5 9.5 -213 19 L-24 119 Q0 132 24 119 L213 19 Q230.5 9.5 230.5 0';
const edge = rim+' V15 Q230.5 24.5 213 34 L24 134 Q0 147 -24 134 L-213 34 Q-230.5 24.5 -230.5 15 Z';
const defs = `<defs>
  <path id="plate" d="${contour}"/>
  <path id="edge" d="${edge}"/>
  <path id="rim" d="${rim}"/>
  <clipPath id="face"><use href="#plate"/></clipPath>
  <linearGradient id="glass" x1="0" x2="0.91" y1=".12" y2=".97">
    <stop stop-color="#9698c5"/><stop offset=".18" stop-color="#303051"/><stop offset=".33" stop-color="#242140"/>
    <stop offset=".55" stop-color="#15152c"/><stop offset=".7" stop-color="#27254b"/><stop offset=".9" stop-color="#48417c"/><stop offset="1" stop-color="#b1a8ed"/>
  </linearGradient>
  <linearGradient id="edge-light">
    <stop stop-color="#fff"/><stop offset=".04" stop-color="#8175ca"/><stop offset=".18" stop-color="#c5c1ff"/>
    <stop offset=".37" stop-color="#5a4da1"/><stop offset=".49" stop-color="#b6acff"/><stop offset=".5" stop-color="#fff"/>
    <stop offset=".52" stop-color="#9698ff"/><stop offset=".65" stop-color="#6d67c1"/><stop offset=".89" stop-color="#dddafe"/>
    <stop offset=".965" stop-color="#8884d1"/><stop offset="1" stop-color="#fff"/>
  </linearGradient>
  <linearGradient id="thickness">
    <stop stop-color="#aeafff"/><stop offset=".007" stop-color="#747597"/><stop offset=".038" stop-color="#1c1b3e"/><stop offset=".071" stop-color="#3a386a"/>
    <stop offset=".19" stop-color="#171534"/><stop offset=".39" stop-color="#4a4283"/><stop offset=".45" stop-color="#343064"/>
    <stop offset=".49" stop-color="#9393d8"/><stop offset=".501" stop-color="#e4e5ff"/><stop offset=".51" stop-color="#8082dc"/>
    <stop offset=".55" stop-color="#272855"/><stop offset=".59" stop-color="#242454"/><stop offset=".78" stop-color="#534792"/>
    <stop offset=".89" stop-color="#35315e"/><stop offset=".97" stop-color="#232349"/><stop offset=".994" stop-color="#8079db"/><stop offset="1" stop-color="#eee"/>
  </linearGradient>
  <linearGradient id="lit-edge">
    <stop stop-color="#bbbdff"/><stop offset=".04" stop-color="#8079ff"/><stop offset=".11" stop-color="#4f27db"/>
    <stop offset=".29" stop-color="#8b60ff"/><stop offset=".46" stop-color="#6639fa"/><stop offset=".5" stop-color="#dfceff"/>
    <stop offset=".55" stop-color="#915bff"/><stop offset=".82" stop-color="#5841ff"/><stop offset=".94" stop-color="#8179ff"/><stop offset="1" stop-color="#c5c6ff"/>
  </linearGradient>
  <linearGradient id="specular" x1=".01" y1="0" x2=".86" y2=".72">
    <stop stop-color="#fff" stop-opacity=".6"/><stop offset=".29" stop-color="#dce2ff" stop-opacity=".035"/>
    <stop offset=".48" stop-color="#b4bbff" stop-opacity="0"/><stop offset=".76" stop-color="#aa9fff" stop-opacity=".065"/>
    <stop offset=".77" stop-color="#aba5ef" stop-opacity="0"/><stop offset="1" stop-color="#6f5acb" stop-opacity=".25"/>
  </linearGradient>
  <linearGradient id="glint"><stop stop-color="#fff" stop-opacity="0"/><stop offset=".48" stop-color="#e8e8ff" stop-opacity=".85"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient>
  <radialGradient id="core"><stop stop-color="#faf3ff"/><stop offset=".31" stop-color="#e8d3ff"/><stop offset=".59" stop-color="#9d69ff"/><stop offset=".78" stop-color="#7542ff"/><stop offset="1" stop-color="#382594"/></radialGradient>
  <radialGradient id="bounce"><stop stop-color="#cbb8ff" stop-opacity=".86"/><stop offset=".6" stop-color="#875eff" stop-opacity=".63"/><stop offset="1" stop-color="#5845f4" stop-opacity="0"/></radialGradient>
  <linearGradient id="silver" x2=".2" y2="1"><stop stop-color="#fff"/><stop offset=".35" stop-color="#ecebff"/><stop offset=".85" stop-color="#c0c1ff"/><stop offset="1" stop-color="#fcfbff"/></linearGradient>
  <linearGradient id="bevel"><stop stop-color="#8286c2"/><stop offset=".35" stop-color="#d2d6ff"/><stop offset=".5" stop-color="#6f67c2"/><stop offset=".91" stop-color="#a1a3fb"/><stop offset="1" stop-color="white"/></linearGradient>
  <pattern id="wafer" width="18" height="9.52" patternUnits="userSpaceOnUse">
    <path d="M0 0L18 9.52M0 9.52L18 0" stroke="#ebeaff" stroke-width=".35" opacity=".42"/><circle r=".86" fill="white" cx="9" cy="4.76"/>
  </pattern>
  <pattern id="iso" width="80" height="42.33" patternUnits="userSpaceOnUse">
    <path d="M0 0L80 42.33M0 42.33L80 0" fill="none" stroke="currentColor" stroke-width=".65" opacity=".26"/>
    <circle cx="40" cy="21.166" r="1" fill="currentColor"/>
  </pattern>
  <radialGradient id="fade"><stop offset=".35" stop-color="#fff"/><stop offset="1" stop-color="#000"/></radialGradient>
  <mask id="field"><ellipse cx="366" cy="280" rx="405" ry="285" fill="url(#fade)"/></mask>
  ${[2,5,12,22,35].map(n=>`<filter id="f${n}" x="-80%" y="-150%" width="260%" height="400%"><feGaussianBlur stdDeviation="${n}"/></filter>`).join('')}
  <path id="glyph" fill-rule="evenodd" d="M0 -55L91 -27.5V27.5L0 55L-91 27.5V-27.5Z M0 -29L-48 -14.5V14.5L0 29L48 14.5V-14.5Z"/>
</defs>`;

function traces() {
  return loop(4,i=>`<g transform="scale(${i&1?-1:1} ${i&2?-1:1})">
    ${loop(10,k=>{
        const start=75+k*10, y=12+(k%4)*4;
        return `<path d="M${start} ${y} l${(k%3+1)*9} ${(k%3+1)*4.8} v11 l-72 38" fill="none" stroke="#abafe7" stroke-width=".55"/>
        <circle cx="${start}" cy="${y}" r="1.2" fill="#e4e5ff"/>`;
    })}
  </g>`);
}

function glint(x,y,scale=1){
  return `<g transform="translate(${x} ${y}) scale(${scale})">
    <circle r="4" fill="#cdd1ff" filter="url(#f5)"/><ellipse rx="16" ry=".85" fill="url(#glint)"/>
    <circle r="1.8" fill="white"/>
  </g>`;
}

function plate(i) {
  const bright=i===1, top=i===2;
  const edgeColor=bright?'#d0c6ff':'url(#edge-light)';
  return `<g transform="translate(362 ${[352,258,161][i]})">
  <g class="plate-${i}">
    <use class="cast-shadow" href="#plate" transform="translate(0 47)" fill="#080624" opacity=".83" filter="url(#f22)"/>
    ${bright?'<use href="#plate" fill="#623dff" filter="url(#f35)"/><use href="#plate" transform="translate(0 10)" fill="#8559ff" filter="url(#f12)"/>':''}
    <use href="#edge" fill="url(#${bright?'lit-edge':'thickness'})" stroke="${edgeColor}" stroke-width=".85"/>
    <use href="#rim" transform="translate(0 12)" stroke="${edgeColor}" fill="none" opacity=".48"/>
    <use href="#rim" transform="translate(0 4)" stroke="${edgeColor}" fill="none" opacity=".36"/>
    <use href="#plate" fill="url(#${bright?'core':'glass'})" fill-opacity="${top?.93:1}" stroke="${edgeColor}" stroke-width="1.4"/>
    <g clip-path="url(#face)">
      ${!top?`<use href="#plate" fill="url(#wafer)" opacity="${bright?.50:.35}"/><g opacity=".55">${traces()}</g>`:''}
      ${i===0?'<ellipse rx="216" ry="110" cy="-18" fill="url(#bounce)"/>':''}
      ${bright?'<use href="#rim" stroke="#fff" stroke-width="6" fill="none" filter="url(#f5)"/><use href="#plate" fill="none" transform="scale(.92)" stroke="#d0aaff" opacity=".8"/><ellipse rx="172" ry="25" cy="66" fill="#e2bbff" filter="url(#f22)" opacity=".72"/>':''}
      ${top?`<ellipse fill="url(#bounce)" rx="205" ry="94" cy="86" opacity=".56"/>
      <use href="#plate" fill="url(#specular)"/><use href="#plate" fill="url(#wafer)" opacity=".14"/>
      <path d="M-234 28L-38 -128H-3L-180 68ZM36 148L277 -75L204 -88L-32 130Z" fill="#fff" opacity=".032"/>`:''}
    </g>
    <use href="#plate" transform="scale(.974)" fill="none" stroke="${edgeColor}" stroke-width=".75" opacity=".53"/>
    <use href="#rim" fill="none" stroke="${edgeColor}" stroke-width="${bright?2:1.4}"/>
    <use href="#rim" fill="none" stroke="#f1eaff" stroke-width="2" stroke-linecap="round" pathLength="100" stroke-dasharray="18 500" class="gleam" opacity=".9"/>
    ${glint(-211,20,.7)}${glint(0,125.5,1)}${glint(159,47,.65)}
    ${top?`<g transform="translate(0 -2)">
      <use href="#glyph" fill="#9f8bff" filter="url(#f12)" opacity=".58"/>
      <use href="#glyph" fill="#080322" filter="url(#f5)" transform="translate(0 5)"/>
      ${loop(7,j=>`<use href="#glyph" fill="url(#bevel)" y="${-j}"/>`)}
      <use href="#glyph" fill="url(#silver)" y="-7" stroke="white" stroke-width=".8"/>
      <path d="M0 -62L91 -34.5L48 -21.5L0 -36L-48 -21.5L-91 -34.5Z" fill="white" opacity=".89"/>
      <path d="M0 48L91 20.5V-34.5L48 -21.5V7.5L0 22Z" fill="#bcb4ff" opacity=".52"/>
    </g>`:''}
  </g></g>`;
}

export function stack() {
  const tracks = ['M-40 334L84 268Q94 262 107 268L188 310L248 278',
    'M737 371L592 294Q583 289 573 294L504 331L472 314',
    'M666 66L554 125L475 82L392 126','M20 113L177 196L280 141',
    'M149 506L149 427L254 371','M582 516V429L505 388'];
  return `<svg class="stack" viewBox="0 0 720 530" fill="none" aria-hidden="true" xmlns="http://www.w3.org/2000/svg">
    ${defs}
    <g mask="url(#field)">
      <path d="M-44 -10H800V560H-44Z" fill="url(#iso)" opacity=".68"/>
      <g stroke="currentColor" stroke-width=".9" opacity=".56" stroke-dasharray="3 6">
        <path d="M131.5 19V437M592.5 36V475M362 -5V550M11 98L702 464M20 464L705 101"/>
      </g>
      ${tracks.map((path,i)=>`<path d="${path}" stroke="currentColor" stroke-width="1"/><path class="trace" d="${path}" pathLength="100" stroke="#a5a0ff" stroke-width="1.4" stroke-dasharray="13 100" style="animation-delay:-${i*1.43}s"/>`).join('')}
    </g>
    ${[[84,268],[592,294],[554,125],[149,427],[582,429],[131,161],[592,161],[362,35]].map(([x,y])=>`<circle cx="${x}" cy="${y}" r="2.5" fill="#afabff"/><circle cx="${x}" cy="${y}" r="5" stroke="#b5affe" opacity=".24"/>`).join('')}
    <ellipse cx="366" cy="337" rx="226" ry="120" fill="url(#bounce)" filter="url(#f35)" opacity=".7"/>
    ${[0,1,2].map(plate).join('')}
  </svg>`;
}
