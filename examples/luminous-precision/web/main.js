import init, {start} from './luminous.js';
import {attach} from './browser.js';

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

async function launch() {
    if (!isSecureContext || !navigator.gpu) {
        throw Error('Use a WebGPU-enabled browser on localhost or HTTPS with hardware acceleration.');
    }
    await init();
    await attach(canvas, (id, current) => {
        const {width, height} = canvas.getBoundingClientRect();
        return start(canvas.id, id, current, width, height, setLanguage);
    }, {
        signal: lifetime.signal,
        onError: fail,
        onReady: () => { status.dataset.started = "true"; status.hidden = true; },
        editorLabel: 'Luminous Precision text input',
        shortcut,
    });
}

addEventListener('pagehide', () => lifetime.abort(), {once: true});
addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
addEventListener('error', event => fail(event.error || event.message));
addEventListener('unhandledrejection', event => fail(event.reason));
launch().catch(fail);
