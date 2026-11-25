//! Exercises the example executable and its deterministic replay mode.

use std::process::Command;

#[test]
fn headless_replay() -> Result<(), Box<dyn std::error::Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_motion-lab"))
        .arg("--headless")
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout)?;
    for expected in [
        "Mid-flight retarget velocity",
        "Drag release velocity",
        "System and explicit reduction verified",
        "Idle over 120 opportunities: 0 frame events, 0 submissions",
    ] {
        assert!(report.contains(expected), "{report}");
    }
    Ok(())
}
