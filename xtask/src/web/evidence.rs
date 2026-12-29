//! Validate browser evidence independently of the JavaScript verdict.
//! Recompute the refresh interval and quantiles from unrounded samples before
//! accepting a release report. No browser or WASM target is required here.

use serde_json::Value;

const RECORDS: u64 = 100_000;
const COUNT: usize = 120;
const TESTS: &[&str] = &[
    "boot",
    "scenes",
    "counter",
    "gallery",
    "keyboard",
    "page-scroll-anchor",
    "composition-escape-enter",
    "stale-composition",
    "clipboard-replay",
    "composition-replay",
    "apply-finish-reset",
    "scrollbar",
    "resize",
    "suspension",
    "recovery",
    "startup-cancel",
    "failed-replacement",
    "early-loss",
    "retirement",
    "performance",
];
const APP_FILES: &[&str] = &[
    "index.html",
    "main.js",
    "gallery.js",
    "browser.js",
    "editor.js",
    "gallery_bg.wasm",
    "EditingFixture.otf",
    "NotoSans.ttf",
];
const PROBE_FILES: &[&str] = &["checks.js", "counter.js", "performance.js"];

type Check = Result<(), String>;

pub(super) fn validate(raw: &str, smoke: bool) -> Result<(), String> {
    let report: Value =
        serde_json::from_str(raw).map_err(|e| format!("Invalid web report: {e}"))?;
    if let Some(error) = report.get("error")
        && report.get("performance").is_none()
    {
        return Err(format!("Browser probe failed: {error}"));
    }
    if report["profile"] != "release" || report["mode"] != if smoke { "smoke" } else { "verify" } {
        return Err("Wrong web verification mode or build profile".into());
    }
    let ime = &report["imeEvidence"];
    if smoke
        && (report["liveIme"] != true
            || ime["trusted"] != true
            || ime["preedit"] != true
            || ime["commits"] != 1
            || ime["undoSteps"] != 1)
    {
        return Err("Smoke is missing the live Chinese IME confirmation".into());
    }
    metadata(&report)?;
    scenes(&report["scenes"]).map_err(|e| format!("Scene probe: {e}"))?;
    counter(&report["counter"]).map_err(|e| format!("Window turn replay: {e}"))?;
    timing(&report["performance"]).map_err(|e| format!("Gallery timing: {e}"))?;
    cold_loads(&report)?;
    require_all(array(&report, "tests")?, TESTS, "probe")?;
    if report["pass"] != true || report.get("error").is_some() {
        return Err(format!("Browser probe failed: {}", report["error"]));
    }
    Ok(())
}

fn metadata(r: &Value) -> Check {
    for field in ["browser", "os", "revision", "rust", "bindgen"] {
        text(r, field)?;
    }
    if r["secure"] != true || !array(r, "errors")?.is_empty() {
        return Err(format!(
            "Insecure context or browser errors: {}",
            r["errors"]
        ));
    }
    if !r["adapter"].is_object()
        || ["vendor", "architecture", "description"]
            .iter()
            .any(|key| !r["adapter"][key].is_string())
    {
        return Err("Missing adapter identity".into());
    }
    for names in [APP_FILES, PROBE_FILES] {
        require_all(array(r, "requests")?, names, "request")?;
        for name in names {
            if integer(&r["files"], name)? == 0 {
                return Err(format!("Empty asset {name}"));
            }
        }
    }
    number(r, "fontMs")?;
    expect(r, "dpr", 1)?;
    expect(r, "cycles", 20)?;
    expect(&r["recovery"], "generation", 2)?;
    number(&r["recovery"], "milliseconds")?;
    let boot = &r["boot"];
    if boot["backend"] != "BrowserWebGpu"
        || !matches!(text(boot, "format")?, "rgba8unorm" | "bgra8unorm")
        || r["scenes"]["format"] != boot["format"]
    {
        return Err("Expected WebGPU canvas and matching RGBA8/BGRA8 unorm Scene format".into());
    }
    expect(boot, "pendingValidation", 0)?;
    for key in [
        "maxBufferSize",
        "maxStorageBufferBindingSize",
        "maxStorageBuffersPerShaderStage",
        "maxTextureDimension2D",
    ] {
        minimum(boot, key, 1.)?;
    }
    if r["rejectedDevice"]["stage"] != "requestDevice"
        || !text(&r["rejectedDevice"], "message")?.contains("device request failed")
    {
        return Err("Missing intentional failed WebGPU device request".into());
    }
    Ok(())
}

