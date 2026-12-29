// W7 timing is measured at the browser submission boundary. The harness issues
// input and observes the Gallery's own counters. It never draws the canvas.
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
const count = 120;

function summarize(samples) {
    if (!samples.length) return {p50Ms: null, p95Ms: null, maxMs: null};
    const sorted = [...samples].sort((a, b) => a - b);
    const mid = Math.floor(sorted.length / 2);
    const median = (sorted[mid] + sorted[Math.floor((sorted.length - 1) / 2)]) / 2;
    return {p50Ms: median, p95Ms: sorted[Math.ceil(0.95 * sorted.length) - 1], maxMs: sorted.at(-1)};
}

function counters({frames, paints, submissions}) {
    return {frames, paints, submissions};
}

function changes(stats, before) {
    return {
        frames: stats.frames - before.frames,
        paints: stats.paints - before.paints,
        submissions: stats.submissions - before.submissions,
    };
}

async function nextSubmission(app, previous, label) {
    const deadline = performance.now() + 5000;
    while (app.stats.submissions <= previous) {
        if (performance.now() >= deadline) throw Error('No Gallery submission after ' + label);
        await frame();
    }
}

async function settle(app) {
    const deadline = performance.now() + 5000;
    let previous = counters(app.stats);
    let since = performance.now();
    while (performance.now() - since < 250) {
        if (performance.now() >= deadline) throw Error('Gallery did not settle');
        await frame();
        if (Object.values(changes(app.stats, previous)).some(value => value !== 0)) {
            since = performance.now();
            previous = counters(app.stats);
        }
    }
}

async function intervals() {
    let previous = await frame();
    const samples = [];
    while (samples.length < count) {
        const stamp = await frame();
        const delta = stamp - previous;
        if (!Number.isFinite(delta) || delta <= 0) throw Error('Invalid animation-frame interval');
        samples.push(delta);
        previous = stamp;
    }
    return samples;
}

// The scrollbar captures the pointer. Every move changes the visible records,
// even when the pointer would otherwise remain in the same hover target.
async function pointerChanges(app, T) {
    const {thumb, records} = app.snapshot().boxes;
    const x = (thumb[0] + thumb[2]) / 2;
    const y = (thumb[1] + thumb[3]) / 2;
    const travel = records[3] - records[1] - (thumb[3] - thumb[1]);
    if (!(travel > 0)) throw Error('No scrollbar travel');
    app.send({kind: 'pointerdown', button: 0, x, y, time: performance.now()});
    const samples = [];
    let target = y;
    try {
        await settle(app);
        for (let i = 0; i < count; i++) {
            // Cycle through twelve phases, avoiding a fixed cadence with the display.
            const tick = await frame();
            const delay = tick + ((i * 7) % 12) * T / 12 - performance.now();
            if (delay > 0) await sleep(delay);
            const previous = app.stats.submissions;
            const first = app.snapshot().first;
            target = y + travel * (i + 1) / (2 * count);
            const time = performance.now();
            app.send({kind: 'pointermove', x, y: target, time});
            await nextSubmission(app, previous, 'pointer move ' + i);
            const {latency, lastSubmit, submissions} = app.stats;
            const after = app.snapshot();
            const matched = after.first > first && submissions === previous + 1 &&
                lastSubmit >= time && Number.isFinite(latency) && latency >= 0;
            samples.push({
                phaseMs: (time - tick) % T, captureMs: time, submitMs: lastSubmit,
                latencyMs: latency, firstBefore: first, firstAfter: after.first, matched,
            });
        }
    } finally {
        app.send({kind: 'pointerup', button: 0, x, y: target, time: performance.now()});
        app.send({kind: 'pointerleave', time: performance.now()});
    }
    const latencies = samples.filter(sample => sample.matched).map(sample => sample.latencyMs);
    const stats = summarize(latencies);
    return {
        pass: latencies.length === count && stats.p95Ms <= 2 * T,
        requested: count, matched: latencies.length, ...stats, limitMs: 2 * T, samples,
    };
}

// The first reported row must intersect the upper edge and the mounted count
// must cover the visible range. Overscan is excluded from first and last.
function hasVisibleRows({first, last, mounted, total, row, boxes}) {
    if (total !== 100000 || first < 0 || last > total || first >= last ||
        mounted < last - first || !row) return false;
    const [left, top, right, bottom] = boxes.records;
    return right > left && bottom > top && row[2] > left && row[0] < right &&
        row[1] <= top + 1 && row[3] > top && row[1] < bottom;
}

