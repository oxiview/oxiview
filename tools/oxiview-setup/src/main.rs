//! CPU-only setup entry point. Preview never opens an archive. Normal runs
//! use the running executable and the verification pin built into its image.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod ui;
use oxiview_installer_core::{Bundle, Trust};
use oxiview_windows_installer::{self as engine, InstallMode, InstallOptions, Progress};
use std::{env, fs::File, io::Write, process::ExitCode};

const USAGE: &str = "Usage: Setup.exe [--silent] [--repair] [--accept-license] [--no-desktop] [--no-start-menu] [--locale en-US|zh-CN] | --verify | --recover | --headless | --preview SCENARIO";

#[derive(Default)]
struct Arguments {
    mode: Option<InstallMode>,
    locale: Option<String>,
    silent: bool,
    accept: bool,
    shortcuts: Option<InstallOptions>,
}

impl Arguments {
    fn read(args: &[String]) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--silent" => options.silent = true,
                "--repair" => options.mode = Some(InstallMode::Repair),
                "--accept-license" => options.accept = true,
                "--locale" => {
                    options.locale = Some(
                        args.next()
                            .filter(|l| matches!(l.as_str(), "en-US" | "zh-CN"))
                            .ok_or(USAGE)?
                            .clone(),
                    );
                }
                "--no-desktop" | "--no-start-menu" => {
                    let allowed = options.shortcuts.get_or_insert(InstallOptions {
                        desktop_shortcut: true,
                        start_menu: true,
                    });
                    if arg == "--no-desktop" {
                        allowed.desktop_shortcut = false;
                    } else {
                        allowed.start_menu = false;
                    }
                }
                _ => return Err(USAGE.into()),
            }
        }
        if options.mode == Some(InstallMode::Repair) && options.shortcuts.is_some() {
            return Err(USAGE.into());
        }
        Ok(options)
    }
}

fn open() -> Result<Bundle<File>, String> {
    let file = env::current_exe()
        .and_then(File::open)
        .map_err(|e| e.to_string())?;
    let pin = engine::trust().map_err(|e| e.to_string())?;
    Bundle::open(file, pin).map_err(|e| e.to_string())
}

fn execute(args: &[String]) -> Result<(), String> {
    if engine::machine_helper(args).map_err(|e| e.to_string())? {
        return Ok(());
    }
    match args {
        [arg] if arg == "--headless" => return ui::headless(),
        [arg] if arg == "--help" => {
            let _ = writeln!(std::io::stdout(), "{USAGE}");
            return Ok(());
        }
        [arg] if arg == "--recover" => {
            let out = engine::recover(&open()?).map_err(|e| e.to_string())?;
            let _ = writeln!(
                std::io::stdout(),
                "oxiview-setup-v1 recovered pending_cleanup={}",
                out.pending_cleanup
            );
            return Ok(());
        }
        [arg] if arg == "--verify" => return open()?.verify().map_err(|e| e.to_string()),
        [arg, scenario, rest @ ..] if arg == "--preview" => {
            let locale = match rest {
                [] => engine::chinese_locale(),
                [option, locale]
                    if option == "--locale" && matches!(locale.as_str(), "en-US" | "zh-CN") =>
                {
                    locale == "zh-CN"
                }
                _ => return Err(USAGE.into()),
            };
            return ui::preview(scenario, locale);
        }
        _ => {}
    }
    install(Arguments::read(args)?)
}

fn install(args: Arguments) -> Result<(), String> {
    let mut bundle = open()?;
    let manifest = bundle.manifest();
    let intent = args.mode.unwrap_or(InstallMode::Install);
    let mut options = InstallOptions::from(manifest);
    if let Some(limit) = args.shortcuts {
        options.desktop_shortcut &= limit.desktop_shortcut;
        options.start_menu &= limit.start_menu;
    }
    if args.silent {
        if intent != InstallMode::Repair && manifest.license.is_some() && !args.accept {
            return Err("license acceptance required: --accept-license".into());
        }
        let outcome = engine::install(&mut bundle, intent, options, || false, |_| {})
            .map_err(|e| e.to_string())?;
        let _ = writeln!(
            std::io::stdout(),
            "oxiview-setup-v1 installed pending_cleanup={}",
            outcome.pending_cleanup
        );
        return Ok(());
    }
    let locale = args.locale.as_deref().unwrap_or_else(|| {
        if engine::chinese_locale() {
            "zh-CN"
        } else {
            "en-US"
        }
    });
    let product = ui::Product {
        name: manifest.name.clone(),
        publisher: manifest.publisher.clone(),
        version: manifest.version.clone(),
        bytes: manifest.files.iter().map(|file| file.size).sum::<u64>()
            + manifest.maintenance.size * 2,
        start_menu: options.start_menu,
        desktop_shortcut: options.desktop_shortcut,
        machine: manifest.scope == "machine",
        repair: intent == InstallMode::Repair,
        trusted: matches!(engine::trust(), Ok(Trust::Signed(_))),
        chinese: manifest
            .locales
            .iter()
            .find(|s| s.as_str() == locale)
            .or_else(|| manifest.locales.first())
            .is_some_and(|s| s == "zh-CN"),
        destination: engine::install_root(manifest)
            .map_err(|e| e.to_string())?
            .display()
            .to_string(),
        accent: manifest.accent.clone(),
        license: manifest.license.clone(),
    };
    let digest = manifest.digest();
    drop(bundle);
    ui::run(product, move |choices, progress| {
        let mut bundle = open()?;
        if bundle.manifest().digest() != digest {
            return Err("package changed during confirmation".into());
        }
        let options = InstallOptions {
            start_menu: choices.start_menu,
            desktop_shortcut: choices.desktop_shortcut,
        };
        engine::install_interactive(
            &mut bundle,
            intent,
            options,
            || progress.cancelled(),
            |event| report(&progress, event),
        )
        .map(|out| out.root.join("Launcher.exe"))
        .map_err(|err| {
            if matches!(err, engine::Error::Cancelled) {
                "cancelled".into()
            } else {
                err.to_string()
            }
        })
    })
}

fn report(progress: &ui::Progress, event: Progress) {
    match event {
        Progress::Validating => progress.update("validating", None, true),
        Progress::Recovering => progress.update("recovering", None, false),
        Progress::Staging { written, total } => {
            progress.update("staging", Some(written as f64 / total.max(1) as f64), true);
        }
        Progress::Verifying => progress.update("verifying", None, true),
        Progress::Committing => progress.update("committing", None, false),
        Progress::Cleaning => progress.update("cleaning", Some(1.), false),
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os()
        .skip(1)
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    match execute(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "oxiview-setup-v1: {error}");
            #[cfg(windows)]
            if !args.iter().any(|s| {
                matches!(
                    s.as_str(),
                    "--silent"
                        | "--headless"
                        | "--verify"
                        | "--recover"
                        | "--oxiview-machine"
                        | "--help"
                )
            }) && error != "cancelled"
            {
                engine::show_setup_error(&error);
            }
            ExitCode::from(match error.as_str() {
                "cancelled" => 2,
                USAGE => 4,
                _ => 1,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn setup_rejects_unknown_paths_and_invalid_combinations() {
        for bad in [
            vec!["--target", "C:\\"],
            vec!["--repair", "--no-desktop"],
            vec!["--locale", "invalid"],
        ] {
            assert!(
                Arguments::read(&bad.into_iter().map(str::to_owned).collect::<Vec<_>>()).is_err()
            );
        }
    }
    #[test]
    fn headless_template_exercises_worker_and_pages() -> Result<(), String> {
        ui::headless()
    }
}