fn require_all(actual: &[Value], wanted: &[&str], kind: &str) -> Check {
    for &key in wanted {
        if !actual.iter().any(|name| name == key) {
            return Err(format!("Missing {kind} {key}"));
        }
    }
    Ok(())
}

fn cold_loads(r: &Value) -> Check {
    for (index, load) in exactly(r, "coldLoads", 5)?.iter().enumerate() {
        cold_load(load, &r["files"]).map_err(|e| format!("Cold load {}: {e}", index + 1))?;
    }
    Ok(())
}

fn cold_load(load: &Value, files: &Value) -> Check {
    let first = number(load, "firstSubmitMs")?;
    if first == 0. || load.get("error").is_some() {
        return Err("Gallery did not submit".into());
    }
    for key in ["fontMs", "deviceMs"] {
        if number(load, key)? > first {
            return Err(format!("{key} exceeds first submission time"));
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for asset in array(load, "assets")? {
        let name = text(asset, "name")?;
        if !seen.insert(name) {
            return Err(format!("Repeated asset {name}"));
        }
        if integer(asset, "transferredBytes")? == 0 {
            return Err(format!("No transferred bytes for {name}"));
        }
        expect(asset, "rawBytes", integer(files, name)?).map_err(|e| format!("{name}: {e}"))?;
    }
    for required in APP_FILES {
        if !seen.contains(required) {
            return Err(format!("Missing asset {required}"));
        }
    }
    Ok(())
}

fn scenes(s: &Value) -> Check {
    expect(s, "width", 128)?;
    expect(s, "height", 96)?;
    expect(s, "frames", 4)?;
    if s["sdf"] != true
        || s["vello"] != true
        || s["atlasReuse"] != true
        || !array(s, "errors")?.is_empty()
    {
        return Err("Missing SDF, Vello, bitmap reuse or clean GPU validation".into());
    }
    let mut maximum = 0;
    for (frame, row) in exactly(s, "samples", 4)?.iter().enumerate() {
        let pixels = row.as_array().ok_or("Invalid Scene sample row")?;
        let reference = reference_pixels(frame);
        if pixels.len() != reference.len() {
            return Err(format!("Incomplete frame {frame}"));
        }
        for (pixel, (x, y, expected)) in pixels.iter().zip(reference) {
            if pixel["x"] != x
                || pixel["y"] != y
                || pixel["expected"] != serde_json::json!(expected)
            {
                return Err(format!("Changed reference in frame {frame} at ({x},{y})"));
            }
            for (actual, channel) in exactly(pixel, "actual", 4)?.iter().zip(expected) {
                let actual = actual.as_u64().ok_or("Missing pixel channel")?;
                let difference = actual.abs_diff(u64::from(channel));
                if actual > 255 || difference > 4 || (expected == [0; 4] && difference != 0) {
                    return Err(format!(
                        "Frame {frame} pixel ({x},{y}) differs by {difference}"
                    ));
                }
                maximum = maximum.max(difference);
            }
        }
    }
    expect(s, "maxChannelError", maximum)
}

// This is the pinned CPU fixture. The browser reports both the expected and
// observed values, so accepting its copy alone would also accept a stale probe.
fn reference_pixels(frame: usize) -> Vec<(u8, u8, [u8; 4])> {
    let empty = [0; 4];
    let fill = [36, 146, 228, 160];
    let border = [248, 83, 36, 255];
    if frame < 2 {
        return vec![
            (6, 48, empty),
            (13, 17, empty),
            (48, 48, fill),
            (14, 48, if frame == 0 { border } else { empty }),
            (42, 48, if frame == 0 { fill } else { border }),
            (88, 48, if frame == 0 { empty } else { fill }),
        ];
    }
    vec![
        (12, 28, empty),
        (116, 82, empty),
        (30, 28, [252, 182, 38, 255]),
        (41, 28, [188, 152, 174, 255]),
        (42, 48, [33, 189, 163, 255]),
        (42, 69, [27, 214, 109, 174]),
        (82, 32, [190, 73, 32, 255]),
        (81, 60, [240, 40, 180, 255]),
        (
            60,
            28,
            if frame == 2 {
                empty
            } else {
                [42, 112, 235, 255]
            },
        ),
    ]
}

fn counter(c: &Value) -> Check {
    for key in ["clicks", "timers", "futures", "burst", "resumed"] {
        expect(c, key, 1)?;
    }
    expect(c, "waits", 0)?;
    expect(c, "idleFrames", 0)?;
    let motion = &c["motion"];
    let reversal = number(motion, "reversal")?;
    if reversal <= 1.
        || reversal >= 160.
        || number(motion, "endpoint")? != 0.
        || integer(motion, "submissions")? < 2
    {
        return Err("Motion did not reverse mid-flight and settle at zero".into());
    }
    let resize = &c["resize"];
    expect(resize, "paints", 2)?;
    expect(resize, "acks", 1)?;
    expect(resize, "submissions", 1)
}

fn timing(p: &Value) -> Check {
    if let Some(error) = p.get("error") {
        return Err(error.to_string());
    }
    let viewport = &p["viewport"];
    expect(viewport, "width", 1280)?;
    expect(viewport, "height", 720)?;
    expect(viewport, "dpr", 1)?;
    expect(p, "total", RECORDS)?;
    if p["interrupted"] != false {
        return Err("Interrupted timing run or missing visibility evidence".into());
    }
    let mut intervals = Vec::new();
    for sample in exactly(p, "intervalsMs", COUNT)? {
        intervals.push(
            sample
                .as_f64()
                .filter(|&n| n.is_finite() && n > 0.)
                .ok_or("Invalid refresh interval")?,
        );
    }
    let period = statistics(&mut intervals)?.0;
    same(p, "T", period)?;
    pointer(&p["input"], period).map_err(|e| format!("Pointer: {e}"))?;
    let mut submissions = COUNT as u64;
    for (index, run) in exactly(p, "scroll", 3)?.iter().enumerate() {
        scrolling(run, period).map_err(|e| format!("Scroll run {}: {e}", index + 1))?;
        submissions += integer(run, "submissions")?;
    }
    let idle = &p["idle"];
    minimum(idle, "durationMs", 30_000.)?;
    for key in ["frames", "paints", "submissions"] {
        expect(idle, key, 0).map_err(|e| format!("Idle: {e}"))?;
        if integer(&p["counts"], key)? <= submissions {
            return Err(format!(
                "Insufficient total {key} for measured work and wake"
            ));
        }
    }
    minimum(idle, "wakeSubmissions", 1.)?;
    if idle["pass"] != true || p["pass"] != true {
        return Err("Idle or timing run did not pass".into());
    }
    Ok(())
}

fn pointer(input: &Value, period: f64) -> Check {
    expect(input, "requested", COUNT as u64)?;
    expect(input, "matched", COUNT as u64)?;
    let mut elapsed = Vec::new();
    let mut last_submit = 0.;
    let mut last_row = None;
    let mut phases = Vec::new();
    for (index, row) in exactly(input, "samples", COUNT)?.iter().enumerate() {
        let capture = number(row, "captureMs")?;
        let submit = number(row, "submitMs")?;
        let before = integer(row, "firstBefore")?;
        let after = integer(row, "firstAfter")?;
        let latency = number(row, "latencyMs")?;
        let phase = number(row, "phaseMs")?;
        if row["matched"] != true
            || capture < last_submit
            || submit < capture
            || phase >= period + 1e-6
            || last_row.is_some_and(|r| r != before)
            || after <= before
            || after >= RECORDS
        {
            return Err(format!(
                "Pointer sample {} has no distinct ordered change and submission",
                index + 1
            ));
        }
        phases.push(phase);
        last_row = Some(after);
        last_submit = submit;
        elapsed.push(latency);
    }
    if phases.windows(2).all(|pair| pair[0] == pair[1]) {
        return Err("No phase variation in pointer replay".into());
    }
    check_statistics(input, &mut elapsed, 2. * period)
}

fn scrolling(run: &Value, period: f64) -> Check {
    minimum(run, "warmupMs", 2_000.)?;
    minimum(run, "durationMs", 10_000.)?;
    expect(run, "blankFrames", 0)?;
    expect(run, "invalidSamples", 0)?;
    let mut previous = integer(run, "first")?;
    let end = integer(run, "end")?;
    if end <= previous || end >= RECORDS {
        return Err(format!(
            "Visible range did not advance ({previous} to {end})"
        ));
    }
    let samples = array(run, "samples")?;
    let submissions = samples.len() as u64;
    expect(run, "submissions", submissions)?;
    for field in ["frames", "paints", "wheels"] {
        if integer(run, field)? < submissions {
            return Err(format!("{field} below submission count"));
        }
    }
    let mut elapsed = Vec::new();
    let mut peak = 0;
    let mut gaps = 0;
    for (i, sample) in samples.iter().enumerate() {
        let first = integer(sample, "first")?;
        let last = integer(sample, "last")?;
        let mounted = integer(sample, "mounted")?;
        if first < previous
            || first >= last
            || last > RECORDS
            || mounted < last - first
            || mounted > RECORDS
        {
            return Err(format!(
                "Invalid visible range {first}..{last}, {mounted} mounted rows (sample {i})"
            ));
        }
        if i == 0 {
            if sample.get("gapMs") != Some(&Value::Null) {
                return Err("First submission gap must be null".into());
            }
        } else if number(sample, "gapMs")? > 1.5 * period {
            gaps += 1;
        }
        peak = peak.max(mounted);
        previous = first;
        elapsed.push(number(sample, "paintMs")?);
    }
    if previous != end {
        return Err(format!(
            "Reported end {end} differs from last sample {previous}"
        ));
    }
    expect(run, "peakMounted", peak)?;
    expect(run, "gapsOver1_5T", gaps)?;
    check_statistics(run, &mut elapsed, period)
}

fn check_statistics(report: &Value, values: &mut [f64], limit: f64) -> Check {
    let (p50, p95, max) = statistics(values)?;
    if p95 > limit {
        return Err(format!("p95 {p95:.3} ms exceeds {limit:.3} ms"));
    }
    for (field, value) in [
        ("p50Ms", p50),
        ("p95Ms", p95),
        ("maxMs", max),
        ("limitMs", limit),
    ] {
        same(report, field, value)?;
    }
    if report["pass"] != true {
        return Err("Missing successful sample verdict".into());
    }
    Ok(())
}

// Match the browser's median and nearest-rank p95, even with an even sample count.
fn statistics(values: &mut [f64]) -> Result<(f64, f64, f64), String> {
    if values.is_empty() {
        return Err("No timing samples".into());
    }
    values.sort_unstable_by(f64::total_cmp);
    let n = values.len();
    Ok((
        values[(n - 1) / 2].midpoint(values[n / 2]),
        values[n - 1 - n / 20],
        values[n - 1],
    ))
}

fn array<'a>(node: &'a Value, key: &str) -> Result<&'a [Value], String> {
    node[key]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("Missing or malformed array {key}"))
}

