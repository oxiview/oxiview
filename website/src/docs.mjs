import {codebox, esc, icon, launch} from './ui.mjs';

function firstWindow(t) {
  return `use std::time::Duration;
use oxiview::{Button, Size, TextField, WindowAttributes, node, run_view, signal, text};
use oxiview::style::linear::TypeRole;
use oxiview::style::{Edges, LayoutPatch, Length::{Percent, Points}, StylePatch};
use oxiview::text::linear_text_style;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let window = WindowAttributes {
        title: "Hello oxiview".into(),
        logical_size: Size::new(420.0, 184.0),
        resize_timeout: Duration::from_millis(250),
    };

    run_view(window, |_, tree| {
        let name = signal(String::from("Rust"))?;
        let colors = tree.linear_palette();
        let body = linear_text_style(TypeRole::BodyMd, colors.text_primary);
        let field = TextField::default()
            .bound_view("${t('Name','姓名')}", body.clone(), name);
        let greeting = text("", body.clone())
            .bind_text(move || Ok(format!("${t('Hello, {}!','你好，{}！')}", name.get()?)));
        let reset = Button::default().primary_view("${t('Reset','重置')}", body, move || {
            let _ = name.set("Rust".into());
        });

        let layout = LayoutPatch::column(Points(12.0))
            .size(Percent(1.0), Percent(1.0))
            .padding(Edges::all(Points(24.0)));
        Ok(node()
            .style_patch(StylePatch::layout(layout).with_background(colors.canvas))
            .children([field, greeting, reset]))
    })?;
    Ok(())
}`;
}

