//! Saving safely: atomic writes, a once-per-session .bak, a lock file while open, and
//! noticing when another program (or a sync app) changed the file under us.
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Write via a temp file in the same folder, flush it to disk, then rename over the target.
/// A crash or power cut leaves either the old file or the new one, never half of each.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = path.file_name().and_then(|n| n.to_str()).ok_or("bad file name")?;
    let tmp = dir.join(format!(".{name}.{}.tektmp", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        #[cfg(unix)]
        if let Ok(d) = File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Could not save {}: {e}", path.display()));
    }
    Ok(())
}

/// "Budget.xlsx" -> "Budget.xlsx.bak" beside it.
pub fn bak_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".bak");
    PathBuf::from(s)
}

/// Copy the current file to .bak (call once per session, before the first save).
pub fn make_backup(path: &Path) -> Result<Option<PathBuf>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let b = bak_path(path);
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    atomic_write(&b, &bytes)?;
    Ok(Some(b))
}

// ---------------- lock file ----------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LockInfo {
    pub app: String,
    pub pid: u32,
    pub host: String,
    pub user: String,
    pub started: u64,
    /// Refreshed every 30 s while the file is open.
    pub heartbeat: u64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum LockStatus {
    Acquired,
    /// An old lock from a TekSheet that is gone (crashed, or heartbeat older than 2 minutes). Taken over.
    TookOverStale { previous: LockInfo },
    /// Someone else has it open right now. The user may still open read-only or as a copy.
    HeldByOther { holder: LockInfo },
}

pub const STALE_AFTER_SECS: u64 = 120;

/// ".Budget.xlsx.tekedit" beside the file.
pub fn lock_path(path: &Path) -> PathBuf {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("workbook");
    path.with_file_name(format!(".{name}.tekedit"))
}

fn host() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| fs::read_to_string("/etc/hostname").map(|s| s.trim().to_string()).unwrap_or_default())
}
fn user() -> String {
    std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default()
}

fn me() -> LockInfo {
    LockInfo { app: "TekSheet".into(), pid: std::process::id(), host: host(), user: user(), started: now_secs(), heartbeat: now_secs() }
}

// Only Linux exposes /proc. Elsewhere we cannot tell, so we trust the heartbeat
// (a macOS build used to read "no /proc/<pid>" as "process is dead" and steal live locks).
#[cfg(target_os = "linux")]
fn pid_alive(pid: u32) -> Option<bool> {
    Some(Path::new(&format!("/proc/{pid}")).exists())
}
#[cfg(not(target_os = "linux"))]
fn pid_alive(_pid: u32) -> Option<bool> {
    None
}

pub fn is_stale(l: &LockInfo, now: u64) -> bool {
    if now.saturating_sub(l.heartbeat) > STALE_AFTER_SECS {
        return true;
    }
    if l.host == host() {
        if l.pid == std::process::id() {
            return false;
        }
        if let Some(alive) = pid_alive(l.pid) {
            return !alive;
        }
    }
    false
}

pub fn read_lock(path: &Path) -> Option<LockInfo> {
    serde_json::from_str(&fs::read_to_string(lock_path(path)).ok()?).ok()
}

pub fn acquire_lock(path: &Path) -> Result<LockStatus, String> {
    let lp = lock_path(path);
    let status = match read_lock(path) {
        Some(l) if l.pid == std::process::id() && l.host == host() => LockStatus::Acquired,
        Some(l) if !is_stale(&l, now_secs()) => return Ok(LockStatus::HeldByOther { holder: l }),
        Some(l) => LockStatus::TookOverStale { previous: l },
        None => LockStatus::Acquired,
    };
    let json = serde_json::to_string(&me()).map_err(|e| e.to_string())?;
    atomic_write(&lp, json.as_bytes())?;
    hide_on_windows(&lp);
    Ok(status)
}

pub fn heartbeat(path: &Path) -> Result<(), String> {
    let mut l = read_lock(path).unwrap_or_else(me);
    if l.pid != std::process::id() {
        return Err("lock belongs to another TekSheet".into());
    }
    l.heartbeat = now_secs();
    atomic_write(&lock_path(path), serde_json::to_string(&l).map_err(|e| e.to_string())?.as_bytes())
}

pub fn release_lock(path: &Path) {
    if read_lock(path).is_some_and(|l| l.pid == std::process::id() && l.host == host()) {
        let _ = fs::remove_file(lock_path(path));
    }
}

#[cfg(windows)]
fn hide_on_windows(p: &Path) {
    let _ = std::process::Command::new("attrib").arg("+h").arg(p).status();
}
#[cfg(not(windows))]
fn hide_on_windows(_p: &Path) {}

// ---------------- external change detection ----------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Fingerprint {
    pub len: u64,
    pub modified_ms: u128,
}

pub fn fingerprint(path: &Path) -> Option<Fingerprint> {
    let m = fs::metadata(path).ok()?;
    let modified_ms = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis();
    Some(Fingerprint { len: m.len(), modified_ms })
}

/// True when the file on disk no longer matches what we opened or last saved.
pub fn changed_on_disk(path: &Path, known: &Fingerprint) -> bool {
    match fingerprint(path) {
        Some(f) => f != *known,
        None => true,
    }
}

/// Sync tools leave copies like "Budget.sync-conflict-20261211-101010-ABC.xlsx" or "Budget (conflicted copy).xlsx".
pub fn find_sync_conflicts(path: &Path) -> Vec<PathBuf> {
    let Some(dir) = path.parent() else { return vec![] };
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_lowercase();
    let mut out = vec![];
    if let Ok(rd) = fs::read_dir(if dir.as_os_str().is_empty() { Path::new(".") } else { dir }) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if n.starts_with(&stem) && (n.contains(".sync-conflict-") || n.contains("conflicted copy") || n.contains("conflict")) && e.path() != path {
                out.push(e.path());
            }
        }
    }
    out.sort();
    out
}
