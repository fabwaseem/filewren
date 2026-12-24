// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Taking a file into the archive without ever harming the one it came from.
//!
//! The source is opened for reading only. Its bytes are hashed while they are copied to a hidden
//! temporary file in the target folder, that copy is read back and hashed again, and only a match
//! gets a real name. Naming never replaces an existing file.
use super::names;
use crate::error::{AppError, Res};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Unfinished copies start with this. They are the only files Filewren ever clears up by itself.
pub const PARTIAL: &str = ".filewren-part-";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    pub path: PathBuf,
    pub sha256: String,
    pub bytes: u64,
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hash_bytes(b: &[u8]) -> String {
    hex(&Sha256::digest(b))
}

/// Read to the end, hashing, and pass every block to `sink`.
fn pump(mut r: impl Read, stop: &AtomicBool, mut sink: impl FnMut(&[u8]) -> std::io::Result<()>) -> Res<(String, u64)> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0u64;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(AppError::cancelled());
        }
        let n = match r.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        h.update(&buf[..n]);
        sink(&buf[..n])?;
        total += n as u64;
    }
    Ok((hex(&h.finalize()), total))
}

pub fn hash_file(path: &Path, stop: &AtomicBool) -> Res<(String, u64)> {
    pump(File::open(path)?, stop, |_| Ok(()))
}

/// Give a finished temporary file its name, counting up instead of replacing anything.
fn settle(mut tmp: tempfile::TempPath, dir: &Path, stem: &str, ext: &str) -> Res<PathBuf> {
    for n in 1..10_000 {
        let to = dir.join(names::numbered(stem, ext, n));
        match tmp.persist_noclobber(&to) {
            Ok(()) => return Ok(to),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists || to.exists() => tmp = e.path,
            Err(e) => return Err(e.error.into()),
        }
    }
    Err(AppError::new("names", "There are too many files with the same name in this folder.", "Rename some of them in your file manager, then try again."))
}

fn partial(dir: &Path) -> Res<tempfile::NamedTempFile> {
    fs::create_dir_all(dir)?;
    Ok(tempfile::Builder::new().prefix(PARTIAL).suffix(".tmp").tempfile_in(dir)?)
}

fn finish(tmp: tempfile::NamedTempFile, sha: &str, dir: &Path, stem: &str, ext: &str, stop: &AtomicBool) -> Res<PathBuf> {
    tmp.as_file().sync_all()?;
    let (again, _) = hash_file(tmp.path(), stop)?;
    if again != sha {
        // Dropping `tmp` removes the bad copy. The source was only read.
        return Err(AppError::new("mismatch", "The copy did not match the original, so it was thrown away.", "The original is untouched. Check the disk for errors, then add the file again."));
    }
    let to = settle(tmp.into_temp_path(), dir, stem, ext)?;
    protect(&to);
    Ok(to)
}

/// Originals are marked read-only, so no other program changes one by accident.
pub fn protect(p: &Path) {
    if let Ok(m) = fs::metadata(p) {
        let mut r = m.permissions();
        r.set_readonly(true);
        let _ = fs::set_permissions(p, r);
    }
}

#[cfg_attr(not(unix), allow(clippy::permissions_set_readonly_false))]
pub fn release(p: &Path) {
    if let Ok(m) = fs::metadata(p)
        && m.permissions().readonly()
    {
        let mut r = m.permissions();
        #[cfg(unix)]
        {
            // Writable for the owner only. The short way would open it to everyone.
            use std::os::unix::fs::PermissionsExt;
            r.set_mode(r.mode() | 0o200);
        }
        #[cfg(not(unix))]
        r.set_readonly(false);
        let _ = fs::set_permissions(p, r);
    }
}

