//! Optional Windows publisher signing. The SDK uses the certificate store.
//! A failed signature or verification never replaces the unsigned input.

use crate::{Error, invalid, output::Output};
use oxiview_installer_core::{Bundle, Trust, sha256};
use std::{
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

#[derive(clap::Args)]
pub(super) struct Options {
    /// Original Setup.exe, MSI, or MSIX produced by a trusted build.
    file: PathBuf,
    /// Separate output directory for the signed executable and its checksum.
    #[arg(long)]
    output: PathBuf,
    /// Absolute path to the publisher's Windows SDK signtool.exe.
    #[arg(long)]
    signtool: PathBuf,
    /// Thumbprint identifying a code signing certificate in the current user's store.
    #[arg(long)]
    certificate: String,
    /// RFC 3161 HTTPS timestamp service URL.
    #[arg(long)]
    timestamp_url: String,
    /// Independently obtained public verification key for the payload.
    #[arg(long)]
    public_key: Option<String>,
    /// Trusted pre-signing SHA-256 of the complete artifact, including the PE stub.
    #[arg(long)]
    input_sha256: String,
}

fn verify(path: &Path, trust: Trust) -> Result<(), Error> {
    Bundle::open(File::open(path)?, trust)?.verify()?;
    Ok(())
}

pub(super) fn run(options: Options) -> Result<(), Error> {
    let tool = options.signtool;
    if !tool.is_absolute()
        || !tool.is_file()
        || !options.timestamp_url.starts_with("https://")
        || options.certificate.len() != 40
        || !options.certificate.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(invalid(
            "supply an absolute SDK tool path, 40-digit certificate thumbprint and HTTPS timestamp URL",
        ));
    }
    let trust = match options.file.extension().and_then(|s| s.to_str()) {
        Some("exe") => Some(Trust::parse(
            options
                .public_key
                .as_deref()
                .ok_or_else(|| invalid("setup requires --public-key"))?,
        )?),
        Some("msi" | "msix") if options.public_key.is_none() => None,
        _ => return Err(invalid("expected a Setup.exe, .msi or .msix artifact")),
    };
    let name = options
        .file
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| invalid("invalid file name"))?;

    std::fs::create_dir_all(&options.output)?;
    let (exe, mut file) = Output::create(&options.output, name)?;
    io::copy(&mut File::open(&options.file)?, &mut file)?;
    file.sync_all()?;
    drop(file);
    let staged = exe.staged().canonicalize()?;
    if sha256(exe.open()?)? != options.input_sha256 {
        return Err(invalid("input SHA-256 differs from the trusted build"));
    }
    if let Some(pin) = trust {
        verify(&staged, pin)?;
    }
    let signed = Command::new(&tool)
        .args([
            "sign",
            "/fd",
            "SHA256",
            "/sha1",
            &options.certificate,
            "/tr",
            &options.timestamp_url,
            "/td",
            "SHA256",
        ])
        .arg(&staged)
        .status()?;
    if !signed.success()
        || !Command::new(&tool)
            .args(["verify", "/pa", "/all", "/tw"])
            .arg(&staged)
            .status()?
            .success()
    {
        return Err(invalid("Authenticode signing or verification failed"));
    }
    if let Some(pin) = trust {
        verify(&staged, pin)?;
    }
    let (sum, mut sidecar) = Output::create(&options.output, &format!("{name}.sha256"))?;
    writeln!(sidecar, "{}  {name}", sha256(exe.open()?)?)?;
    sidecar.sync_all()?;
    drop(sidecar);
    exe.publish()?;
    sum.publish()?;
    Ok(())
}
