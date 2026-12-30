import {stack} from './stack.mjs';
import {codebox,icon,launch,route} from './ui.mjs';
import {tile} from './catalog.mjs';

function telemetry() {
  const line='M-6 139 C15 142 21 115 37 116 S52 133 72 128 S95 83 116 84 S132 115 149 108 S168 79 178 82 S201 97 219 87 S241 45 266 50 S288 94 311 87 S335 83 347 69 S373 50 406 59';
  const line2='M-5 161Q24 147 36 153T71 151T110 135T153 129T198 117T233 119T277 101T316 112T360 103T410 87';
  return `<svg class="chart-art" viewBox="0 0 400 190" preserveAspectRatio="none" aria-hidden="true">
    <defs><linearGradient id="signal" x1="0" x2="1"><stop stop-color="#6967ec"/><stop offset=".65" stop-color="#b7abff"/><stop offset="1" stop-color="#8171fd"/></linearGradient>
    <linearGradient id="under" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#7960fa" stop-opacity=".48"/><stop offset="1" stop-color="#9f7aff" stop-opacity="0"/></linearGradient></defs>
    ${[32,65,98,131,164].map(y=>`<path d="M0 ${y} H400" stroke="currentColor" stroke-dasharray="3 5"/>`).join('')}
    <path d="${line}V190H-6Z" fill="url(#under)"/>
    <path d="${line2}" stroke="#38b9cb" stroke-width="1.6" opacity=".9" fill="none"/>
    <path d="${line}" stroke="url(#signal)" stroke-width="2.4" fill="none"/>
    <path d="M266 8V182" stroke="#c7c0ff" stroke-dasharray="3 4" opacity=".6"/>
    <circle cx="266" cy="50" r="13" fill="#8d7eff" opacity=".29"/>
    <circle cx="266" cy="50" r="5" fill="#ded8ff" stroke="#8b7cff" stroke-width="2"/>
  </svg>`;
}

function previews(ctx) {
  const {t,root,find,url,live}=ctx;
  const visuals=[
    ['streaming-telemetry','chart',telemetry(),t('Streaming telemetry','流式遥测')],
    ['clear-glass-studio','scenic',`<img src="${root}assets/luminous/alpine-ridge.webp" alt="" fetchpriority="high"><span class="glass-sample"><span>${icon('layers',26)}</span><b>${t('Glass','玻璃')}</b><span class="art-switch"></span></span>`,t('Clear Glass Studio','清透玻璃工作台')],
    ['border-trail','orbit',`<span class="beam-pill"><svg viewBox="0 0 220 58" aria-hidden="true">${Array.from({length:20},(_,i)=>`<rect width="218" height="56" x="1" y="1" rx="13" pathLength="100" stroke-dasharray="1.1 98.9" style="animation-delay:${-i*0.045}s;stroke:${i===19?'#fff':i>=13?'#71deff':'#8d75ff'};opacity:${Math.pow((i+1)/20,1.65)}"/>`).join('')}</svg>${icon('spark',21)}${t('Luminous','光迹')} ${icon('command',16)}</span>`,t('Border trail','边框光迹')]
  ];
  return visuals.map(([id,style,art,label])=>{
    const item=find(id);
    const action=launch(ctx,item,`<span class="sr">${t('Run','运行')} ${label}</span>`,'play-link');
    return `<article class="spotlight ${style}">
      <div class="spot-h"><a href="${url(route(item))}">${label} ${icon('external',16)}</a>${live?action:''}</div>
      <div class="spot-art" aria-hidden="true">${art}</div>
    </article>`;
  }).join('');
}

function performanceStrip({glass,t,repo}){
  const measurements=glass.map(({panes,adaptive})=>
    `<div><dt>${t(panes==='1'?'1 pane':panes+' panes',panes+' 层玻璃')}</dt><dd data-panes="${panes}">${adaptive} ms</dd></div>`).join('');
  return `<section class="perf-strip" aria-labelledby="perf-title"><div class="wrap">
    <div class="perf-meta">
      <h2 id="perf-title">${t('Adaptive glass · Offscreen P50','自适应玻璃 · 离屏 P50')}</h2>
      <p>M2 Pro · Metal · 1920 × 1200</p>
      <a class="textlink" href="https://github.com/${repo.slug}/blob/main/docs/performance/glass.md" target="_blank" rel="noopener">${t('Full results','查看实测数据')} ${icon('external',14)}</a>
    </div>
    <dl>${measurements}</dl>
  </div></section>`;
}

