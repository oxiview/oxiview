//! MSIX identity, Windows desktop application manifest and package artwork.

use crate::{Error, invalid};
use oxiview_installer_core::Manifest;
use sha2::{Digest, Sha256};

pub(super) fn validate_name(name: &str) -> Result<(), Error> {
    let upper = name.to_uppercase();
    let reserved = matches!(
        upper.split('/').next(),
        Some(
            "APPXMANIFEST.XML"
                | "APPXBLOCKMAP.XML"
                | "APPXSIGNATURE.P7X"
                | "APPXMETADATA"
                | "MICROSOFT.SYSTEM.PACKAGE.METADATA"
                | "[CONTENT_TYPES].XML"
                | "_RELS"
                | "OXIASSETS"
                | "VFS"
        )
    );
    if reserved
        || upper.split('/').any(|part| part.starts_with("XN--"))
        || name.encode_utf16().count() > 260
        || name.contains(['\u{fffe}', '\u{ffff}'])
    {
        return Err(invalid(format!("unsupported MSIX path: {name}")));
    }
    Ok(())
}

pub(super) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn identity(manifest: &Manifest) -> String {
    // The package name must remain stable across updates, contain no more
    // than 50 characters, and distinguish this format and release channel.
    let key = format!("oxiview-msix\0{}\0{}", manifest.id, manifest.channel);
    let hash = Sha256::digest(key.as_bytes());
    format!("Oxi.{:.40}", format!("{hash:x}"))
}

fn version(revision: u64) -> Result<String, Error> {
    // MSIX components are unsigned 16-bit numbers. Keep the major component
    // positive and reserve the last component for the Microsoft Store.
    if revision == 0 || revision >= (65535 << 32) {
        return Err(invalid("revision is outside the MSIX version range"));
    }
    let major = 1 + (revision >> 32);
    let minor = (revision >> 16) & 0xffff;
    let patch = revision & 0xffff;
    Ok(format!("{major}.{minor}.{patch}.0"))
}

pub(super) fn manifest(app: &Manifest, publisher: &str) -> Result<String, Error> {
    let Some(subject) = publisher.strip_prefix("CN=") else {
        return Err(invalid(
            "MSIX requires an X.500 publisher starting with CN=",
        ));
    };
    if subject.trim().is_empty()
        || subject.starts_with(',')
        || publisher.encode_utf16().count() > 8192
        || publisher.chars().any(char::is_control)
        || [publisher, &app.name, &app.publisher]
            .iter()
            .any(|text| text.contains(['\u{fffe}', '\u{ffff}']))
    {
        return Err(invalid("invalid MSIX publisher or display label"));
    }
    let resources: String = app
        .locales
        .iter()
        .map(|locale| format!(r#"<Resource Language="{locale}"/>"#))
        .collect();
    Ok(format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
 xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
 xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
 IgnorableNamespaces="uap rescap">
  <Identity Name="{identity}" Version="{version}" Publisher="{publisher}" ProcessorArchitecture="x64"/>
  <Properties>
    <DisplayName>{name}</DisplayName>
    <PublisherDisplayName>{label}</PublisherDisplayName>
    <Logo>OxiAssets\StoreLogo.png</Logo>
  </Properties>
  <Resources>{resources}</Resources>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.{build}.0" MaxVersionTested="10.0.26100.0"/>
  </Dependencies>
  <Applications>
    <Application Id="App" Executable="{executable}" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="{name}" Description="{name}" BackgroundColor="transparent"
       Square150x150Logo="OxiAssets\Square150x150Logo.png" Square44x44Logo="OxiAssets\Square44x44Logo.png"/>
    </Application>
  </Applications>
  <Capabilities><rescap:Capability Name="runFullTrust"/></Capabilities>
</Package>"#,
        identity = identity(app),
        version = version(app.revision)?,
        publisher = escape(publisher),
        name = escape(&app.name),
        label = escape(&app.publisher),
        executable = escape(&app.entrypoint.replace('/', "\\")),
        build = app.minimum_build,
    ))
}

pub(super) fn logo(size: u32, accent: Option<&str>) -> Result<Vec<u8>, Error> {
    let color = accent.unwrap_or("#4F46E5").trim_start_matches('#');
    let [_, r, g, b] = u32::from_str_radix(color, 16)
        .map_err(|_| invalid("invalid logo color"))?
        .to_be_bytes();
    let light = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) >= 145000;
    let ink = if light { [20, 24, 33, 255] } else { [255; 4] };
    let mut pixels = Vec::new();
    for y in 0..size {
        for x in 0..size {
            // A faceted ring at the center of the accent tile.
            let dx = (2 * x + 1).abs_diff(size);
            let dy = (2 * y + 1).abs_diff(size);
            let radius = 5 * dx.max(dy) + 2 * dx.min(dy);
            if (2 * size..=3 * size).contains(&radius) {
                pixels.extend_from_slice(&ink);
            } else {
                pixels.extend_from_slice(&[r, g, b, 255]);
            }
        }
    }
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, size, size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let map = |e: png::EncodingError| Error::Archive(e.to_string());
    let mut writer = encoder.write_header().map_err(map)?;
    writer.write_image_data(&pixels).map_err(map)?;
    writer.finish().map_err(map)?;
    Ok(png)
}
