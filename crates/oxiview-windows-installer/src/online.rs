//! An explicitly requested update downloads an opaque data file, never a
//! process to execute. Do not hold the launch barrier during network I/O.

use crate::{Error, InstallOptions};
use oxiview_installer_core::{Manifest, Trust};

#[cfg(all(windows, not(test)))]
mod winhttp;

pub(super) fn update(
    guard: crate::disk::Guard,
    installed: crate::record::Installed,
    url: &str,
) -> Result<crate::Outcome, Error> {
    use crate::{InstallMode, disk::Guard};
    use oxiview_installer_core::Bundle;
    let active = &installed.active;
    let trust = guard.trust;
    let (host, path) = endpoint(url, trust, &active.manifest)?;
    let root = guard.root.clone();
    drop(guard);
    #[cfg(all(windows, not(test)))]
    let data = winhttp::download(&root, host, path)?;
    #[cfg(any(not(windows), test))]
    let data = unsupported(host, path)?;
    let mut bundle = Bundle::open(data, trust)?;
    let options = eligibility(&active.manifest, bundle.manifest(), active.options)?;
    let guard = Guard::acquire(root, trust)?;
    guard.recover()?;
    if guard.current()?.as_ref() != Some(&installed) {
        return Err(Error::Conflict("installation changed while downloading"));
    }
    guard.install(
        &mut bundle,
        InstallMode::Install,
        options,
        &|| false,
        &mut |_| {},
    )
}

#[cfg(any(not(windows), test))]
fn unsupported(_: &str, _: &str) -> Result<std::fs::File, Error> {
    Err(Error::System("updates require Windows x64".into()))
}

fn endpoint<'a>(
    url: &'a str,
    trust: Trust,
    active: &Manifest,
) -> Result<(&'a str, &'a str), Error> {
    if active.scope != "user" || trust == Trust::Development {
        return Err(Error::Conflict(
            "online updates require a signed per-user installation",
        ));
    }
    let (host, path) = url
        .strip_prefix("https://")
        .and_then(|s| s.split_once('/'))
        .ok_or(Error::Usage)?;
    if host.len() > 253
        || !host.contains('.')
        || path.is_empty()
        || url.len() > 4096
        || host.split('.').any(|s| {
            s.is_empty()
                || s.len() > 63
                || s.starts_with('-')
                || s.ends_with('-')
                || !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        || !path
            .bytes()
            .all(|c| c.is_ascii_graphic() && !matches!(c, b'\\' | b'#'))
    {
        return Err(Error::Usage);
    }
    Ok((host, path))
}

fn eligibility(
    active: &Manifest,
    candidate: &Manifest,
    options: InstallOptions,
) -> Result<InstallOptions, Error> {
    if active.id != candidate.id
        || active.channel != candidate.channel
        || candidate.scope != "user"
        || active.publisher != candidate.publisher
        || candidate.revision <= active.revision
    {
        return Err(Error::Conflict("not a newer release for this installation"));
    }
    if active.license != candidate.license {
        return Err(Error::Conflict("license changed, run interactive setup"));
    }
    Ok(InstallOptions {
        start_menu: candidate.start_menu && options.start_menu,
        desktop_shortcut: candidate.desktop_shortcut && options.desktop_shortcut,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn download_rejects_insecure_or_ambiguous_addresses() {
        let active = Manifest::default();
        let signed = Trust::Signed([1; 32]);
        let url = "https://cdn.example.org/releases/latest.exe";
        assert_eq!(
            endpoint(url, signed, &active).unwrap(),
            ("cdn.example.org", "releases/latest.exe")
        );
        assert!(endpoint(url, Trust::Development, &active).is_err());
        for bad in [
            "http://cdn.example.org/a",
            "https://user:pw@example.org/a",
            "https://local/a",
            "https://cdn.example.org:8181/a",
            "https://cdn.example.org/a#fragment",
            "https://cdn.example.org/a\r\nAuthorization: x",
        ] {
            assert!(endpoint(bad, signed, &active).is_err());
        }
        let machine = Manifest {
            scope: "machine".into(),
            ..active
        };
        assert!(endpoint(url, signed, &machine).is_err());
    }
    #[test]
    fn updates_cannot_change_identity_scope_or_consent() {
        let active = Manifest::default();
        let choices = InstallOptions::from(&active);
        let next = Manifest {
            revision: 2,
            desktop_shortcut: true,
            ..active.clone()
        };
        assert_eq!(eligibility(&active, &next, choices).unwrap(), choices);
        for invalid in [
            active.clone(),
            Manifest {
                license: Some("new terms".into()),
                ..next.clone()
            },
            Manifest {
                scope: "machine".into(),
                ..next.clone()
            },
            Manifest {
                channel: "preview".into(),
                ..next.clone()
            },
            Manifest {
                publisher: "other".into(),
                ..next.clone()
            },
            Manifest {
                id: "org.other".into(),
                ..next
            },
        ] {
            assert!(eligibility(&active, &invalid, choices).is_err());
        }
    }
}