async function scrollPass(app, T) {
    const [left, top, right, bottom] = app.snapshot().boxes.records;
    const x = (left + right) / 2;
    const y = (top + bottom) / 2;
    const wheel = () => app.send({kind: 'wheel', x, y, dx: 0, dy: 64, time: performance.now()});
    const warm = performance.now();
    while (performance.now() - warm < 2000) {
        wheel();
        await frame();
    }

    const initial = app.snapshot();
    const before = counters(app.stats);
    const start = performance.now();
    const samples = [];
    let previous = before.submissions;
    let peakMounted = initial.mounted;
    let blankFrames = 0;
    let wheels = 0;
    let gapsOver1_5T = 0;
    let invalidSamples = 0;
    let last = null;
    while (performance.now() - start < 10000) {
        wheel();
        wheels++;
        await frame();
        const {submissions, lastSubmit, paintMs} = app.stats;
        if (submissions === previous) continue;
        const snapshot = app.snapshot();
        if (!hasVisibleRows(snapshot)) blankFrames++;
        peakMounted = Math.max(peakMounted, snapshot.mounted);
        const gapMs = last === null ? null : lastSubmit - last;
        if (gapMs > 1.5 * T) gapsOver1_5T++;
        if (submissions !== previous + 1 || !Number.isFinite(lastSubmit) ||
            !Number.isFinite(paintMs) || paintMs < 0) invalidSamples++;
        samples.push({paintMs, gapMs, first: snapshot.first, last: snapshot.last, mounted: snapshot.mounted});
        previous = submissions;
        last = lastSubmit;
    }
    const durationMs = performance.now() - start;
    const {first: end} = app.snapshot();
    const stats = summarize(samples.map(s => s.paintMs).filter(Number.isFinite));
    return {
        pass: samples.length > 0 && end > initial.first && !blankFrames && !invalidSamples && stats.p95Ms <= T,
        warmupMs: start - warm, durationMs, first: initial.first, end, wheels,
        ...changes(app.stats, before), gapsOver1_5T, peakMounted, blankFrames,
        invalidSamples, ...stats, limitMs: T, samples,
    };
}

async function idleAndWake(app) {
    await settle(app);
    if (app.snapshot().focus === 'name') throw Error('Editor still focused at idle');
    const before = counters(app.stats);
    const start = performance.now();
    // The harness itself requests no animation frames during this interval.
    while (performance.now() - start < 30000) await sleep(30000 - (performance.now() - start));
    const durationMs = performance.now() - start;
    const delta = changes(app.stats, before);
    const last = app.stats.submissions;
    app.send({kind: 'redraw', time: performance.now()});
    await nextSubmission(app, last, 'idle wake');
    const wakeSubmissions = app.stats.submissions - last;
    return {
        pass: delta.frames === 0 && delta.paints === 0 && delta.submissions === 0 && wakeSubmissions > 0,
        durationMs, ...delta, wakeSubmissions,
    };
}

export async function measure(mount, canvas) {
    const report = {pass: false, scroll: []};
    let interrupted = document.hidden;
    const interrupt = () => { interrupted = true; };
    document.addEventListener('visibilitychange', interrupt);
    window.addEventListener('resize', interrupt);
    let app;
    try {
        const {width, height} = canvas.getBoundingClientRect();
        report.viewport = {width, height, dpr: devicePixelRatio};
        if (interrupted || width !== 1280 || height !== 720 || devicePixelRatio !== 1) {
            throw Error('W7 requires a visible 1280 × 720 canvas at DPR 1');
        }
        app = await mount(canvas, {large: true});
        await nextSubmission(app, 0, 'large Gallery mount');
        const initial = app.snapshot();
        report.total = initial.total;
        if (!hasVisibleRows(initial)) throw Error('Expected a populated 100,000-row Gallery');
        report.intervalsMs = await intervals();
        const T = summarize(report.intervalsMs).p50Ms;
        report.T = T;
        report.input = await pointerChanges(app, T);
        for (let run = 0; run < 3; run++) report.scroll.push(await scrollPass(app, T));
        report.idle = await idleAndWake(app);
        report.counts = counters(app.stats);
        report.interrupted = interrupted;
        report.pass = !interrupted && report.input.pass && report.scroll.every(s => s.pass) && report.idle.pass;
    } catch (error) {
        report.error = String(error?.message ?? error);
    } finally {
        document.removeEventListener('visibilitychange', interrupt);
        window.removeEventListener('resize', interrupt);
        app?.dispose();
    }
    return report;
}