export function home(ctx) {
  const {t,url,find,version,live}=ctx;
  const demo = find('example-luminous-precision');
  const rust = `let name = signal(String::from("Rust"))?;

let greeting = text("", body.clone())
    .bind_text(move || {
        Ok(format!("Hello, {}!", name.get()?))
    });

let field = TextField::default()
    .bound_view("Name", body, name);`;
  return {
    body:`<section class="hero"><div class="wrap hero-in">
      <div class="intro">
        <a class="release" href="${url('docs/#releases')}"><span class="led"></span><span>v${version}</span><i></i>${t('What’s new','更新日志')} ${icon('next',13)}</a>
        <h1>${t('Native UI.','原生界面。')}<br><span>${t('Pure Rust.','纯粹 Rust。')}</span></h1>
        <p>${t('An open-source framework for building native desktop apps with GPU rendering, fine-grained reactivity, and a self-drawn component library.','开源的 Rust 原生桌面 UI 框架，融合 GPU 渲染、细粒度响应式更新与自绘组件库。')}</p>
        <div class="hero-actions"><a class="btn primary" href="${url('docs/')}">${t('Get started','快速上手')} ${icon('arrow')}</a>${live?launch(ctx,demo,t('Live demo','在线演示'),'btn secondary'):`<a class="btn secondary" href="${url('examples/')}">${t('See examples','查看示例')} ${icon('arrow')}</a>`}</div>
        <button class="install" data-clip="cargo add oxiview@=${version}" title="${t('Copy install command','复制安装命令')}"><span>$</span><code>cargo add oxiview@=${version}</code>${icon('copy',15)}</button>
      </div>
      <div class="diagram" aria-hidden="true">${stack()}</div>
    </div></section>
    ${performanceStrip(ctx)}
    <section class="wrap shelf">
      <div class="section-title"><h2>${t('Component showcase','组件展示')}</h2><a class="textlink" href="${url('components/')}">${t('All components','全部组件')} ${icon('arrow',16)}</a></div>
      <div class="spotlights">${previews(ctx)}</div>
    </section>
    <section class="features"><div class="wrap split">
      <div><span class="overline">${icon('code')} ${t('The framework','框架')}</span><h2>${t('From state to pixels.','从状态到像素。')}</h2>
      ${[
        ['branches',t('Fine-grained reactivity','细粒度响应式更新'),t('Bind a text node to a signal. Typing updates the greeting without rebuilding its parent view.','将文本节点绑定到信号，输入时只更新问候语，无需重建上层视图。')],
        ['cube',t('One scene, two renderers','同一场景，两种渲染方式'),t('Draw your app with wgpu, then render the same scene on the CPU for window-free tests.','通过 wgpu 绘制应用，在无窗口测试中用 CPU 渲染同一场景。')],
        ['pulse',t('Motion that settles','按需动效'),t('Springs preserve velocity when interrupted. Once motion settles, on-demand rendering lets the window rest.','弹簧动画中断时保留速度，运动停止后按需渲染让窗口回到空闲状态。')]
      ].map(([i,h,p])=>`<div class="row-feature">${icon(i,20)}<div><h3>${h}</h3><p>${p}</p></div></div>`).join('')}</div>
      <div>${codebox(ctx,[['Rust',rust]])}<a class="textlink" href="${url('docs/#first-window')}">${t('Build your first window','创建第一个窗口')} ${icon('arrow',16)}</a></div>
    </div></section>
    <section class="wrap example-shelf">
      <div class="section-title"><h2>${t('Built with oxiview','用 oxiview 构建')}</h2><a class="textlink" href="${url('examples/')}">${t('All examples','全部示例')} ${icon('arrow',16)}</a></div>
      <div class="tiles">${['example-desktop-workbench','example-markdown-editor-oxi','example-compositing-lab'].map(id=>tile(ctx,find(id))).join('')}</div>
    </section>
    <section class="wrap design-banner"><div><span class="overline">${t('Design systems','设计体系')}</span>
      <h2>Linear <span>+</span> Luminous</h2>
      <p>${t('Explore the palettes, type scales, icons and motion behind both design systems.','探索两套设计体系中的色板、字体、图标与动效。')}</p></div>
      <a class="btn secondary" href="${url('design/')}">${t('Explore design','探索设计')} ${icon('arrow')}</a>
    </section>`
  };
}
