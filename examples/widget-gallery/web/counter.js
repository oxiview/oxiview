// Synthetic DOM input and host callbacks use the production event loop.
const opportunity = () => new Promise(resolve => requestAnimationFrame(resolve));

function check(condition, message) {
    if (!condition) throw Error("Counter probe: " + message);
}

async function until(app, label, predicate) {
    const deadline = performance.now() + 4000;
    while (!predicate()) {
        check(!app.stats.errors.length, "host error during " + label);
        check(performance.now() < deadline, "timeout waiting for " + label);
        await opportunity();
    }
}

async function settled(app) {
    let last = app.stats.frames;
    let consecutive = 0;
    await until(app, "idle", () => {
        consecutive = last === app.stats.frames ? consecutive + 1 : 0;
        last = app.stats.frames;
        return consecutive >= 4;
    });
}

async function verifyResize(canvas, app) {
    const {stats} = app;
    const original = canvas.style.width;
    const initial = canvas.getBoundingClientRect().width;
    const {submissions, paints, acks} = stats;
    try {
        app.retry();
        canvas.style.width = Math.max(1,initial - 23) + "px";
        app.resize();
        await opportunity();
        check(stats.paints === paints + 1, "resize did not paint once");
        check(stats.submissions === submissions && stats.acks === acks,
            "skipped resize submitted or acknowledged too early");
        await until(app,"resize retry",()=>stats.acks > acks);
        await settled(app);
        check(stats.submissions === submissions + 1 && stats.acks === acks + 1,
            "pending resize was not acknowledged exactly once");
        return {paints:stats.paints-paints, submissions:stats.submissions-submissions, acks:stats.acks-acks};
    } finally {
        canvas.style.width = original;
        app.resize();
    }
}

async function verifyMotion(app, press) {
    const {stats} = app;
    const initial = stats.submissions;
    press("a");
    await until(app,"interior animation sample",()=>app.snapshot().x > 1 && app.snapshot().active);
    const reversal = app.snapshot().x;
    check(reversal < 160, "forward leg finished before reversal");
    press("r");
    await until(app,"reverse leg",()=>!app.snapshot().active && app.snapshot().x === 0);
    await settled(app);
    check(stats.submissions > initial + 1, "missing animation submissions");
    return {reversal, endpoint:app.snapshot().x, submissions:stats.submissions-initial};
}

export async function counterChecks(canvas,mount) {
    const app = await mount(canvas,{counter:true});
    const {stats} = app;
    const press = key => app.send({kind:"keydown", code:"Key" + key.toUpperCase(), key});
    try {
        await until(app,"first submission",()=>stats.submissions>0);
        await settled(app);
        const initial = stats.submissions;
        for (let i=0;i<100;i++) app.send({kind:"redraw"});
        await until(app,"coalesced frame",()=>stats.submissions>initial);
        await settled(app);
        const burst = stats.submissions-initial;
        check(burst === 1, "one hundred invalidations produced " + burst + " frames");

        const [x0,y0,x1,y1] = app.snapshot().button;
        const bounds = canvas.getBoundingClientRect();
        for (const type of ["pointermove","pointerdown","pointerup"]) {
            canvas.dispatchEvent(new PointerEvent(type,{
                pointerId:3, isPrimary:true, pointerType:"mouse", button:0,
                buttons:type==="pointerdown"?1:0, bubbles:true, cancelable:true,
                clientX:bounds.left + canvas.clientLeft + (x0+x1)/2,
                clientY:bounds.top + canvas.clientTop + (y0+y1)/2,
            }));
        }
        await settled(app);
        check(app.snapshot().clicks===1,"click did not increment exactly once");
        let before = stats.submissions;
        press("t");
        await until(app,"timer-only wake",()=>app.snapshot().timers===1 && stats.submissions>before);
        await settled(app);
        before = stats.submissions;
        press("f");
        await until(app,"local future wake",()=>app.snapshot().futures===1 && stats.submissions>before);
        await settled(app);
        const motion = await verifyMotion(app, press);
        const resize = await verifyResize(canvas, app);
        await settled(app);

        before = stats.submissions;
        app.send({kind:"redraw"});
        app.visibility(false);
        const hiddenFrames = stats.frames;
        for(let i=0;i<3;i++) await opportunity();
        check(stats.frames===hiddenFrames && stats.submissions===before,"work during hidden interval");
        app.visibility(true);
        await until(app,"visible frame",()=>stats.submissions>before);
        await settled(app);
        const resumed = stats.submissions-before;
        check(resumed===1,"resume did not coalesce pending work");
        const {frames,paints,submissions}=stats;
        for(let i=0;i<6;i++) await opportunity();
        check(stats.frames===frames && stats.paints===paints && stats.submissions===submissions,"idle activity");
        check(stats.waits===0 && !stats.errors.length,"unexpected wait or callback error");
        const {clicks,timers,futures}=app.snapshot();
        return {clicks, timers, futures, burst, motion, resize, resumed, idleFrames:stats.frames-frames, waits:stats.waits};
    } finally {
        app.dispose();
    }
}
