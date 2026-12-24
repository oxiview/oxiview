//! Windows x64 offline packaging and inspection. The command accepts only
//! explicit paths and deployment data, never commands from a project manifest.

mod build;
mod cargo;
mod config;
mod keys;
mod msi;
mod msix;
mod output;
mod sign;
mod sources;

use clap::{Args, Parser, Subcommand, ValueEnum};
use oxiview_installer_core::{Bundle, Trust};
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Write},
    path::PathBuf,
};

/// Bundler input, validation and output failures.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Invalid command line or configuration.
    #[error("{0}")]
    Input(String),
    /// Package or template validation failed.
    #[error(transparent)]
    Package(#[from] oxiview_installer_core::Error),
    /// An input could not be read or an artifact could not be created.
    #[error("bundler I/O failure: {0}")]
    Io(#[from] io::Error),
    /// Compression failed.
    #[error("archive creation failed: {0}")]
    Archive(String),
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Input(message.into())
}

#[derive(Parser)]
#[command(
    name = "cargo oxiview",
    about = "Package Windows x64 applications and verify releases"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Generate a private Ed25519 seed and print its public hex pin.
    Keygen {
        /// A new file on a private, access-controlled local volume.
        #[arg(long)]
        output: PathBuf,
    },
    /// Verify an embedded manifest and all files before printing the manifest.
    Inspect {
        /// Existing Setup.exe.
        file: PathBuf,
        /// Independently obtained Ed25519 public key, lowercase hex.
        #[arg(
            long,
            conflicts_with = "dev_unsigned",
            required_unless_present = "dev_unsigned"
        )]
        public_key: Option<String>,
        /// Accept only an explicitly unsigned development build.
        #[arg(long)]
        dev_unsigned: bool,
    },
    /// Preview or exercise the installer without installing anything.
    Installer {
        #[command(subcommand)]
        action: InstallerAction,
    },
    /// Authenticode-sign a new copy with the Windows SDK and verify the result.
    Sign(sign::Options),
    /// Assemble a verified installer and/or portable ZIP from prebuilt binaries.
    Bundle(Box<Build>),
}

#[derive(Subcommand)]
enum InstallerAction {
    /// Display an isolated template state on the native desktop.
    Preview {
        #[arg(long, default_value = "welcome")]
        scenario: String,
        #[arg(long)]
        locale: Option<String>,
        #[arg(long)]
        stub: Option<PathBuf>,
    },
    /// Run the window-free template replay.
    Test {
        #[arg(long)]
        stub: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    Setup,
    Zip,
    Msi,
    Msix,
}

#[derive(Args)]
struct Build {
    /// Application description. Resource paths are relative to this file.
    #[arg(long, default_value = "oxiview.toml")]
    config: PathBuf,
    /// Existing Windows x64 application executable.
    #[arg(long)]
    binary: Option<PathBuf>,
    /// Windows installation target.
    #[arg(long,default_value="x86_64-pc-windows-msvc",value_parser=["x86_64-pc-windows-msvc"])]
    target: String,
    /// Cargo manifest for the application to build.
    #[arg(long)]
    manifest_path: Option<PathBuf>,
    /// oxiview workspace manifest for compiling the two templates.
    #[arg(long)]
    tools_manifest: Option<PathBuf>,
    /// Unsigned, compiled setup template with the expected trust marker.
    #[arg(long)]
    stub: Option<PathBuf>,
    /// Compiled launcher/maintenance executable with the same trust marker.
    #[arg(long)]
    maintenance: Option<PathBuf>,
    /// Directory for new output artifacts. Existing releases are never overwritten.
    #[arg(long, default_value = "dist")]
    output: PathBuf,
    /// Comma-separated list of outputs.
    #[arg(long, value_delimiter = ',', default_value = "setup,zip")]
    format: Vec<Format>,
    /// Exact X.500 subject of the MSIX package signing certificate.
    #[arg(long)]
    msix_publisher: Option<String>,
    /// Ed25519 private key file. Required for production installers.
    #[arg(long, conflicts_with = "dev_unsigned")]
    signing_key: Option<PathBuf>,
    /// Permit unsigned packaging with development templates only.
    #[arg(long)]
    dev_unsigned: bool,
    /// Build any missing application and setup binaries with Cargo.
    #[arg(long)]
    release: bool,
}

/// Runs a bundling command using the given arguments following `cargo oxiview`.
/// Output goes to the standard output of the invoking CLI.
///
/// # Errors
/// Reports invalid inputs, failed verification and filesystem failures.
pub fn run(args: impl IntoIterator<Item = OsString>) -> Result<(), Error> {
    let arguments = std::iter::once(OsString::from("cargo oxiview")).chain(args);
    let cli = match Cli::try_parse_from(arguments) {
        Ok(value) => value,
        Err(error) if !error.use_stderr() => return error.print().map_err(Error::Io),
        Err(error) => return Err(invalid(error.to_string())),
    };
    let mut out = io::stdout().lock();
    match cli.command {
        Command::Installer { action } => {
            return match action {
                InstallerAction::Preview {
                    scenario,
                    locale,
                    stub,
                } => cargo::preview(&scenario, locale.as_deref(), false, stub.as_deref()),
                InstallerAction::Test { stub } => cargo::preview("", None, true, stub.as_deref()),
            };
        }
        Command::Sign(options) => return sign::run(options),
        Command::Keygen { output } => writeln!(out, "{}", keys::generate(&output)?)?,
        Command::Bundle(build) => {
            for artifact in build::assemble(*build)? {
                writeln!(out, "{}", artifact.display())?;
            }
        }
        Command::Inspect {
            file, public_key, ..
        } => {
            let trust = public_key
                .as_deref()
                .map(Trust::parse)
                .transpose()?
                .unwrap_or(Trust::Development);
            let mut bundle = Bundle::open(File::open(file)?, trust)?;
            bundle.verify()?;
            serde_json::to_writer_pretty(&mut out, bundle.manifest())
                .map_err(|e| invalid(e.to_string()))?;
            writeln!(out)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
