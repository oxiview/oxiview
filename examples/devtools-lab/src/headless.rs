//! Deterministic window-free full-journey headless replay for DevTools Lab.

mod hotpatch_journey;
mod inspector_journey;
mod replay_journey;

use crate::Result;

/// Summary of a single headless journey verification check.
pub(crate) struct JourneyCheck {
    /// Human-readable check name.
    pub(crate) name: &'static str,
    /// Concise detail line printed next to the pass/skip badge.
    pub(crate) detail: String,
    /// Whether the check ran (`false` means skipped due to feature flags).
    pub(crate) executed: bool,
}

impl JourneyCheck {
    pub(crate) fn pass(name: &'static str, detail: impl Into<String>) -> Self {
        Self {
            name,
            detail: detail.into(),
            executed: true,
        }
    }

    #[cfg(not(feature = "hot-patch"))]
    pub(crate) fn skip(name: &'static str, detail: impl Into<String>) -> Self {
        Self {
            name,
            detail: detail.into(),
            executed: false,
        }
    }
}

/// Runs all deterministic DevTools Lab headless journey checks and prints a summary.
#[expect(
    clippy::print_stdout,
    reason = "headless CLI prints the structured journey summary to stdout"
)]
pub(crate) fn run() -> Result<()> {
    let mut checks = Vec::new();
    checks.extend(inspector_journey::run()?);
    checks.extend(replay_journey::run()?);
    checks.push(hotpatch_journey::run()?);

    println!("DevTools Lab headless journey:");
    for check in &checks {
        let status = if check.executed { "PASS" } else { "SKIP" };
        println!("  [{status}] {}: {}", check.name, check.detail);
    }
    let executed = checks.iter().filter(|c| c.executed).count();
    println!(
        "Summary: {executed}/{} checks executed and passed.",
        checks.len()
    );
    Ok(())
}
