//! Local version history (compressed snapshots in the app data folder) and the crash-recovery journal.
//! No cloud: everything stays on this computer.
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};

use crate::engine::Book;
use crate::files::atomic_write;

pub const DEFAULT_RETENTION: usize = 50;
pub const DEFAULT_INTERVAL_MIN: u32 = 5;

/// Short stable folder name for a file path (FNV-1a, lowercased so C:\A and c:\a match on Windows).
pub fn path_key(path: &Path) -> String {
    let s = path.to_string_lossy().to_lowercase().replace('\\', "/");
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let stem: String = path.file_stem().and_then(|x| x.to_str()).unwrap_or("book").chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_').take(24).collect();
    format!("{stem}-{h:016x}")
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Snapshot {
    pub file: PathBuf,
    /// Local time, e.g. "2026-12-11 23:05:10".
    pub when: String,
    /// "save", "auto" or "restore".
    pub reason: String,
    pub bytes: u64,
}

pub struct SnapshotStore {
    pub root: PathBuf,
    pub retention: usize,
}

fn gz(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut e = GzEncoder::new(Vec::new(), Compression::default());
    e.write_all(bytes).map_err(|e| e.to_string())?;
    e.finish().map_err(|e| e.to_string())
}

fn gunzip(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut d = GzDecoder::new(bytes);
    let mut out = Vec::new();
    d.read_to_end(&mut out).map_err(|e| format!("snapshot is damaged: {e}"))?;
    Ok(out)
}

impl SnapshotStore {
    pub fn new(app_data: &Path, retention: usize) -> SnapshotStore {
        SnapshotStore { root: app_data.join("snapshots"), retention: retention.max(1) }
    }

    pub fn dir_for(&self, doc: &Path) -> PathBuf {
        self.root.join(path_key(doc))
    }

    /// Store a compressed copy of the workbook (.xlsx bytes). Prunes to the retention limit.
    pub fn take(&self, doc: &Path, xlsx: &[u8], reason: &str) -> Result<Snapshot, String> {
        let dir = self.dir_for(doc);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let now = chrono::Local::now();
        let mut name = format!("{}-{reason}.xlsx.gz", now.format("%Y%m%d-%H%M%S-%3f"));
        let mut n = 1;
        while dir.join(&name).exists() {
            name = format!("{}-{n}-{reason}.xlsx.gz", now.format("%Y%m%d-%H%M%S-%3f"));
            n += 1;
        }
        let data = gz(xlsx)?;
        let file = dir.join(&name);
        atomic_write(&file, &data)?;
        fs::write(dir.join("source.txt"), doc.to_string_lossy().as_bytes()).ok();
        self.prune(doc)?;
        Ok(Snapshot { file, when: now.format("%Y-%m-%d %H:%M:%S").to_string(), reason: reason.into(), bytes: data.len() as u64 })
    }

    /// Newest first.
    pub fn list(&self, doc: &Path) -> Vec<Snapshot> {
        let dir = self.dir_for(doc);
        let mut v: Vec<Snapshot> = fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        let stem = name.strip_suffix(".xlsx.gz")?;
                        let mut parts = stem.splitn(4, '-');
                        let (d, t, _ms) = (parts.next()?, parts.next()?, parts.next()?);
                        let reason = stem.rsplit('-').next().unwrap_or("save").to_string();
                        let when = format!("{}-{}-{} {}:{}:{}", &d[0..4], &d[4..6], &d[6..8], &t[0..2], &t[2..4], &t[4..6]);
                        Some(Snapshot { file: e.path(), when, reason, bytes: e.metadata().map(|m| m.len()).unwrap_or(0) })
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by(|a, b| b.file.cmp(&a.file));
        v
    }

    pub fn prune(&self, doc: &Path) -> Result<usize, String> {
        let list = self.list(doc);
        let mut removed = 0;
        for s in list.iter().skip(self.retention) {
            fs::remove_file(&s.file).map_err(|e| e.to_string())?;
            removed += 1;
        }
        Ok(removed)
    }

    /// The .xlsx bytes of a snapshot (to open as an old version).
    pub fn read(&self, snap: &Path) -> Result<Vec<u8>, String> {
        if !snap.starts_with(&self.root) {
            return Err("not a TekSheet snapshot".into());
        }
        gunzip(&fs::read(snap).map_err(|e| e.to_string())?)
    }

    /// Write a snapshot out as a new file; never overwrites the original document.
    pub fn restore_as_copy(&self, snap: &Path, dest: &Path) -> Result<(), String> {
        if dest.exists() {
            return Err(format!("{} already exists; pick another name", dest.display()));
        }
        let bytes = self.read(snap)?;
        atomic_write(dest, &bytes)
    }
}

/// "Budget.xlsx" + "2026-12-11 23:05:10" -> "Budget (restored 2026-12-11 2305).xlsx"
pub fn restored_name(doc: &Path, when: &str) -> PathBuf {
    let stem = doc.file_stem().and_then(|s| s.to_str()).unwrap_or("Workbook");
    let w: String = when.replace(':', "").chars().take(15).collect();
    doc.with_file_name(format!("{stem} (restored {w}).xlsx"))
}

// ---------------- crash recovery journal ----------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct JournalMeta {
    /// The document this belongs to, if it was ever saved.
    pub doc: Option<PathBuf>,
    pub when: String,
    pub revision: u64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RecoveryEntry {
    pub id: String,
    pub meta: JournalMeta,
}

pub struct Journal {
    pub dir: PathBuf,
}

impl Journal {
    pub fn new(app_data: &Path) -> Journal {
        Journal { dir: app_data.join("recovery") }
    }

    fn id_for(doc: Option<&Path>, session: &str) -> String {
        match doc {
            Some(d) => path_key(d),
            None => format!("untitled-{session}"),
        }
    }

    /// Write the unsaved state (engine format, compressed) so a crash loses at most one interval.
    pub fn write(&self, doc: Option<&Path>, session: &str, book: &Book) -> Result<String, String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let id = Self::id_for(doc, session);
        let data = gz(&book.to_internal_bytes())?;
        atomic_write(&self.dir.join(format!("{id}.tekjournal")), &data)?;
        let meta = JournalMeta { doc: doc.map(|p| p.to_path_buf()), when: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), revision: book.revision };
        atomic_write(&self.dir.join(format!("{id}.json")), serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?.as_bytes())?;
        Ok(id)
    }

    /// Clean close or successful save: nothing to recover.
    pub fn clear(&self, doc: Option<&Path>, session: &str) {
        let id = Self::id_for(doc, session);
        let _ = fs::remove_file(self.dir.join(format!("{id}.tekjournal")));
        let _ = fs::remove_file(self.dir.join(format!("{id}.json")));
    }

    pub fn entries(&self) -> Vec<RecoveryEntry> {
        let mut v: Vec<RecoveryEntry> = fs::read_dir(&self.dir)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        let id = name.strip_suffix(".json")?.to_string();
                        if !self.dir.join(format!("{id}.tekjournal")).exists() {
                            return None;
                        }
                        let meta: JournalMeta = serde_json::from_str(&fs::read_to_string(e.path()).ok()?).ok()?;
                        Some(RecoveryEntry { id, meta })
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by(|a, b| b.meta.when.cmp(&a.meta.when));
        v
    }

    pub fn recover(&self, id: &str) -> Result<Book, String> {
        if id.contains('/') || id.contains('\\') || id.contains("..") {
            return Err("bad recovery id".into());
        }
        let bytes = gunzip(&fs::read(self.dir.join(format!("{id}.tekjournal"))).map_err(|e| e.to_string())?)?;
        Book::from_internal_bytes(&bytes)
    }

    pub fn discard(&self, id: &str) {
        if id.contains('/') || id.contains('\\') || id.contains("..") {
            return;
        }
        let _ = fs::remove_file(self.dir.join(format!("{id}.tekjournal")));
        let _ = fs::remove_file(self.dir.join(format!("{id}.json")));
    }
}
