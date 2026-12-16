//! Carrying out a sync plan: copy, verify, covers, then tag changes.
//!
//! Nothing is overwritten: a file that already exists is skipped and logged.
//! Each copy is written under a temporary name and only renamed into place
//! when complete, so a cancelled sync leaves no half-written music file.

use crate::plan::{Skipped, SyncPlan};
use crate::tags::{apply_with_backup, TagEdit};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const CHUNK: usize = 1024 * 1024;
pub const PART_SUFFIX: &str = ".podsync-part";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Copy,
    /// Making a converted copy; `convert_index` of `convert_count` says which.
    Convert,
    Verify,
    Cover,
    Tags,
    Done,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncProgress {
    pub phase: Phase,
    pub file: String,
    pub index: usize,
    pub count: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// While converting: the number of the file being converted (from 1) and how many there are.
    #[serde(default)]
    pub convert_index: usize,
    #[serde(default)]
    pub convert_count: usize,
    /// Seconds left, from the speed measured so far; `None` until there is enough to go on.
    #[serde(default)]
    pub eta_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub rel: String,
    pub error: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub copied: usize,
    pub verified: usize,
    pub bytes: u64,
    pub skipped: Vec<Skipped>,
    pub failed: Vec<Failure>,
    /// Copies whose size or checksum differ from the source.
    pub mismatched: Vec<Failure>,
    pub covers: usize,
    /// Copies that were converted (they count in `copied` too).
    #[serde(default)]
    pub converted: usize,
    pub tag_edits: usize,
    pub tag_backup: Option<String>,
    pub cancelled: bool,
}

/// Renames without replacing an existing file (renameat2 RENAME_NOREPLACE).
#[cfg(unix)]
pub fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let a = CString::new(from.as_os_str().as_bytes())?;
    let b = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both arguments are valid C strings; AT_FDCWD resolves them like rename(2).
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    match error.raw_os_error() {
        // Older kernels or file systems without the flag.
        Some(libc::EINVAL) | Some(libc::ENOSYS) => {
            if to.exists() {
                Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists))
            } else {
                std::fs::rename(from, to)
            }
        }
        _ => Err(error),
    }
}

/// Renames without replacing an existing file: MoveFileEx without MOVEFILE_REPLACE_EXISTING.
#[cfg(windows)]
pub fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |p: &Path| -> Vec<u16> {
        p.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    let (a, b) = (
        wide(&crate::paths::long(from)),
        wide(&crate::paths::long(to)),
    );
    // SAFETY: both are NUL-terminated UTF-16 strings; flags 0 means "do not replace".
    if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), 0) } != 0 {
        Ok(())
    } else {
        let error = std::io::Error::last_os_error();
        // ERROR_ALREADY_EXISTS (183) and ERROR_FILE_EXISTS (80)
        if matches!(error.raw_os_error(), Some(183) | Some(80)) {
            Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists))
        } else {
            Err(error)
        }
    }
}

/// Writes bytes to a new file; fails if the file exists.
pub fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = part_path(path);
    let _ = std::fs::remove_file(&part);
    let mut file = File::options().write(true).create_new(true).open(&part)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    rename_no_replace(&part, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })
}

fn part_path(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(PART_SUFFIX);
    dest.with_file_name(name)
}

pub fn sha256_file(path: &Path) -> std::io::Result<(u64, [u8; 32])> {
    let mut file = File::open(crate::paths::long(path))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hasher.update(&buf[..n]);
    }
    Ok((total, hasher.finalize().into()))
}

/// Reads a copy back and compares its size and SHA-256 with the source's.
pub fn verify(dest: &Path, size: u64, hash: &[u8; 32]) -> Result<(), String> {
    match sha256_file(dest) {
        Ok((n, _)) if n != size => Err(format!("size is {n} bytes instead of {size}")),
        Ok((_, h)) if &h != hash => Err("checksum differs from the source".into()),
        Ok(_) => Ok(()),
        Err(e) => Err(format!("could not read the copy back: {e}")),
    }
}

enum CopyOutcome {
    /// The checksum and length of what was read from the source.
    Copied([u8; 32], u64),
    Exists,
    Cancelled,
}

fn copy_one(
    source: &Path,
    dest: &Path,
    cancel: &AtomicBool,
    mut on_bytes: impl FnMut(u64),
) -> std::io::Result<CopyOutcome> {
    if dest.exists() {
        return Ok(CopyOutcome::Exists);
    }
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = part_path(dest);
    // A leftover from an interrupted PodSync run.
    if part.exists() {
        std::fs::remove_file(&part)?;
    }
    let mut input = File::open(crate::paths::long(source))?;
    let mut output = File::options().write(true).create_new(true).open(&part)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    let mut read = 0u64;
    let result = (|| {
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Ok(false);
            }
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            read += n as u64;
            output.write_all(&buf[..n])?;
            on_bytes(n as u64);
        }
        output.sync_all()?;
        Ok(true)
    })();
    drop(output);
    match result {
        Ok(true) => {}
        Ok(false) => {
            std::fs::remove_file(&part)?;
            return Ok(CopyOutcome::Cancelled);
        }
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    }
    match rename_no_replace(&part, dest) {
        Ok(()) => Ok(CopyOutcome::Copied(hasher.finalize().into(), read)),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                Ok(CopyOutcome::Exists)
            } else {
                Err(e)
            }
        }
    }
}

