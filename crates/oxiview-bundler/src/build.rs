//! Build a deterministic portable application ZIP. For an installer wrap the
//! same bytes with the checked maintenance tool and authenticated metadata.

use crate::{
    Build, Error, Format, config, invalid,
    keys::Signing,
    output::Output,
    sources::{self, Sources},
};
use oxiview_installer_core::{
    Bundle, MAINTENANCE_PATH, Manifest, append_payload, check_template, sha256,
};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

pub(super) fn assemble(mut build: Build) -> Result<Vec<PathBuf>, Error> {
    let (root, mut project) = config::read(&build.config)?;
    let patterns = std::mem::take(&mut project.windows.resources);
    let binary = project.app.binary.clone();
    let mut manifest = project.manifest(&root, build.signing_key.as_deref())?;
    crate::cargo::prepare(&mut build, &binary)?;
    let input = build
        .binary
        .as_deref()
        .ok_or_else(|| invalid("supply --binary or use --release to build the application"))?;
    let sources = sources::collect(&root, &patterns, input, &manifest.entrypoint)?;
    for (path, source) in &sources {
        manifest.files.push(sources::describe(
            path,
            source,
            build.signing_key.as_deref(),
        )?);
    }
    // Validate before interpolating the product data in any output paths.
    manifest.validate_portable()?;
    let stem = format!("{binary}-{}-x64", manifest.version);
    let setup = build.format.contains(&Format::Setup);
    if !setup && (build.signing_key.is_some() || build.dev_unsigned) {
        return Err(invalid(
            "the manifest signing policy applies only to --format setup",
        ));
    }
    if manifest.scope == "machine" && setup && build.signing_key.is_none() {
        return Err(invalid("machine setup requires --signing-key"));
    }
    if manifest.scope != "user" && build.format.contains(&Format::Msix) {
        return Err(invalid("MSIX requires user scope"));
    }
    fs::create_dir_all(&build.output)?;
    let mut files = Vec::new();
    if setup || build.format.contains(&Format::Zip) {
        portable(&build, &stem, &sources, &mut manifest, &mut files)?;
    }
    if build.format.contains(&Format::Msi) {
        let (artifact, file) = Output::create(&build.output, &format!("{stem}.msi"))?;
        crate::msi::export(file, &sources, &manifest)?;
        files.push(artifact);
    }
    if build.format.contains(&Format::Msix) {
        let publisher = build
            .msix_publisher
            .as_deref()
            .ok_or_else(|| invalid("supply --msix-publisher for MSIX"))?;
        let (artifact, file) = Output::create(&build.output, &format!("{stem}.msix"))?;
        crate::msix::export(file, &sources, &manifest, publisher)?;
        files.push(artifact);
    }
    let mut checksums = String::new();
    for file in &files {
        use std::fmt::Write;
        let _ = writeln!(
            &mut checksums,
            "{}  {}",
            sha256(file.open()?)?,
            file.name()?
        );
    }
    files.push(write(
        &build.output,
        &format!("{stem}.sha256"),
        checksums.as_bytes(),
    )?);
    files.iter().map(Output::publish).collect()
}

fn portable(
    build: &Build,
    stem: &str,
    sources: &Sources,
    manifest: &mut Manifest,
    files: &mut Vec<Output>,
) -> Result<(), Error> {
    let templates = build
        .format
        .contains(&Format::Setup)
        .then(|| Templates::load(build, manifest))
        .transpose()?;
    let (zip, file) = Output::create(&build.output, &format!("{stem}-Portable.zip"))?;
    let mut archive = compress(file, sources, manifest)?;
    manifest.payload_size = archive.metadata()?.len();
    archive.rewind()?;
    manifest.payload_sha256 = sha256(&mut archive)?;
    archive.rewind()?;
    if let Some(tools) = templates {
        let proof = tools.signer.proof(&manifest.canonical_bytes()?);
        let setup = tools.wrap(&build.output, stem, manifest, &proof, archive)?;
        files.push(setup);
        files.push(write(
            &build.output,
            &format!("{stem}.manifest.json"),
            &manifest.canonical_bytes()?,
        )?);
        files.push(write(
            &build.output,
            &format!("{stem}.manifest.sig"),
            proof.as_bytes(),
        )?);
    }
    if build.format.contains(&Format::Zip) {
        files.push(zip);
    }
    Ok(())
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> Result<Output, Error> {
    let (artifact, mut file) = Output::create(dir, name)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(artifact)
}

struct Templates {
    signer: Signing,
    stub: File,
    maintenance: File,
}

impl Templates {
    fn load(build: &Build, manifest: &mut Manifest) -> Result<Self, Error> {
        let Some(stub) = &build.stub else {
            return Err(invalid("setup requires --stub"));
        };
        let Some(maintenance) = &build.maintenance else {
            return Err(invalid("setup requires --maintenance"));
        };
        let signer = Signing::load(build.signing_key.as_deref(), build.dev_unsigned)?;
        let mut stub = File::open(stub)?;
        check_template(&mut stub, signer.trust(), true)?;
        manifest.maintenance =
            sources::describe(MAINTENANCE_PATH, maintenance, build.signing_key.as_deref())?;
        let mut maintenance = File::open(maintenance)?;
        check_template(&mut maintenance, signer.trust(), false)?;
        Ok(Self {
            signer,
            stub,
            maintenance,
        })
    }
    fn wrap(
        mut self,
        dir: &Path,
        stem: &str,
        manifest: &Manifest,
        proof: &str,
        archive: File,
    ) -> Result<Output, Error> {
        let (setup, mut file) = Output::create(dir, &format!("{stem}-Setup.exe"))?;
        io::copy(&mut self.stub, &mut file)?;
        append_payload(&mut file, manifest, proof, self.maintenance, archive)?;
        file.sync_all()?;
        let mut check = Bundle::open(file, self.signer.trust())?;
        check.verify()?;
        Ok(setup)
    }
}

fn compress(file: File, sources: &Sources, manifest: &Manifest) -> Result<File, Error> {
    let mut zip = ZipWriter::new(file);
    for spec in &manifest.files {
        let path = sources
            .get(&spec.path)
            .ok_or_else(|| invalid("missing source"))?;
        let mode = match path.extension().and_then(|v| v.to_str()) {
            Some("jpg" | "png" | "webp" | "zip" | "mp4" | "woff2") => CompressionMethod::Stored,
            _ => CompressionMethod::Deflated,
        };
        let opts = SimpleFileOptions::default()
            .compression_method(mode)
            .unix_permissions(0o644);
        zip.start_file(&spec.path, opts)
            .map_err(|e| Error::Archive(e.to_string()))?;
        let mut input = File::open(path)?.take(spec.size + 1);
        if io::copy(&mut input, &mut zip)? != spec.size {
            return Err(invalid("source changed during packaging"));
        }
    }
    let out = zip.finish().map_err(|e| Error::Archive(e.to_string()))?;
    out.sync_all()?;
    Ok(out)
}
