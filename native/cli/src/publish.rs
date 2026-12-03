use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use steassay_core::canonical;

use crate::{
    evidence::{Receipt, sarif},
    scope::Target,
};

pub(crate) fn write(
    target: &Target,
    configuration: &[PathBuf],
    receipt: &Receipt,
) -> io::Result<()> {
    let current = Target::open(&target.requested)?;
    if !target.same_root(&current) {
        return Err(io::Error::other(
            "The original artifact target or directory identity changed.",
        ));
    }
    let output = target.root.join(".ste-assay");
    for ancestor in output.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(info) if info.is_dir() && !info.is_symlink() => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            _ => {
                return Err(io::Error::other(
                    "Artifact directory has a non-directory or linked ancestor.",
                ));
            }
        }
    }
    let resolved_output = target.root.canonicalize()?.join(".ste-assay");
    let overlaps = configuration.iter().any(|path| {
        path.starts_with(&output)
            || path
                .canonicalize()
                .is_ok_and(|path| path.starts_with(&resolved_output))
    }) || receipt
        .scope
        .scanned_paths
        .iter()
        .any(|path| target.root.join(path).starts_with(&output));
    if overlaps {
        return Err(io::Error::other(
            "Artifact output overlaps an observed input.",
        ));
    }
    fs::create_dir_all(&output)?;
    let lock_path = output.join(".write-lock");
    check_existing(&lock_path)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)?;
    lock.try_lock().map_err(io::Error::other)?;
    let receipt_path = output.join("receipt.json");
    let sarif_path = output.join("report.sarif");
    check_existing(&receipt_path)?;
    check_existing(&sarif_path)?;

    let mut receipt_stage = tempfile::NamedTempFile::new_in(&output)?;
    let mut sarif_stage = tempfile::NamedTempFile::new_in(&output)?;
    receipt_stage.write_all(canonical(receipt)?.as_bytes())?;
    sarif_stage.write_all(canonical(&sarif(receipt)?)?.as_bytes())?;
    receipt_stage.as_file().sync_all()?;
    sarif_stage.as_file().sync_all()?;
    match fs::remove_file(&receipt_path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    sarif_stage.persist(sarif_path)?;
    receipt_stage.persist(receipt_path)?;
    Ok(())
}

fn check_existing(path: &Path) -> io::Result<()> {
    let info = match fs::symlink_metadata(path) {
        Ok(info) => info,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if !info.is_file() || info.is_symlink() || info.permissions().readonly() {
        return Err(io::Error::other(
            "Artifact output must be a writable regular file.",
        ));
    }
    #[cfg(unix)]
    let links = std::os::unix::fs::MetadataExt::nlink(&info);
    #[cfg(windows)]
    let links = winapi_util::file::information(&std::fs::File::open(path)?)?.number_of_links();
    #[cfg(not(any(unix, windows)))]
    let links = 0;
    if links != 1 {
        return Err(io::Error::other(
            "Artifact output must have exactly one filesystem link.",
        ));
    }
    Ok(())
}
