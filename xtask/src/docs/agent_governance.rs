//! Check agent-governance invariants: review rule identifiers and confirmation hook wiring.
//!
//! The style guides own every `[Review-Only]` rule; the review checklist only cites them.
//! Citing by stable identifier lets this check catch drift in either direction without
//! comparing prose. The confirmation hook must be wired in every harness, otherwise the
//! human-confirmation gates silently disappear in the harness that lacks it.

use std::{collections::BTreeSet, fs, io, path::Path};

const STYLE_GUIDES: [&str; 2] = [
    "docs/conventions/style-guide.md",
    "docs/conventions/oxi-style-guide.md",
];
const REVIEW_CHECKLIST: &str = ".agents/skills/review-checklist/SKILL.md";
const CONFIRM_GATES: &str = ".agents/hooks/confirm_gates.py";
const HOOK_CONFIGS: [(&str, &str); 3] = [
    (".agents/hooks.json", "--harness antigravity"),
    (".claude/settings.json", "--harness claude"),
    (".codex/hooks.json", "--harness codex"),
];

pub(super) fn check(root: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    check_review_rules(root, failures)?;
    check_hook_wiring(root, failures)
}

fn check_review_rules(root: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    let mut defined = BTreeSet::new();
    for guide in STYLE_GUIDES {
        let path = root.join(guide);
        if !path.is_file() {
            continue;
        }
        for (line_number, line) in fs::read_to_string(path)?.lines().enumerate() {
            if !(line.starts_with("### ") && line.contains("`[Review-Only]`")) {
                continue;
            }
            match rule_ids(line).as_slice() {
                [id] => {
                    if !defined.insert(id.clone()) {
                        failures.push(format!(
                            "{guide}:{}: duplicate review rule identifier {id}",
                            line_number + 1
                        ));
                    }
                }
                _ => failures.push(format!(
                    "{guide}:{}: [Review-Only] rule heading needs exactly one RO-* identifier",
                    line_number + 1
                )),
            }
        }
    }
    if defined.is_empty() {
        return Ok(());
    }
    let checklist = root.join(REVIEW_CHECKLIST);
    if !checklist.is_file() {
        failures.push(format!(
            "{REVIEW_CHECKLIST}: missing; it must cite every RO-* rule identifier"
        ));
        return Ok(());
    }
    let cited: BTreeSet<String> = rule_ids(&fs::read_to_string(checklist)?)
        .into_iter()
        .collect();
    for id in defined.difference(&cited) {
        failures.push(format!(
            "{REVIEW_CHECKLIST}: does not cite review rule {id}"
        ));
    }
    for id in cited.difference(&defined) {
        failures.push(format!(
            "{REVIEW_CHECKLIST}: cites unknown review rule {id}"
        ));
    }
    Ok(())
}

/// Extract `RO-<UPPER>-<digits>` tokens; the pattern is fixed so no regex dependency is needed.
fn rule_ids(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("RO-") {
        let candidate = &rest[start + 3..];
        let letters = candidate.bytes().take_while(u8::is_ascii_uppercase).count();
        let digits = candidate.get(letters + 1..).map_or(0, |tail| {
            tail.bytes().take_while(u8::is_ascii_digit).count()
        });
        if letters > 0 && candidate.as_bytes().get(letters) == Some(&b'-') && digits > 0 {
            let end = letters + 1 + digits;
            ids.push(format!("RO-{}", &candidate[..end]));
            rest = &candidate[end..];
        } else {
            rest = candidate;
        }
    }
    ids
}

fn check_hook_wiring(root: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    if !root.join(CONFIRM_GATES).is_file() {
        return Ok(());
    }
    for (config, harness) in HOOK_CONFIGS {
        let path = root.join(config);
        if !path.is_file() {
            failures.push(format!("{config}: missing; it must wire {CONFIRM_GATES}"));
            continue;
        }
        let source = fs::read_to_string(path)?;
        if !(source.contains("confirm_gates.py") && source.contains(harness)) {
            failures.push(format!(
                "{config}: must run confirm_gates.py with {harness}"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::tests::Fixture;

    fn failures(fixture: &Fixture) -> Vec<String> {
        let mut failures = Vec::new();
        check(&fixture.0, &mut failures).expect("read governance fixture");
        failures
    }

    fn write(fixture: &Fixture, path: &str, source: &str) {
        let file = fixture.0.join(path);
        fs::create_dir_all(file.parent().expect("fixture parent")).expect("create directory");
        fs::write(file, source).expect("write governance fixture");
    }

    fn write_guide(fixture: &Fixture) {
        write(
            fixture,
            STYLE_GUIDES[0],
            "## 1. Judgment Rules\n### 1.1 Seams `[Review-Only]` `RO-RS-1`\n### 1.2 Flow `[Review-Only]` `RO-RS-2`\n#### Detail `[Review-Only]`\n",
        );
    }

    #[test]
    fn rule_ids_extracts_only_well_formed_tokens() {
        assert_eq!(
            rule_ids("`RO-RS-1`, RO-OXI-12; RO-rs-3 RO-RS- RO--1 RO-X-9x"),
            ["RO-RS-1", "RO-OXI-12", "RO-X-9"]
        );
    }

    #[test]
    fn review_rules_cited_completely_pass() {
        let fixture = Fixture::new();
        write_guide(&fixture);
        write(
            &fixture,
            REVIEW_CHECKLIST,
            "- `RO-RS-1` seams\n- `RO-RS-2` flow\n",
        );
        assert!(failures(&fixture).is_empty());
    }

    #[test]
    fn review_rules_missing_unknown_and_unidentified_fail() {
        let fixture = Fixture::new();
        write_guide(&fixture);
        write(
            &fixture,
            STYLE_GUIDES[1],
            "### 1.1 Markup `[Review-Only]`\n### 1.2 Thin `[Review-Only]` `RO-RS-1`\n",
        );
        write(&fixture, REVIEW_CHECKLIST, "- `RO-RS-1`\n- `RO-RS-9`\n");
        let log = failures(&fixture).join("\n");
        assert!(log.contains(
            "oxi-style-guide.md:1: [Review-Only] rule heading needs exactly one RO-* identifier"
        ));
        assert!(log.contains("oxi-style-guide.md:2: duplicate review rule identifier RO-RS-1"));
        assert!(log.contains("does not cite review rule RO-RS-2"));
        assert!(log.contains("cites unknown review rule RO-RS-9"));
    }

    #[test]
    fn hook_wiring_is_required_only_when_the_hook_exists() {
        let fixture = Fixture::new();
        assert!(failures(&fixture).is_empty());
        write(&fixture, CONFIRM_GATES, "# hook\n");
        write(
            &fixture,
            ".agents/hooks.json",
            "{\"command\": \"python3 hooks/confirm_gates.py --harness antigravity\"}\n",
        );
        write(
            &fixture,
            ".claude/settings.json",
            "{\"command\": \"confirm_gates.py --harness codex\"}\n",
        );
        let log = failures(&fixture).join("\n");
        assert!(!log.contains(".agents/hooks.json"));
        assert!(
            log.contains(".claude/settings.json: must run confirm_gates.py with --harness claude")
        );
        assert!(log.contains(".codex/hooks.json: missing"));
    }
}