pub fn take_file(src: &Path, dir: &Path, stem: &str, ext: &str, stop: &AtomicBool) -> Res<Taken> {
    let f = File::open(src)?;
    let before = f.metadata()?;
    if !before.is_file() {
        return Err(AppError::new("not_file", "That is a folder, not a file.", "Add the files inside it instead."));
    }
    if before.len() == 0 {
        return Err(AppError::new("empty", "This file is empty.", "If it is still being saved or downloaded, wait a moment and add it again."));
    }
    let mut tmp = partial(dir)?;
    let (sha256, bytes) = pump(&f, stop, |b| tmp.as_file_mut().write_all(b))?;
    let after = fs::metadata(src)?;
    if after.len() != bytes || after.modified().ok() != before.modified().ok() {
        return Err(AppError::new("changing", "This file changed while it was being copied.", "Wait until the other program has finished with it, then add it again."));
    }
    if let Ok(t) = before.modified() {
        let _ = tmp.as_file().set_modified(t);
    }
    let path = finish(tmp, &sha256, dir, stem, ext, stop)?;
    Ok(Taken { path, sha256, bytes })
}

pub fn take_bytes(data: &[u8], dir: &Path, stem: &str, ext: &str) -> Res<Taken> {
    let mut tmp = partial(dir)?;
    tmp.as_file_mut().write_all(data)?;
    let sha256 = hash_bytes(data);
    let path = finish(tmp, &sha256, dir, stem, ext, &AtomicBool::new(false))?;
    Ok(Taken { path, sha256, bytes: data.len() as u64 })
}

/// A name in `dir` that is free right now. `current` counts as free, so nothing moves needlessly.
pub fn free_name(dir: &Path, stem: &str, ext: &str, current: Option<&Path>) -> PathBuf {
    let mut n = 1;
    loop {
        let to = dir.join(names::numbered(stem, ext, n));
        if current == Some(to.as_path()) || !to.exists() || n > 10_000 {
            return to;
        }
        n += 1;
    }
}

/// Rename inside the archive. Fails rather than replacing anything.
pub fn move_file(from: &Path, to: &Path) -> Res<()> {
    if from == to {
        return Ok(());
    }
    if let Some(d) = to.parent() {
        fs::create_dir_all(d)?;
    }
    // Only the capitals changed: the same file on Windows and macOS, so a plain rename is right.
    let same = to.exists() && matches!((fs::canonicalize(from), fs::canonicalize(to)), (Ok(a), Ok(b)) if a == b);
    if same {
        return Ok(fs::rename(from, to)?);
    }
    rename_new(from, to)?;
    Ok(())
}

#[cfg(windows)]
fn rename_new(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    use windows::core::PCWSTR;
    let wide = |p: &Path| -> std::io::Result<Vec<u16>> { Ok(std::path::absolute(p)?.as_os_str().encode_wide().chain([0]).collect()) };
    let (a, b) = (wide(from)?, wide(to)?);
    // SAFETY: both strings are zero-terminated and outlive the call. Without the "replace" flag Windows refuses an existing name.
    unsafe { MoveFileExW(PCWSTR(a.as_ptr()), PCWSTR(b.as_ptr()), MOVEFILE_WRITE_THROUGH) }.map_err(|_| std::io::Error::last_os_error())
}

#[cfg(not(windows))]
fn rename_new(from: &Path, to: &Path) -> std::io::Result<()> {
    link_new(from, to)?;
    // The new name has to be on the disk before anything else relies on it.
    if let Some(d) = to.parent() {
        File::open(d)?.sync_all()?;
    }
    Ok(())
}

/// A second name for the same file, then the first one goes: an existing name is never replaced.
#[cfg(any(not(windows), test))]
fn link_new(from: &Path, to: &Path) -> std::io::Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => fs::remove_file(from),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists || !from.exists() => Err(e),
        // Drives such as exFAT know no second names. Filewren runs once, so nobody else takes the name in between.
        Err(_) if !to.exists() => fs::rename(from, to),
        Err(e) => Err(e),
    }
}

