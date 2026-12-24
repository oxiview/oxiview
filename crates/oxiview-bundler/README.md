# Windows x64 packaging

Use the standalone `cargo-oxiview` command to package a native Windows application. Building or installing an ordinary application does not require the packaging crates. [Window Lab](https://github.com/oxiview/oxiview/blob/release/0.0.1-alpha.5/examples/window-lab/oxiview.toml) is the example project.

## Install the CLI

```sh
cargo install --locked oxiview-bundler --version 0.0.1-alpha.5
```

The CLI can export a ZIP, MSI or MSIX from an existing executable. The native setup UI lives in the [matching source tree](https://github.com/oxiview/oxiview/blob/release/0.0.1-alpha.5/tools/oxiview-setup/Cargo.toml). To build Setup.exe, check out `release/0.0.1-alpha.5` and run the examples below from its root, or supply prebuilt templates. For preview and test, use the workspace root or pass `--stub` to select a compiled template.

## Build a release

Run the following commands on a Windows x64 developer machine with Rust, the MSVC linker and Windows SDK. Use a private directory for the seed outside the application, resource tree, workspace and output directory. Back it up securely. Run key generation once for a publisher. Retain the printed public key in a separate trusted location.

```powershell
$seed = Join-Path $HOME "oxiview-release.seed"
$pin = cargo oxiview keygen --output $seed
cargo oxiview bundle --release --config examples/window-lab/oxiview.toml --format setup,zip --signing-key $seed --output dist
cargo oxiview inspect dist/window-lab-1.0.0-x64-Setup.exe --public-key $pin
```

The equivalent checkout-only command prefix is `cargo run -p oxiview-bundler --`. No tool is installed by the build. Use separate empty output directories for repeated runs. Publishing a file fails if its destination already exists.

- `--release` builds missing binaries with Cargo. Supply `--manifest-path` for an application outside the current workspace and `--tools-manifest` for the oxiview workspace. The CLI builds the two templates separately with the installer profile, static CRT and a compiled public verification pin.
- For prebuilt inputs, omit `--release` and pass `--binary app.exe --stub oxiview-setup.exe --maintenance oxiview-maintenance.exe`. Build both templates with `OXIVIEW_INSTALLER_PUBLIC_KEY` set to the same public hex pin. Only use trusted binaries. The bundler checks image structure and pin consistency. It cannot establish the provenance of the compiler or templates.
- For isolated per-user development, `--dev-unsigned` selects a separate build policy. Inspect those packages with `--dev-unsigned`. They cannot install machine-wide or receive online updates.
- `--format zip` needs only the application and resources. The portable ZIP contains no installation metadata. The EXE output includes a separate manifest and proof. A SHA-256 file covers the selected outputs.

## Describe an application

Paths in `windows.resources` are relative to the TOML file. List individual files or complete directories with a trailing `/**`. Specify the executable stem without `.exe`. Supply an optional UTF-8 license path in `windows.installer.license` and an sRGB `#RRGGBB` value in `accent`. The compact template supports English and simplified Chinese. Edit the [compiled view](https://github.com/oxiview/oxiview/blob/release/0.0.1-alpha.5/tools/oxiview-setup/src/ui/view.oxi) and rebuild the shell for custom pages. The runtime does not evaluate installer scripts.

Product ID and channel are lowercase ASCII identifiers. The display name may change. Keep the publisher label, verification pin and scope stable during upgrades. Use a positive increasing integer `revision` independently of the human-readable semantic version. Reuse the exact same package for a repair. A revision with different contents is rejected. One previous release can be retained with `retain_previous = 1`. Rollback does not migrate application data.

The EXE format allows up to 8,192 files, 2 GiB each for the combined expanded data and compressed archive, a 4 MiB manifest, a 64 MiB maintenance executable and a 128 MiB setup stub. The supported ZIP subset consists of regular files using Store or Deflate. Links, unsafe Windows paths, directory aliases and duplicate names are rejected. Use a local NTFS volume.

## Run and service an EXE installation

Double-click Setup for the native UI. The default scope is `user`. It uses the current user's Programs folder, normally `%LOCALAPPDATA%\Programs\<id>\<channel>`, and HKCU. Set `windows.scope = "machine"` for a separately built installer under `%ProgramFiles%\Oxiview Apps\<id>\<channel>` with HKLM registration and shared shortcuts. Machine setup requires a signed manifest. Interactive elevation also requires Windows publisher trust on the executing image. Silent machine deployment requires an already elevated process. No scope is inferred from elevation.

```text
Setup.exe --verify
Setup.exe --recover
Setup.exe --silent [--accept-license] [--no-desktop] [--no-start-menu]
Setup.exe --silent --repair
Launcher.exe [application arguments]
Maintenance.exe --verify
Maintenance.exe --recover
Maintenance.exe --repair <original-setup.exe>
Maintenance.exe --rollback
Maintenance.exe --update https://downloads.example.org/channel/latest-Setup.exe
Maintenance.exe --uninstall [--silent]
```

Wait for these GUI-subsystem executables to exit before checking their status. In PowerShell, use `Start-Process -Wait -PassThru`. Zero means success, 1 a general failure, 2 cancellation and 4 invalid arguments. Maintenance additionally reports 3 for a busy installation and 5 for required manual repair. Redirect stdout and stderr for unattended diagnostics. Interactive installation displays failures and allows retry.

A verified launcher starts the active executable directly. A single product lock coordinates recovery, publication and launches. Repair needs a matching verified source package. Removal checks the recorded owner and preserves altered and unrelated files. Empty channel locks can remain in the product parent. Windows can retain a running maintenance image until exit. The uninstaller moves it under the recorded state directory. Run `Setup.exe --recover` after it exits to retry cleanup without reinstalling. The next installation also retries it. Never delete the product tree as a recovery strategy.

The online command is an explicit per-user update. Use a direct HTTPS URL on port 443. It downloads to a private temporary file, disallows redirects and automatic authentication, and checks the release against the installed pin. It requires an increasing revision and unchanged identity and license. Existing shortcut opt-outs are retained. A different license requires interactive setup. There is no background service, periodic poll or automatic publisher-key rotation.

## Export and sign native packages

```powershell
cargo oxiview bundle --config examples/window-lab/oxiview.toml --binary target/release/window-lab.exe --format msi,msix --msix-publisher 'CN=Example Studio' --output native
```

The Rust writers emit an MSI database with an embedded cabinet and a desktop MSIX with a block map and generated logos. The MSIX publisher must match the signing certificate's X.500 subject. These are separate installation identities. Use their operating-system installation and servicing tools. Do not use EXE receipts for native packages or migrate files between formats.

| Output | Release ordering | Constraints |
| --- | --- | --- |
| MSI | Revision split into 8, 8 and 16 bits | User or machine, 1 GiB expanded, 4,096 combined paths, names representable in one supported code page (1252 or 936) |
| MSIX | Positive high word followed by two 16-bit components and zero | Per-user full-trust desktop app, revision below `65535 × 2^32`, requires signing for normal deployment |

Sign independently shipped applications and maintenance binaries **before** bundling. Sign the finished installer or native package last. Supply an independently trusted SHA-256 of the complete unsigned file. The optional Windows SDK signer uses the certificate store, requests an RFC 3161 timestamp, verifies the result and writes a new checksum. For MSI and MSIX omit `--public-key`. For setup use the Ed25519 public pin as well.

```powershell
cargo oxiview sign dist/window-lab-1.0.0-x64-Setup.exe --output signed --signtool $sdkSignTool --certificate $thumbprint --timestamp-url $timestamp --input-sha256 $trustedDigest --public-key $pin
```

An internal signature authenticates the manifest, maintenance tool and payload. Use Authenticode to authenticate the complete EXE. SignTool is a developer-side option. Runtime installation does not require it. See [Microsoft's package signing instructions](https://learn.microsoft.com/en-us/windows/msix/package/sign-app-package-using-signtool).

## Verify the templates

```sh
cargo oxiview installer test
cargo tree -p oxiview-setup --target x86_64-pc-windows-msvc
cargo tree -p window-lab --target x86_64-pc-windows-msvc
cargo test -p oxiview-bundler -p oxiview-installer-core -p oxiview-windows-installer -p oxiview-setup
```

Check the standalone setup tree excludes wgpu and the ordinary application tree excludes installation code. Building both in one Cargo invocation may unify renderer features. Inspect PE imports on the actual release build.

After confirming desktop readiness, run `cargo oxiview installer preview --scenario welcome --locale zh-CN`. Scenarios include `options`, `installing`, `files-in-use`, `disk-full`, `rollback`, `failure`, `cancelled` and `success`. Preview uses a sample product and never writes an installation. Selecting **Install** from the welcome preview runs a short simulation. Selecting **Launch** closes the preview without starting a process. The standalone `installing` scenario stays at 68% for inspection. Real packages control shortcut availability through their signed manifest. For native acceptance use the [distribution plan](https://github.com/oxiview/oxiview/blob/release/0.0.1-alpha.5/docs/plans/m13-distribution.md).