enum ConvertOutcome {
    /// Converted, verified and in place; the size of the new file.
    Done(u64),
    Exists,
    Cancelled,
    Failed(String),
}

/// Converts one song into its place on the iPod: written under a temporary name, decoded again to
/// check its length, and only then renamed into place. Nothing is overwritten.
fn convert_copy(
    copy: &crate::plan::PlannedCopy,
    spec: &crate::convert::ConvertSpec,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> ConvertOutcome {
    use crate::convert::{convert_file, ConvertError};
    if copy.dest.exists() {
        return ConvertOutcome::Exists;
    }
    let part = part_path(&copy.dest);
    let _ = std::fs::remove_file(&part);
    match convert_file(&copy.source, &part, spec, cancel, progress) {
        Ok(_) => {}
        Err(ConvertError::Cancelled) => return ConvertOutcome::Cancelled,
        Err(ConvertError::Failed(e)) => return ConvertOutcome::Failed(e),
    }
    let size = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    match rename_no_replace(&part, &copy.dest) {
        Ok(()) => ConvertOutcome::Done(size),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                ConvertOutcome::Exists
            } else {
                ConvertOutcome::Failed(crate::io_err(copy.dest.display(), e))
            }
        }
    }
}

/// Runs a plan. `log` receives one line per event; `progress` is called as
/// bytes move. Setting `cancel` stops after cleaning up the current file.
pub fn execute(
    plan: &SyncPlan,
    backups: &Path,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(String),
    emit_out: &mut dyn FnMut(SyncProgress),
) -> SyncReport {
    // Every event carries the time left, worked out from the bytes done and the speed so far.
    let mut tracker = crate::progress::Tracker::new();
    let mut progress = |mut p: SyncProgress| {
        p.eta_secs = match p.phase {
            Phase::Done => Some(0),
            _ => tracker.tick(p.bytes_done, p.bytes_total, p.index),
        };
        emit_out(p)
    };
    let mut report = SyncReport::default();
    for album in &plan.albums {
        report.skipped.extend(album.skipped.iter().cloned());
        for s in &album.skipped {
            log(format!("Skipped {}: {}", s.source.display(), s.reason));
        }
    }
    let copies: Vec<_> = plan.albums.iter().flat_map(|a| a.copies.iter()).collect();
    let count = copies.len();
    let convert_count = copies.iter().filter(|c| c.convert.is_some()).count();
    let mut convert_done = 0usize;
    let bytes_total = plan.bytes;
    let mut bytes_done = 0u64;
    let mut edits: Vec<(PathBuf, TagEdit)> = Vec::new();
    log(format!(
        "Sync started: {count} files, {} to {}.",
        crate::plan::human_bytes(bytes_total),
        plan.ipod_root.display()
    ));

    for (i, copy) in copies.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        let emit = |phase: Phase, done: u64| SyncProgress {
            phase,
            file: copy.rel.clone(),
            index: i,
            count,
            bytes_done: done,
            bytes_total,
            convert_index: convert_done,
            convert_count,
            eta_secs: None,
        };
        if let Some(spec) = &copy.convert {
            let start = bytes_done;
            bytes_done = start + copy.size;
            let number = convert_done + 1;
            let emit_convert = |fraction: f32| {
                let mut p = emit(
                    Phase::Convert,
                    start + (copy.size as f64 * fraction as f64) as u64,
                );
                p.convert_index = number;
                p.convert_count = convert_count;
                p
            };
            progress(emit_convert(0.0));
            match convert_copy(copy, spec, cancel, &mut |f| progress(emit_convert(f))) {
                ConvertOutcome::Done(actual) => {
                    convert_done += 1;
                    report.copied += 1;
                    report.verified += 1;
                    report.converted += 1;
                    report.bytes += actual;
                    log(format!(
                        "Converted and verified {} ({}).",
                        copy.rel, spec.description
                    ));
                    if let Some(edit) = &copy.edit {
                        edits.push((copy.dest.clone(), edit.clone()));
                    }
                }
                ConvertOutcome::Exists => {
                    log(format!(
                        "Skipped {}: a file with this name already exists.",
                        copy.rel
                    ));
                    report.skipped.push(Skipped {
                        source: copy.source.clone(),
                        rel: Some(copy.rel.clone()),
                        reason: "A file with this name already exists.".into(),
                    });
                }
                ConvertOutcome::Cancelled => {
                    log(format!(
                        "Cancelled while converting {}; the partial file was removed.",
                        copy.rel
                    ));
                    report.cancelled = true;
                    break;
                }
                ConvertOutcome::Failed(error) => {
                    log(format!("Could not convert {}: {error}", copy.rel));
                    report.failed.push(Failure {
                        rel: copy.rel.clone(),
                        error,
                    });
                }
            }
            continue;
        }
        progress(emit(Phase::Copy, bytes_done));
        let start = bytes_done;
        let mut moved = 0u64;
        let mut last_report = 0u64;
        let outcome = copy_one(&copy.source, &copy.dest, cancel, |n| {
            moved += n;
            if moved - last_report >= 4 * CHUNK as u64 {
                last_report = moved;
                progress(emit(Phase::Copy, start + moved));
            }
        });
        bytes_done = start + copy.size;
        match outcome {
            Ok(CopyOutcome::Cancelled) => {
                log(format!(
                    "Cancelled while copying {}; the partial file was removed.",
                    copy.rel
                ));
                report.cancelled = true;
                break;
            }
            Ok(CopyOutcome::Exists) => {
                log(format!(
                    "Skipped {}: a file with this name already exists.",
                    copy.rel
                ));
                report.skipped.push(Skipped {
                    source: copy.source.clone(),
                    rel: Some(copy.rel.clone()),
                    reason: "A file with this name already exists.".into(),
                });
            }
            Err(e) => {
                log(format!("Failed to copy {}: {e}", copy.rel));
                report.failed.push(Failure {
                    rel: copy.rel.clone(),
                    error: e.to_string(),
                });
            }
            Ok(CopyOutcome::Copied(source_hash, read)) => {
                report.copied += 1;
                report.bytes += copy.size;
                progress(emit(Phase::Verify, bytes_done));
                match verify(&copy.dest, read, &source_hash) {
                    Ok(()) => {
                        report.verified += 1;
                        log(format!("Copied and verified {}.", copy.rel));
                    }
                    Err(error) => {
                        log(format!("Verification failed for {}: {error}.", copy.rel));
                        report.mismatched.push(Failure {
                            rel: copy.rel.clone(),
                            error,
                        });
                    }
                }
                if let Some(edit) = &copy.edit {
                    edits.push((copy.dest.clone(), edit.clone()));
                }
            }
        }
    }

    if !report.cancelled {
        let covers: Vec<_> = plan
            .albums
            .iter()
            .filter_map(|a| a.cover.as_ref())
            .collect();
        for (i, planned) in covers.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                report.cancelled = true;
                break;
            }
            progress(SyncProgress {
                phase: Phase::Cover,
                file: planned.rel.clone(),
                index: i,
                count: covers.len(),
                bytes_done,
                bytes_total,
                convert_index: convert_done,
                convert_count,
                eta_secs: None,
            });
            match write_cover(planned) {
                Ok(true) => {
                    report.covers += 1;
                    log(format!("Wrote {} ({}).", planned.rel, planned.description));
                }
                Ok(false) => log(format!("Skipped {}: a cover already exists.", planned.rel)),
                Err(e) => {
                    log(format!("Could not write {}: {e}", planned.rel));
                    report.failed.push(Failure {
                        rel: planned.rel.clone(),
                        error: e,
                    });
                }
            }
        }
    }

    if !edits.is_empty() {
        progress(SyncProgress {
            phase: Phase::Tags,
            file: String::new(),
            index: 0,
            count: edits.len(),
            bytes_done,
            bytes_total,
            convert_index: convert_done,
            convert_count,
            eta_secs: None,
        });
        match apply_with_backup(&edits, backups, "Tags of the copies on the iPod") {
            Ok(backup) => {
                report.tag_edits = backup.entries.len();
                log(format!(
                    "Changed tags of {} copies on the iPod (backup {}).",
                    backup.entries.len(),
                    backup.id
                ));
                report.tag_backup = Some(backup.id);
            }
            Err(e) => {
                log(format!("Could not change tags on the iPod: {e}"));
                report.failed.push(Failure {
                    rel: "tags".into(),
                    error: e,
                });
            }
        }
    }

    progress(SyncProgress {
        phase: Phase::Done,
        file: String::new(),
        index: count,
        count,
        bytes_done,
        bytes_total,
        convert_index: convert_done,
        convert_count,
        eta_secs: None,
    });
    log(format!(
        "Sync {}: {} copied, {} skipped, {} failed, {} checksum problems, {} covers.",
        if report.cancelled {
            "cancelled"
        } else {
            "finished"
        },
        report.copied,
        report.skipped.len(),
        report.failed.len(),
        report.mismatched.len(),
        report.covers
    ));
    report
}

/// Writes one cover. Returns false when a cover exists and may not be replaced.
pub fn write_cover(planned: &crate::plan::PlannedCover) -> crate::Result<bool> {
    let jpeg = crate::cover::to_ipod_jpeg(&planned.source.load()?)?;
    if let Some(dir) = planned.dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| crate::io_err(dir.display(), e))?;
    }
    if planned.dest.exists() {
        if !planned.replaces {
            return Ok(false);
        }
        // Replacing was ticked by hand: write beside it, then swap.
        let part = part_path(&planned.dest);
        std::fs::write(&part, &jpeg).map_err(|e| crate::io_err(part.display(), e))?;
        std::fs::rename(&part, &planned.dest)
            .map_err(|e| crate::io_err(planned.dest.display(), e))?;
        return Ok(true);
    }
    match write_new(&planned.dest, &jpeg) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(crate::io_err(planned.dest.display(), e)),
    }
}
