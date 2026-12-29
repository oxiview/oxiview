import init, {start} from './luminous.js';
import {attach,reportDemo} from './browser.js';

const canvas = document.getElementById('luminous');
const status = document.getElementById('status');
const lifetime = new AbortController();

function setLanguage(lang) {
    document.documentElement.lang = lang;
    const editor = document.querySelector('textarea[data-oxiview-editor]');
    editor?.setAttribute('aria-label', lang === 'zh-CN'
        ? 'Luminous Precision 文本输入' : 'Luminous Precision text input');
}

function fail(error) {
    if (lifetime.signal.aborted) return;
    reportDemo('failed');
    lifetime.abort();
    status.hidden = false;
    const phase = document.documentElement.lang === 'zh-CN'
        ? (status.dataset.started ? '已停止。' : '启动失败。')
        : (status.dataset.started ? 'stopped. ' : 'could not start. ');
    status.textContent = 'Luminous Precision ' + phase + (error?.message || String(error));
    console.error(error);
}

// Keep browser shortcuts outside the canvas intact. The WASM host binds its
// platform command modifier to Control, including for Cmd on a Mac keyboard.
function shortcut(event) {
    if (event.key === 'Shift') return {code: 'Shift'};
    if (event.altKey) return;
    if (event.ctrlKey || event.metaKey) {
        const command = event.shiftKey ? ['KeyL', 'KeyP'] : ['KeyK'];
        if (command.includes(event.code)) return {key: event.code.slice(-1).toLowerCase(), control: true, meta: false};
    } else if (event.target === canvas && /^(Digit[1-4]|Key[ABMIPRT])$/.test(event.code)) {
        return {};
    }
}

async function bytes(file) {
    const response = await fetch(new URL(file, import.meta.url), {signal: lifetime.signal});
    if (!response.ok) throw Error('Missing asset ' + file);
    return new Uint8Array(await response.arrayBuffer());
}

// Concurrent openings share the active request. Rust retains successful
// decodes for this session; switching away and back can retry failures.
const artwork = ['01-showcase-stage.png', '02-telemetry-workbench.png', '03-command-and-controls.png'];
const downloading = new Map();
function loadArtwork(index) {
    if (!downloading.has(index)) {
        downloading.set(index, bytes('./art/' + artwork[index]).finally(() => downloading.delete(index)));
    }
    return downloading.get(index);
}

async function launch() {
    if (!isSecureContext || !navigator.gpu) {
        throw Error('Use a WebGPU-enabled browser on localhost or HTTPS with hardware acceleration.');
    }
    const query = new URLSearchParams(location.search);
    const lang = query.get('lang');
    if (lang === 'zh' || lang === 'zh-CN') {
        setLanguage('zh-CN');
        status.textContent = '正在加载 Luminous Precision…';
    }
    const [, fonts] = await Promise.all([
        init(),
        Promise.all(['Inter.ttf', 'JetBrainsMono.ttf', 'LuminousCJK.ttf'].map(bytes)),
    ]);
    await attach(canvas, (id, current) => {
        const {width, height} = canvas.getBoundingClientRect();
        return start(canvas.id, id, current, {
            width, height, lang, fonts, loadArtwork, case: query.get('case'), theme: query.get('theme'),
        }, setLanguage);
    }, {
        signal: lifetime.signal,
        onError: fail,
        validated: true,
        onReady: () => { status.dataset.started = "true"; status.hidden = true; reportDemo('ready'); },
        editorLabel: document.documentElement.lang === 'zh-CN'
            ? 'Luminous Precision 文本输入' : 'Luminous Precision text input',
        shortcut,
    });
}

addEventListener('pagehide', () => { lifetime.abort(); reportDemo('disposed'); }, {once: true});
addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
addEventListener('error', event => fail(event.error || event.message));
addEventListener('unhandledrejection', event => fail(event.reason));
launch().catch(fail);