export function docs(ctx) {
  const {t, version, repo, url, find} = ctx;
  const title = t('Get started with oxiview', '快速上手 oxiview');
  const desc = t(
    'Build a native Rust window where typing a name updates a greeting. One signal connects the input, the label and a reset button.',
    '用 Rust 创建一个原生窗口。输入姓名时，问候语随之更新。输入框、文本和重置按钮共用一个信号。'
  );
  const sections = {
    install: t('Installation', '安装'),
    'first-window': t('Your first window', '第一个窗口'),
    run: t('Run the app', '运行应用'),
    examples: t('Run the examples', '运行示例'),
    releases: t('Release notes', '版本说明'),
    architecture: t('Architecture and APIs', '架构与 API'),
  };
  const heading = id => `<h2 id="${id}">${sections[id]}</h2>`;
  const link = (href, label) => `<a class="textlink" href="${esc(href)}">${esc(label)}</a>`;
  const github = `https://github.com/${repo.slug}`;
  const tag = `release/${version}`;
  const file = name => `${github}/blob/${tag}/${name}`;
  const api = `https://docs.rs/oxiview/${version}/oxiview/`;
  const terminal = command => codebox(ctx, [[t('Terminal', '终端'), command]]);
  const widgets = find('example-widget-gallery');
  const luminous = find('example-luminous-precision');
  const body = `<div class="wrap reading">
    <aside class="sidebar">
      <strong>${t('On this page', '本页目录')}</strong>
      ${Object.entries(sections).map(([id, name]) => `<a href="#${id}">${name}</a>`).join('')}
    </aside>
    <article class="prose">
      <span class="overline">${icon('book', 17)} oxiview / ${t('Docs', '文档')} / v${esc(version)}</span>
      <h1>${title}</h1>
      <p class="lead">${desc}</p>

      ${heading('install')}
      <p>${t('Use Rust 1.100.1 or newer and edition 2024. Create a binary project in a directory outside the oxiview workspace.', '使用 Rust 1.100.1 或更新版本，以及 Rust 2024 版次。在 oxiview 工作区之外新建一个可执行项目。')} ${link('https://rustup.rs/', t('Install Rust', '安装 Rust'))}</p>
      ${terminal('cargo new hello-oxiview --edition 2024\ncd hello-oxiview')}
      <p>${t('Add this line under <code>[dependencies]</code> in <code>Cargo.toml</code>. The leading <code>=</code> pins the crates.io release used in this guide.', '将下面一行添加到 <code>Cargo.toml</code> 的 <code>[dependencies]</code> 下。版本号前的 <code>=</code> 将依赖固定到本文使用的 crates.io 版本。')}</p>
      ${codebox(ctx, [['Cargo.toml', `oxiview = "=${version}"`]])}

      ${heading('first-window')}
      <p>${t('Replace the contents of <code>src/main.rs</code> with this program.', '用以下完整程序替换 <code>src/main.rs</code> 的内容。')}</p>
      ${codebox(ctx, [['Rust', firstWindow(t)]])}
      <p>${t('<code>run_view</code> builds the view once. The text field writes to <code>name</code> and <code>bind_text</code> reads it. When the signal changes, oxiview updates the greeting in the existing tree.', '<code>run_view</code> 构建一次视图。输入框向 <code>name</code> 写入内容，<code>bind_text</code> 读取它。信号变化时，oxiview 直接在已有的界面树中更新问候语。')}</p>

      ${heading('run')}
      <p>${t('From the project directory, launch the app on macOS or Windows. Type a name, then select <strong>Reset</strong> to restore <code>Rust</code>.', '在 macOS 或 Windows 的项目目录中启动应用。输入姓名，再点<strong>重置</strong>，输入框会恢复为 <code>Rust</code>。')}</p>
      ${terminal('cargo run')}
      <ul>
        <li><strong>macOS</strong> · ${t('Use macOS 14 or later with Metal.', '使用支持 Metal 的 macOS 14 或更新版本。')}</li>
        <li><strong>Windows x64</strong> · ${t('The Win32 backend is in preview. It tries DX12 first. Set <code>OXIVIEW_FORCE_CPU=1</code> to use CPU presentation for this window.', 'Win32 后端处于预览阶段，优先使用 DX12。设置环境变量 <code>OXIVIEW_FORCE_CPU=1</code> 可让此窗口使用 CPU 渲染。')}</li>
        <li><strong>Linux</strong> · ${t('Native windows are planned. Use <code>cargo check</code> for the program above or run the window-free example below.', '原生窗口仍在规划中。可用 <code>cargo check</code> 检查上面的程序，或运行下方的无窗口示例。')}</li>
      </ul>

      ${heading('examples')}
      <p>${t('In a separate directory, clone the matching source and run Widget Gallery without opening a window. This replay works on macOS, Windows and Linux.', '另选一个目录，克隆对应版本的源码，运行控件画廊的无窗口回放。macOS、Windows 和 Linux 均可运行。')}</p>
      ${terminal(`git clone --depth 1 --branch ${tag} ${github}.git\ncd oxiview\ncargo run --release -p widget-gallery -- --headless`)}
      <p>${t('On a supported desktop, omit <code>-- --headless</code> to open the gallery. Try the form validation and scroll through the virtual list.', '在支持原生窗口的桌面上，去掉 <code>-- --headless</code> 即可打开画廊，试用表单校验并滚动虚拟列表。')}</p>
      <p>${link(`${github}/tree/${tag}/examples/widget-gallery`, t('Widget Gallery source', '控件画廊源码'))} · ${link(url('examples/'), t('Browse examples', '浏览示例'))}</p>
      ${launch(ctx, widgets, t('Widget Gallery in WebGPU', 'WebGPU 控件画廊'), 'btn secondary')}

      ${heading('releases')}
      <p><strong>v${esc(version)}</strong> · ${t('This prerelease adds CPU-only builds for Windows and a separate packaging tool for Windows installers. The default renderer uses wgpu.', '这个预发布版本支持在 Windows 上构建仅使用 CPU 渲染的应用，并提供独立的 Windows 安装包制作工具。默认渲染器使用 wgpu。')}</p>
      <p>${link(file('CHANGELOG.md'), t('Changelog', '更新日志'))} · ${link(file('crates/oxiview-bundler/README.md'), t('Windows packaging', 'Windows 打包'))} · ${link(`https://docs.rs/crate/oxiview/${version}/features`, t('Cargo features', 'Cargo 特性'))}</p>
      <p><strong>Luminous Precision</strong> · ${t('The optical components and WebGPU previews are development builds. The published crate has no <code>luminous</code> feature. Run this command only from a source checkout that contains <code>examples/luminous-precision</code>.', '光学组件和 WebGPU 预览来自开发版。此发布版不包含 <code>luminous</code> 特性。仅在包含 <code>examples/luminous-precision</code> 的开发版仓库根目录中运行以下命令。')}</p>
      ${terminal(luminous.command)}
      <p>${link(url('examples/example-luminous-precision/'), t('Explore the Luminous example', '查看 Luminous 示例'))}</p>
      ${launch(ctx, luminous, t('Luminous in WebGPU', 'WebGPU 光学工作台'), 'btn secondary')}

      ${heading('architecture')}
      <p>${t('A <code>View</code> describes what to mount. The <code>UiTree</code> retains nodes, routes input and computes layout. It produces a <code>Scene</code> that the GPU or CPU renderer can draw.', '<code>View</code> 描述要挂载的界面。<code>UiTree</code> 保存节点、分发输入并计算布局，生成交给 GPU 或 CPU 渲染器绘制的 <code>Scene</code>。')}</p>
      <ul>
        <li>${link(api, t('Rust API reference', 'Rust API 参考'))} · ${link(api+'fn.run_view.html', 'run_view')} · ${link(api+'struct.TextField.html', 'TextField')}</li>
        <li>${link(file('docs/architecture.md'), t('Architecture', '架构文档'))} · ${link(file('docs/conventions/oxi-style-guide.md'), t('.oxi style guide', '.oxi 编写规范'))}</li>
        <li>${link(`${github}/tree/${tag}`, t('Release source', '发布版源码'))} · ${link(`${github}/blob/main/docs/roadmap.md`, t('Platform roadmap', '平台路线图'))}</li>
      </ul>
      <a class="btn secondary" href="${url('components/')}">${t('Explore components', '浏览组件')}${icon('arrow', 16)}</a>
    </article>
  </div>`;
  return {title, desc, body};
}
