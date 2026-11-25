//! Exercises the normal binary with a process deadline for default verification.

use std::{
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[test]
fn workbench_replays_in_both_thread_modes() -> Result<(), Box<dyn std::error::Error>> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_desktop-workbench"))
        .arg("--headless")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // Allow both replay watchdogs to report a failure before killing the child.
    let timeout = if cfg!(debug_assertions) { 85 } else { 45 };
    let deadline = Instant::now() + Duration::from_secs(timeout);
    while child.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Workbench replay exceeded its process deadline".into());
        }
        thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output()?;
    let stdout = String::from_utf8(output.stdout)?;
    if !output.status.success() {
        return Err(format!(
            "Workbench replay exited with {}\n{stdout}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr),
        )
        .into());
    }
    let vsync_counts = stdout
        .lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("resize_submissions=3 vsync_submissions=")
        })
        .filter_map(|rest| rest.split_whitespace().next())
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()?;
    // The pre-M8 journey produced 19 vsyncs. Interaction transitions add frames.
    let matching_motion_counts = matches!(vsync_counts.as_slice(), [dedicated, shared]
        if dedicated == shared && *dedicated > 19);
    if !stdout.contains("dedicated replay passed")
        || !stdout.contains("shared replay passed")
        || !matching_motion_counts
        || stdout
            .matches("idle_opportunities=360 idle_frame_events=0 idle_submissions=0 idle_presentations=0")
            .count()
            != 2
    {
        return Err(format!("Unexpected workbench CLI report\n{stdout}").into());
    }
    Ok(())
}