fn exactly<'a>(node: &'a Value, key: &str, expected: usize) -> Result<&'a [Value], String> {
    let values = array(node, key)?;
    if values.len() != expected {
        return Err(format!(
            "Expected {expected} entries in {key}, found {}",
            values.len()
        ));
    }
    Ok(values)
}

fn text<'a>(node: &'a Value, key: &str) -> Result<&'a str, String> {
    node[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("Missing {key}"))
}

fn number(node: &Value, key: &str) -> Result<f64, String> {
    node[key]
        .as_f64()
        .filter(|&n| n.is_finite() && n >= 0.)
        .ok_or_else(|| format!("Missing or invalid {key}"))
}

fn integer(node: &Value, key: &str) -> Result<u64, String> {
    node[key]
        .as_u64()
        .ok_or_else(|| format!("Missing or invalid count {key}"))
}

fn expect(node: &Value, key: &str, expected: u64) -> Check {
    let observed = integer(node, key)?;
    if observed != expected {
        return Err(format!("Expected {key} = {expected}, found {observed}"));
    }
    Ok(())
}

fn same(node: &Value, key: &str, expected: f64) -> Check {
    let observed = number(node, key)?;
    if (observed - expected).abs() > 1e-6 {
        return Err(format!(
            "{key} {observed} does not match raw samples ({expected})"
        ));
    }
    Ok(())
}