/// Remove copies that a crash left unfinished. Nothing else matches the prefix.
pub fn clear_partials(dir: &Path) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(PARTIAL) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// Write a file we made ourselves (exports, notes) in one step.
pub fn write_atomic(to: &Path, data: &[u8]) -> Res<()> {
    let dir = to.parent().ok_or_else(|| AppError::internal("no folder"))?;
    let mut tmp = partial(dir)?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(to).map_err(|e| AppError::from(e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go() -> AtomicBool {
        AtomicBool::new(false)
    }

    #[test]
    fn a_link_never_replaces_a_file() {
        let t = tempfile::tempdir().unwrap();
        let (a, b, c) = (t.path().join("a"), t.path().join("b"), t.path().join("c"));
        fs::write(&a, b"one").unwrap();
        fs::write(&b, b"two").unwrap();
        assert!(link_new(&a, &b).is_err());
        assert_eq!((fs::read(&a).unwrap(), fs::read(&b).unwrap()), (b"one".to_vec(), b"two".to_vec()));
        link_new(&a, &c).unwrap();
        assert!(!a.exists());
        assert_eq!(fs::read(&c).unwrap(), b"one");
        assert!(link_new(&a, &t.path().join("d")).is_err(), "a missing file is an error");
    }
    #[test]
    fn copy_is_identical_and_source_untouched() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("letter.pdf");
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7 % 251) as u8).collect();
        fs::write(&src, &data).unwrap();
        let when = fs::metadata(&src).unwrap().modified().unwrap();
        let k = take_file(&src, &t.path().join("in"), "letter", "pdf", &go()).unwrap();
        assert_eq!(fs::read(&k.path).unwrap(), data);
        assert_eq!(k.sha256, hash_bytes(&data));
        assert_eq!(fs::read(&src).unwrap(), data);
        let m = fs::metadata(&src).unwrap();
        assert_eq!(m.modified().unwrap(), when);
        assert!(!m.permissions().readonly(), "the source keeps its own attributes");
        assert!(fs::metadata(&k.path).unwrap().permissions().readonly());
        assert!(fs::write(&k.path, b"x").is_err(), "a stored original refuses to be overwritten");
        release(&k.path);
    }

    #[test]
    fn never_replaces_an_existing_file() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("in");
        for i in 0..4u8 {
            let k = take_bytes(&[i; 10], &d, "scan", "pdf").unwrap();
            assert_eq!(fs::read(&k.path).unwrap(), vec![i; 10]);
        }
        let mut n: Vec<_> = fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        n.sort();
        assert_eq!(n, ["scan (2).pdf", "scan (3).pdf", "scan (4).pdf", "scan.pdf"]);
        let (a, b) = (d.join("scan.pdf"), d.join("scan (2).pdf"));
        assert!(move_file(&a, &b).is_err());
        assert_eq!(fs::read(&a).unwrap(), vec![0; 10]);
        assert_eq!(fs::read(&b).unwrap(), vec![1; 10]);
        for e in fs::read_dir(&d).unwrap().flatten() {
            release(&e.path());
        }
    }

    #[test]
    fn stopping_or_failing_leaves_nothing_behind() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("a.pdf");
        fs::write(&src, vec![1; 100]).unwrap();
        let d = t.path().join("in");
        assert_eq!(take_file(&src, &d, "a", "pdf", &AtomicBool::new(true)).unwrap_err().code, "cancelled");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 0);
        fs::write(&src, b"").unwrap();
        assert_eq!(take_file(&src, &d, "a", "pdf", &go()).unwrap_err().code, "empty");
        assert!(take_file(t.path(), &d, "a", "pdf", &go()).map_err(|e| e.code).is_err());
        assert!(src.exists());
    }

    #[test]
    fn capitals_can_be_corrected_and_partials_cleared() {
        let t = tempfile::tempdir().unwrap();
        let a = t.path().join("northmoor.pdf");
        fs::write(&a, b"1").unwrap();
        move_file(&a, &t.path().join("Northmoor.pdf")).unwrap();
        assert_eq!(fs::read_dir(t.path()).unwrap().flatten().next().unwrap().file_name(), "Northmoor.pdf");
        fs::write(t.path().join(format!("{PARTIAL}x.tmp")), b"half").unwrap();
        clear_partials(t.path());
        assert_eq!(fs::read_dir(t.path()).unwrap().count(), 1);
    }
}
