//! Validates registered Clean Architecture roles and their dependency graph.

use std::collections::{BTreeMap, BTreeSet};

use super::Layer;

pub(super) fn validate(crates: &BTreeMap<String, Layer>) -> Result<(), String> {
    for (name, layer) in crates {
        match layer.role.as_str() {
            "foundation" | "port" | "context" => {}
            "adapter" | "composition-root" | "facade" | "tooling" => {
                if layer.pure_domain {
                    return Err(format!(
                        "layers.toml: {name} ({}) cannot set pure-domain = true",
                        layer.role
                    ));
                }
            }
            role => return Err(format!("layers.toml: {name} has invalid role {role:?}")),
        }
    }
    for (name, layer) in crates {
        for dependency in &layer.allow {
            let target = &crates[dependency];
            if !permits(name, layer, dependency, target) {
                return Err(format!(
                    "layers.toml: [CA-1] {name} ({} in {}) cannot depend on {dependency} ({} in {})",
                    layer.role, layer.context, target.role, target.context
                ));
            }
        }
    }

    let mut finished = BTreeSet::new();
    for name in crates.keys() {
        visit(name, crates, &mut Vec::new(), &mut finished)?;
    }
    Ok(())
}

fn permits(name: &str, layer: &Layer, dependency: &str, target: &Layer) -> bool {
    match (layer.role.as_str(), target.role.as_str()) {
        ("port", "foundation")
        | ("context", "foundation" | "port" | "context")
        | ("adapter", "foundation")
        | ("composition-root", "foundation" | "port" | "context" | "adapter")
        | ("facade", "foundation" | "port" | "context" | "composition-root")
        | ("tooling", "foundation" | "port" | "tooling") => true,
        ("composition-root", "facade") => name == "oxiview-setup" && dependency == "oxiview",
        ("port", "port") => name == "oxiview-style" && dependency == "oxiview-scene",
        ("adapter", "port") => target.context == layer.context,
        ("facade", "tooling") => target.context == "procedural-macros",
        _ => false,
    }
}

fn visit<'a>(
    name: &'a str,
    crates: &'a BTreeMap<String, Layer>,
    active: &mut Vec<&'a str>,
    finished: &mut BTreeSet<&'a str>,
) -> Result<(), String> {
    if finished.contains(name) {
        return Ok(());
    }
    if let Some(start) = active.iter().position(|ancestor| *ancestor == name) {
        let cycle = active[start..].join(" -> ");
        return Err(format!(
            "layers.toml: [CA-1] dependency cycle: {cycle} -> {name}"
        ));
    }
    active.push(name);
    for dependency in &crates[name].allow {
        visit(dependency, crates, active, finished)?;
    }
    active.pop();
    finished.insert(name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::deps::read_rules;

    #[test]
    fn live_roles_pass_with_registered_pure_domains() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let rules = read_rules(&root).expect("live role rules");
        let pure: Vec<_> = rules
            .crates
            .iter()
            .filter_map(|(name, layer)| layer.pure_domain.then_some(name.as_str()))
            .collect();
        assert_eq!(
            pure,
            [
                "oxiview-base",
                "oxiview-core",
                "oxiview-devtools",
                "oxiview-installer-core",
                "oxiview-layout",
                "oxiview-luminous",
                "oxiview-reactive",
                "oxiview-scene",
                "oxiview-style",
                "oxiview-widgets",
                "oxiview-widgets-extra",
            ]
        );
    }

    fn layer(role: &str, context: &str, allow: &[&str]) -> Layer {
        Layer {
            role: role.into(),
            context: context.into(),
            pure_domain: false,
            host_only: false,
            allow: allow.iter().map(|name| (*name).into()).collect(),
        }
    }

    #[test]
    fn role_matrix_rejects_forbidden_edges() {
        for (source, target) in [
            ("foundation", "port"),
            ("port", "context"),
            ("context", "adapter"),
            ("adapter", "adapter"),
            ("adapter", "port"),
            ("facade", "adapter"),
            ("tooling", "context"),
            ("composition-root", "composition-root"),
        ] {
            let crates = BTreeMap::from([
                ("a".into(), layer(source, "here", &["b"])),
                ("b".into(), layer(target, "there", &[])),
            ]);
            let error = validate(&crates).expect_err("forbidden edge");
            assert!(error.contains(&format!(
                "a ({source} in here) cannot depend on b ({target} in there)"
            )));
        }
    }

    #[test]
    fn invalid_role_and_pure_adapter_are_rejected() {
        let mut adapter = layer("adapter", "rendering", &[]);
        adapter.pure_domain = true;
        for (layer, message) in [
            (
                layer("unknown", "rendering", &[]),
                "invalid role \"unknown\"",
            ),
            (adapter, "cannot set pure-domain = true"),
        ] {
            let crates = BTreeMap::from([("a".into(), layer)]);
            assert!(
                validate(&crates)
                    .expect_err("invalid role settings")
                    .contains(message)
            );
        }
    }

    #[test]
    fn context_cycle_reports_the_closed_path() {
        let crates = BTreeMap::from([
            ("a".into(), layer("context", "here", &["b"])),
            ("b".into(), layer("context", "there", &["a"])),
        ]);
        let error = validate(&crates).expect_err("context cycle");
        assert!(error.contains("dependency cycle: a -> b -> a"), "{error}");
    }
}