fn minimum(node: &Value, key: &str, min: f64) -> Check {
    let n = number(node, key)?;
    if n < min {
        return Err(format!("Expected {key} >= {min}, found {n}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Value {
        let pixels = (0..4)
            .map(|frame| {
                reference_pixels(frame)
                    .into_iter()
                    .map(|(x, y, rgba)| json!({"x":x,"y":y,"actual":rgba,"expected":rgba}))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let mut files = json!({});
        let requests = APP_FILES
            .iter()
            .chain(PROBE_FILES)
            .copied()
            .collect::<Vec<_>>();
        for &name in &requests {
            files[name] = json!(900);
        }
        let assets = APP_FILES
            .iter()
            .map(|name| json!({"name":name,"rawBytes":900,"transferredBytes":1200}))
            .collect::<Vec<_>>();
        let cold = json!({"firstSubmitMs":50,"fontMs":1.5,"deviceMs":2.6,"assets":assets});
        let events = (0..COUNT)
            .map(|i| {
                json!({
                    "matched":true, "phaseMs":i%10,"firstBefore":i, "firstAfter":i+1,
                    "captureMs":i*25,"submitMs":i*25+15,"latencyMs":15
                })
            })
            .collect::<Vec<_>>();
        let scroll = json!({
            "warmupMs":2000,"durationMs":10000,"first":200,"end":204,"peakMounted":16,
            "wheels":2,"frames":2,"paints":2,"submissions":2,
            "invalidSamples":0,"blankFrames":0,"gapsOver1_5T":1,
            "samples":[{"first":202,"last":214,"mounted":16,"paintMs":3,"gapMs":null},
                       {"first":204,"last":216,"mounted":16,"paintMs":5,"gapMs":24}],
            "p50Ms":4,"p95Ms":5,"maxMs":5,"limitMs":10,"pass":true
        });
        let performance = json!({
            "viewport":{"width":1280,"height":720,"dpr":1},"total":RECORDS,
            "T":10,"intervalsMs":vec![10;COUNT],"interrupted":false,
            "input":{"pass":true,"requested":COUNT,"matched":COUNT,"samples":events,
                     "p50Ms":15,"p95Ms":15,"maxMs":15,"limitMs":20},
            "scroll":vec![scroll;3],
            "idle":{"durationMs":30000,"frames":0,"paints":0,"submissions":0,"wakeSubmissions":1,"pass":true},
            "counts":{"frames":140,"paints":140,"submissions":140},"pass":true
        });
        json!({
            "mode":"verify","profile":"release","pass":true,"secure":true,"browser":"Fixture browser",
            "revision":"abc","rust":"rustc","os":"fixture","bindgen":"version","fontMs":4,
            "errors":[],"dpr":1,"tests":TESTS,"files":files,"requests":requests,"cycles":20,
            "boot":{"backend":"BrowserWebGpu","format":"rgba8unorm","pendingValidation":0,"maxBufferSize":128,
                    "maxStorageBufferBindingSize":128,"maxStorageBuffersPerShaderStage":8,"maxTextureDimension2D":4096},
            "adapter":{"vendor":"test","architecture":"sample","description":""},
            "rejectedDevice":{"stage":"requestDevice","message":"device request failed"},
            "scenes":{"frames":4,"sdf":true,"vello":true,"atlasReuse":true,"maxChannelError":0,
                "width":128,"height":96,"format":"rgba8unorm","errors":[],"samples":pixels},
            "counter":{"clicks":1,"timers":1,"futures":1,"burst":1,"resumed":1,"idleFrames":0,"waits":0,
                 "motion":{"reversal":10,"endpoint":0,"submissions":4},"resize":{"paints":2,"submissions":1,"acks":1}},
            "recovery":{"generation":2,"milliseconds":8},
            "coldLoads":vec![cold;5],"liveIme":null,"performance":performance
        })
    }

    #[test]
    fn verification_accepts_complete_evidence_and_smoke_requires_live_ime() {
        let mut report = fixture();
        validate(&report.to_string(), false).unwrap();
        report["mode"] = json!("smoke");
        assert!(
            validate(&report.to_string(), true)
                .unwrap_err()
                .contains("IME")
        );
        report["liveIme"] = json!(true);
        assert!(validate(&report.to_string(), true).is_err());
        report["imeEvidence"] = json!({"trusted":true,"preedit":true,"commits":1,"undoSteps":1});
        validate(&report.to_string(), true).unwrap();
        assert!(validate(&report.to_string(), false).is_err());
    }

    #[test]
    fn passing_flags_cannot_mask_missing_or_altered_evidence() {
        for (path, invalid) in [
            ("/errors", json!(["GPU loss"])),
            ("/tests", json!(["boot"])),
            ("/cycles", json!(19)),
            ("/files/NotoSans.ttf", Value::Null),
            ("/counter/resize/acks", json!(2)),
            ("/counter/motion/reversal", json!(160)),
            ("/counter/waits", json!(1)),
            ("/scenes/samples/0/0/actual/3", json!(1)),
            ("/scenes/samples/2/4/actual/0", json!(99)),
            ("/scenes/samples/3/8/expected", json!([0, 0, 0, 0])),
            ("/coldLoads", json!([])),
            ("/coldLoads/1/deviceMs", Value::Null),
            ("/coldLoads/2/assets", json!([])),
            ("/coldLoads/3/assets/0/rawBytes", json!(899)),
            ("/coldLoads/4/assets/1/transferredBytes", json!(0)),
            ("/recovery/generation", json!(1)),
            ("/performance/intervalsMs", json!([])),
            ("/performance/T", json!(12)),
            ("/performance/input/samples/34/matched", json!(false)),
            ("/performance/input/samples/19/latencyMs", Value::Null),
            ("/performance/input/p95Ms", json!(1)),
            ("/performance/scroll/0/samples", json!([])),
            ("/performance/scroll/1/blankFrames", json!(1)),
            ("/performance/scroll/1/durationMs", json!(9999)),
            ("/performance/scroll/2/samples/1/mounted", json!(2)),
            ("/performance/scroll/2/gapsOver1_5T", json!(0)),
            ("/performance/idle/wakeSubmissions", json!(0)),
            ("/performance/idle/paints", json!(1)),
            ("/performance/idle/durationMs", json!(29999)),
        ] {
            let mut report = fixture();
            *report.pointer_mut(path).unwrap() = invalid;
            assert!(
                validate(&report.to_string(), false).is_err(),
                "accepted {path}"
            );
        }
        assert!(validate("{}", false).is_err());
        assert!(validate("invalid JSON", false).is_err());
    }

    #[test]
    fn raw_tail_latency_over_budget_names_the_failing_workload() {
        let mut report = fixture();
        for i in 0..7 {
            report["performance"]["input"]["samples"][i]["latencyMs"] = json!(25);
        }
        let message = validate(&report.to_string(), false).unwrap_err();
        assert!(
            message.contains("Pointer") && message.contains("p95 25.000 ms exceeds 20.000 ms"),
            "{message}"
        );
        let mut report = fixture();
        report["performance"]["scroll"][1]["samples"][1]["paintMs"] = json!(11);
        let message = validate(&report.to_string(), false).unwrap_err();
        assert!(
            message.contains("Scroll run 2") && message.contains("p95 11.000 ms exceeds 10.000 ms"),
            "{message}"
        );
    }
}
