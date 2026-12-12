//! TekSheet desktop shell: one open workbook, file safety, settings, and the command bridge to the UI.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};
use teksheet_core::csvio::{self, ExportOptions, ImportOptions};
use teksheet_core::data::{self, AutoFilter, FindOptions, SortKey, Validation};
use teksheet_core::engine::{Book, Rect};
use teksheet_core::fidelity::{self, FidelityReport};
use teksheet_core::files::{self, Fingerprint, LockStatus};
use teksheet_core::snapshots::{Journal, SnapshotStore};

type CmdResult<T> = Result<T, String>;

pub const TAURI_CONF: &str = include_str!("../tauri.conf.json");
pub const LINKED_CRATES: &str = include_str!(concat!(env!("OUT_DIR"), "/linked-crates.txt"));

/// The headless self-test behind "TekSheet --diagnose".
pub fn diagnose() -> teksheet_core::diagnose::Report {
    teksheet_core::diagnose::run(LINKED_CRATES, TAURI_CONF)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Custom {
    pub text: Option<String>,
    pub accent: Option<String>,
    pub background: Option<String>,
    pub button: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub custom: Custom,
    pub font_family: String,
    pub font_size: u32,
    pub autosave_minutes: u32,
    pub snapshots_enabled: bool,
    pub snapshot_retention: usize,
    pub backup_on_first_save: bool,
    /// Off by default. When on, the app asks GitHub (Napistu69/TekSheet) for the latest release, nothing else.
    pub update_check: bool,
    pub recent: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "ember".into(),
            custom: Custom { text: None, accent: None, background: None, button: None },
            font_family: "Segoe UI".into(),
            font_size: 14,
            autosave_minutes: 5,
            snapshots_enabled: true,
            snapshot_retention: 50,
            backup_on_first_save: true,
            update_check: false,
            recent: vec![],
        }
    }
}

impl Default for Custom {
    fn default() -> Self {
        Custom { text: None, accent: None, background: None, button: None }
    }
}

impl Settings {
    pub fn load(p: &Path) -> Settings {
        std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    pub fn add_recent(&mut self, path: &str) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_string());
        self.recent.truncate(12);
    }
}

pub struct Doc {
    pub book: Book,
    pub path: Option<PathBuf>,
    pub fingerprint: Option<Fingerprint>,
    pub report: FidelityReport,
    pub backed_up: bool,
    pub saved_revision: u64,
    pub journal_revision: u64,
    pub last_snapshot: Instant,
}

impl Doc {
    fn new(book: Book) -> Doc {
        Doc { saved_revision: book.revision, journal_revision: book.revision, book, path: None, fingerprint: None, report: FidelityReport::default(), backed_up: false, last_snapshot: Instant::now() }
    }
}

pub struct AppState {
    pub doc: Mutex<Doc>,
    pub settings: Mutex<Settings>,
    pub settings_path: PathBuf,
    pub data_dir: PathBuf,
    pub session: String,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn ext(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

/// Everything the UI does to the open workbook goes through one tagged action.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Action {
    Sheets,
    Layout { sheet: u32 },
    Viewport { rect: Rect },
    Content { sheet: u32, row: i32, col: i32 },
    Stats { rect: Rect },
    SetInput { sheet: u32, row: i32, col: i32, text: String, #[serde(default)] force: bool },
    Clear { rect: Rect },
    Fill { source: Rect, to: Rect },
    Undo,
    Redo,
    Copy { rect: Rect, cut: bool },
    Paste { rect: Rect, text: String },
    Style { rect: Rect, path: String, value: String },
    Border { rect: Rect, kind: String, style: String, color: String },
    Merge { rect: Rect },
    Unmerge { rect: Rect },
    Freeze { sheet: u32, rows: i32, cols: i32 },
    ColWidth { sheet: u32, col: i32, col2: i32, width: f64 },
    RowHeight { sheet: u32, row: i32, row2: i32, height: f64 },
    InsertRows { sheet: u32, row: i32, count: i32 },
    DeleteRows { sheet: u32, row: i32, count: i32 },
    InsertCols { sheet: u32, col: i32, count: i32 },
    DeleteCols { sheet: u32, col: i32, count: i32 },
    DetectHeader { rect: Rect },
    Sort { rect: Rect, keys: Vec<SortKey>, header: bool },
    Filter { filter: AutoFilter },
    ClearFilter { sheet: u32 },
    Distinct { rect: Rect, col: i32 },
    SetValidation { validation: Validation },
    RemoveValidation { sheet: u32, rect: Rect },
    ValidationAt { sheet: u32, row: i32, col: i32 },
    AddCf { sheet: u32, range: String, rule: Value },
    ListCf { sheet: u32 },
    DeleteCf { sheet: u32, index: u32 },
    Find { options: FindOptions },
    ReplaceAll { options: FindOptions },
    AddSheet,
    RenameSheet { sheet: u32, name: String },
    DeleteSheet { sheet: u32 },
    DuplicateSheet { sheet: u32 },
    MoveSheet { sheet: u32, to: u32 },
    SheetColor { sheet: u32, color: String },
    SheetHidden { sheet: u32, hidden: bool },
    CycleRef { text: String, start: usize, end: usize },
    Circular,
    DefinedNames,
    Jump { sheet: u32, row: i32, col: i32, dr: i32, dc: i32 },
}

fn ok() -> CmdResult<Value> {
    Ok(json!({ "ok": true }))
}

/// Runs an action against a book. Kept free of Tauri so it can be unit-tested.
pub fn apply_action(b: &mut Book, a: Action) -> CmdResult<Value> {
    let v = |x: &dyn erased::Ser| serde_json::to_value(x.json()).map_err(err);
    match a {
        Action::Sheets => v(&b.sheets()),
        Action::Layout { sheet } => v(&b.layout(sheet)?),
        Action::Viewport { rect } => v(&b.viewport(rect)),
        Action::Content { sheet, row, col } => Ok(json!({ "content": b.content(sheet, row, col), "style": b.cell_style(sheet, row, col) })),
        Action::Stats { rect } => v(&b.stats(rect)),
        Action::SetInput { sheet, row, col, text, force } => {
            if let Some(f) = Book::names_online_function(&text) {
                return Ok(json!({ "ok": false, "style": "stop", "title": "Offline by design", "message": format!("{f} would need the internet. TekSheet never goes online, so this function is switched off.") }));
            }
            if !force {
                if let Some(o) = data::check_input(b, sheet, row, col, &text) {
                    if !o.ok {
                        return Ok(json!({ "ok": false, "style": o.style, "title": o.title, "message": o.message }));
                    }
                }
            }
            b.set_input(sheet, row, col, &text)?;
            let circ = b.circular_cells(200_000);
            Ok(json!({ "ok": true, "circular": circ.iter().take(5).map(|(s, r, c)| Rect::cell(*s, *r, *c).a1()).collect::<Vec<_>>() }))
        }
        Action::Clear { rect } => b.clear_contents(rect).and_then(|_| ok()),
        Action::Fill { source, to } => b.auto_fill(source, to).and_then(|_| ok()),
        Action::Undo => Ok(json!({ "ok": b.undo()? })),
        Action::Redo => Ok(json!({ "ok": b.redo()? })),
        Action::Copy { rect, cut } => Ok(json!({ "text": b.copy(rect, cut)? })),
        Action::Paste { rect, text } => b.paste(rect, &text).and_then(|_| ok()),
        Action::Style { rect, path, value } => b.set_style(rect, &path, &value).and_then(|_| ok()),
        Action::Border { rect, kind, style, color } => b.set_border(rect, &kind, &style, &color).and_then(|_| ok()),
        Action::Merge { rect } => b.merge(rect).and_then(|_| ok()),
        Action::Unmerge { rect } => b.unmerge(rect).and_then(|_| ok()),
        Action::Freeze { sheet, rows, cols } => b.freeze(sheet, rows, cols).and_then(|_| ok()),
        Action::ColWidth { sheet, col, col2, width } => b.set_col_width(sheet, col, col2, width).and_then(|_| ok()),
        Action::RowHeight { sheet, row, row2, height } => b.set_row_height(sheet, row, row2, height).and_then(|_| ok()),
        Action::InsertRows { sheet, row, count } => b.insert_rows(sheet, row, count).and_then(|_| ok()),
        Action::DeleteRows { sheet, row, count } => b.delete_rows(sheet, row, count).and_then(|_| ok()),
        Action::InsertCols { sheet, col, count } => b.insert_cols(sheet, col, count).and_then(|_| ok()),
        Action::DeleteCols { sheet, col, count } => b.delete_cols(sheet, col, count).and_then(|_| ok()),
        Action::DetectHeader { rect } => Ok(json!({ "header": data::detect_header(b, rect) })),
        Action::Sort { rect, keys, header } => data::sort_range(b, rect, &keys, header).and_then(|_| ok()),
        Action::Filter { filter } => data::apply_filter(b, filter).and_then(|_| ok()),
        Action::ClearFilter { sheet } => data::clear_filter(b, sheet).and_then(|_| ok()),
        Action::Distinct { rect, col } => v(&data::distinct_values(b, rect, col)),
        Action::SetValidation { validation } => data::set_validation(b, validation).and_then(|_| ok()),
        Action::RemoveValidation { sheet, rect } => data::remove_validation(b, sheet, rect).and_then(|_| ok()),
        Action::ValidationAt { sheet, row, col } => {
            let val = data::validation_at(b, sheet, row, col);
            let list = val.as_ref().map(|x| data::list_values(b, sheet, &x.rule)).unwrap_or_default();
            Ok(json!({ "validation": val, "list": list }))
        }
        Action::AddCf { sheet, range, rule } => b.add_conditional_format(sheet, &range, &rule).and_then(|_| ok()),
        Action::ListCf { sheet } => Ok(b.conditional_formats(sheet)),
        Action::DeleteCf { sheet, index } => b.delete_conditional_format(sheet, index).and_then(|_| ok()),
        Action::Find { options } => v(&data::find_all(b, &options)?),
        Action::ReplaceAll { options } => Ok(json!({ "count": data::replace_all(b, &options)? })),
        Action::AddSheet => b.add_sheet().and_then(|_| ok()),
        Action::RenameSheet { sheet, name } => b.rename_sheet(sheet, &name).and_then(|_| ok()),
        Action::DeleteSheet { sheet } => b.delete_sheet(sheet).and_then(|_| ok()),
        Action::DuplicateSheet { sheet } => b.duplicate_sheet(sheet).and_then(|_| ok()),
        Action::MoveSheet { sheet, to } => b.move_sheet(sheet, to).and_then(|_| ok()),
        Action::SheetColor { sheet, color } => b.set_sheet_color(sheet, &color).and_then(|_| ok()),
        Action::SheetHidden { sheet, hidden } => b.set_sheet_hidden(sheet, hidden).and_then(|_| ok()),
        Action::CycleRef { text, start, end } => {
            let (t, s, e) = b.cycle_reference(&text, start, end)?;
            Ok(json!({ "text": t, "start": s, "end": e }))
        }
        Action::Circular => Ok(json!(b.circular_cells(200_000).iter().map(|(s, r, c)| json!([s, Rect::cell(*s, *r, *c).a1()])).collect::<Vec<_>>())),
        Action::DefinedNames => Ok(json!(b.defined_names())),
        Action::Jump { sheet, row, col, dr, dc } => {
            let (r, c) = b.jump(sheet, row, col, dr, dc);
            Ok(json!({ "row": r, "col": c }))
        }
    }
}

mod erased {
    pub trait Ser {
        fn json(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Ser for T {
        fn json(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
        }
    }
}

#[tauri::command]
fn apply(st: State<AppState>, action: Action) -> CmdResult<Value> {
    let mut d = st.doc.lock().map_err(err)?;
    apply_action(&mut d.book, action)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocInfo {
    pub path: Option<String>,
    pub name: String,
    pub dirty: bool,
    pub report: FidelityReport,
    pub copy_name: Option<String>,
    pub lock: Option<LockStatus>,
    pub conflicts: Vec<String>,
    pub can_undo: bool,
    pub can_redo: bool,
}

fn doc_info(d: &Doc, lock: Option<LockStatus>) -> DocInfo {
    DocInfo {
        path: d.path.as_ref().map(|p| p.display().to_string()),
        name: d.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled.xlsx".into()),
        dirty: d.book.revision != d.saved_revision,
        report: d.report.clone(),
        copy_name: d.path.as_ref().filter(|_| d.report.save_as_copy).map(|p| fidelity::copy_name(p).display().to_string()),
        lock,
        conflicts: d.path.as_ref().map(|p| files::find_sync_conflicts(p).iter().map(|c| c.display().to_string()).collect()).unwrap_or_default(),
        can_undo: d.book.can_undo(),
        can_redo: d.book.can_redo(),
    }
}

#[tauri::command]
fn doc_info_cmd(st: State<AppState>) -> CmdResult<DocInfo> {
    Ok(doc_info(&*st.doc.lock().map_err(err)?, None))
}

fn replace_doc(st: &AppState, new: Doc) -> CmdResult<()> {
    let mut d = st.doc.lock().map_err(err)?;
    if let Some(p) = &d.path {
        files::release_lock(p);
    }
    Journal::new(&st.data_dir).clear(d.path.as_deref(), &st.session);
    *d = new;
    Ok(())
}

#[tauri::command]
fn new_book(st: State<AppState>) -> CmdResult<DocInfo> {
    replace_doc(&st, Doc::new(Book::new()))?;
    Ok(doc_info(&*st.doc.lock().map_err(err)?, None))
}

/// Open .xlsx/.xlsm. (CSV and TSV go through import_preview + import_csv.)
#[tauri::command]
fn open_path(st: State<AppState>, path: String) -> CmdResult<DocInfo> {
    let p = PathBuf::from(&path);
    let bytes = std::fs::read(&p).map_err(|e| format!("Could not read {path}: {e}"))?;
    let report = fidelity::scan(&bytes)?;
    let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Book").to_string();
    let book = Book::from_xlsx_bytes(&bytes, &name)?;
    finish_open(&st, book, p, report)
}

fn finish_open(st: &AppState, book: Book, p: PathBuf, report: FidelityReport) -> CmdResult<DocInfo> {
    let mut doc = Doc::new(book);
    doc.fingerprint = files::fingerprint(&p);
    doc.report = report;
    let lock = files::acquire_lock(&p).ok();
    doc.path = Some(p.clone());
    replace_doc(st, doc)?;
    let mut s = st.settings.lock().map_err(err)?;
    s.add_recent(&p.display().to_string());
    let _ = files::atomic_write(&st.settings_path, serde_json::to_string_pretty(&*s).map_err(err)?.as_bytes());
    Ok(doc_info(&*st.doc.lock().map_err(err)?, lock))
}

#[tauri::command]
fn import_preview(path: String, options: ImportOptions) -> CmdResult<csvio::Preview> {
    let bytes = std::fs::read(&path).map_err(err)?;
    csvio::preview(&bytes, &options, 30)
}

#[tauri::command]
fn import_csv(st: State<AppState>, path: String, options: ImportOptions) -> CmdResult<DocInfo> {
    let p = PathBuf::from(&path);
    let bytes = std::fs::read(&p).map_err(err)?;
    let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Sheet1").chars().take(31).collect::<String>();
    let (book, _) = csvio::import(&bytes, &options, &name)?;
    finish_open(&st, book, p, FidelityReport::default())
}

/// Save to a path. .csv/.tsv export the given sheet's values; anything else is .xlsx.
/// Refuses to overwrite an original that has parts TekSheet would drop (the UI offers Save As a copy).
#[tauri::command]
fn save_to(st: State<AppState>, path: String, sheet: u32) -> CmdResult<DocInfo> {
    let target = PathBuf::from(&path);
    let settings = st.settings.lock().map_err(err)?.clone();
    let mut d = st.doc.lock().map_err(err)?;
    let same = d.path.as_ref().is_some_and(|p| p == &target);
    if same && d.report.save_as_copy {
        return Err("This file has parts TekSheet can't keep. Use Save As a copy so the original stays whole.".into());
    }
    let kind = ext(&target);
    let bytes = match kind.as_str() {
        "csv" => csvio::export(&d.book, sheet, &ExportOptions { delimiter: ',', bom: true, crlf: true })?,
        "tsv" | "tab" => csvio::export(&d.book, sheet, &ExportOptions { delimiter: '\t', bom: true, crlf: true })?,
        _ => d.book.to_xlsx_bytes()?,
    };
    if same && settings.backup_on_first_save && !d.backed_up {
        files::make_backup(&target)?;
        d.backed_up = true;
    }
    files::atomic_write(&target, &bytes)?;
    let is_xlsx = !matches!(kind.as_str(), "csv" | "tsv" | "tab");
    if is_xlsx && settings.snapshots_enabled {
        let _ = SnapshotStore::new(&st.data_dir, settings.snapshot_retention).take(&target, &bytes, "save");
        d.last_snapshot = Instant::now();
    }
    Journal::new(&st.data_dir).clear(d.path.as_deref(), &st.session);
    if !same {
        if let Some(old) = &d.path {
            files::release_lock(old);
        }
        let _ = files::acquire_lock(&target);
        d.path = Some(target.clone());
        d.report = FidelityReport::default();
        d.backed_up = true;
    }
    d.fingerprint = files::fingerprint(&target);
    d.saved_revision = d.book.revision;
    drop(d);
    let mut s = st.settings.lock().map_err(err)?;
    s.add_recent(&path);
    let _ = files::atomic_write(&st.settings_path, serde_json::to_string_pretty(&*s).map_err(err)?.as_bytes());
    Ok(doc_info(&*st.doc.lock().map_err(err)?, None))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TickResult {
    changed_on_disk: bool,
    journaled: bool,
    snapshot: bool,
}

/// Called every 30 s by the UI: lock heartbeat, crash journal, timed snapshot, outside-change check.
#[tauri::command]
fn tick(st: State<AppState>) -> CmdResult<TickResult> {
    let settings = st.settings.lock().map_err(err)?.clone();
    let mut d = st.doc.lock().map_err(err)?;
    let mut res = TickResult { changed_on_disk: false, journaled: false, snapshot: false };
    if let Some(p) = d.path.clone() {
        let _ = files::heartbeat(&p);
        if let Some(fp) = &d.fingerprint {
            res.changed_on_disk = files::changed_on_disk(&p, fp);
        }
        let dirty = d.book.revision != d.saved_revision;
        let due = d.last_snapshot.elapsed().as_secs() >= settings.autosave_minutes.max(1) as u64 * 60;
        if dirty && due && settings.snapshots_enabled && ext(&p) != "csv" && ext(&p) != "tsv" {
            if let Ok(bytes) = d.book.to_xlsx_bytes() {
                res.snapshot = SnapshotStore::new(&st.data_dir, settings.snapshot_retention).take(&p, &bytes, "auto").is_ok();
            }
            d.last_snapshot = Instant::now();
        }
    }
    if d.book.revision != d.journal_revision && d.book.revision != d.saved_revision {
        res.journaled = Journal::new(&st.data_dir).write(d.path.as_deref(), &st.session, &d.book).is_ok();
        d.journal_revision = d.book.revision;
    }
    Ok(res)
}

/// "Keep mine": stop warning about this outside change.
#[tauri::command]
fn keep_mine(st: State<AppState>) -> CmdResult<()> {
    let mut d = st.doc.lock().map_err(err)?;
    d.fingerprint = d.path.as_ref().and_then(|p| files::fingerprint(p));
    Ok(())
}

#[tauri::command]
fn snapshots(st: State<AppState>) -> CmdResult<Vec<teksheet_core::snapshots::Snapshot>> {
    let d = st.doc.lock().map_err(err)?;
    let s = st.settings.lock().map_err(err)?;
    Ok(d.path.as_ref().map(|p| SnapshotStore::new(&st.data_dir, s.snapshot_retention).list(p)).unwrap_or_default())
}

/// Open an old version as a new untitled workbook (the original file is not touched).
#[tauri::command]
fn snapshot_open(st: State<AppState>, file: String) -> CmdResult<DocInfo> {
    let bytes = SnapshotStore::new(&st.data_dir, 50).read(Path::new(&file))?;
    replace_doc(&st, Doc::new(Book::from_xlsx_bytes(&bytes, "snapshot")?))?;
    Ok(doc_info(&*st.doc.lock().map_err(err)?, None))
}

#[tauri::command]
fn snapshot_restore(st: State<AppState>, file: String, when: String) -> CmdResult<String> {
    let d = st.doc.lock().map_err(err)?;
    let doc = d.path.clone().ok_or("Save the workbook first.")?;
    let dest = teksheet_core::snapshots::restored_name(&doc, &when);
    SnapshotStore::new(&st.data_dir, 50).restore_as_copy(Path::new(&file), &dest)?;
    Ok(dest.display().to_string())
}

#[tauri::command]
fn recovery_list(st: State<AppState>) -> Vec<teksheet_core::snapshots::RecoveryEntry> {
    Journal::new(&st.data_dir).entries().into_iter().filter(|e| !e.id.ends_with(&st.session)).collect()
}

#[tauri::command]
fn recover(st: State<AppState>, id: String) -> CmdResult<DocInfo> {
    let j = Journal::new(&st.data_dir);
    let book = j.recover(&id)?;
    j.discard(&id);
    let mut doc = Doc::new(book);
    doc.saved_revision = u64::MAX;
    replace_doc(&st, doc)?;
    Ok(doc_info(&*st.doc.lock().map_err(err)?, None))
}

#[tauri::command]
fn discard_recovery(st: State<AppState>, id: String) {
    Journal::new(&st.data_dir).discard(&id);
}

#[tauri::command]
fn get_settings(st: State<AppState>) -> CmdResult<Settings> {
    Ok(st.settings.lock().map_err(err)?.clone())
}

#[tauri::command]
fn set_settings(st: State<AppState>, settings: Settings) -> CmdResult<()> {
    files::atomic_write(&st.settings_path, serde_json::to_string_pretty(&settings).map_err(err)?.as_bytes())?;
    *st.settings.lock().map_err(err)? = settings;
    Ok(())
}

#[tauri::command]
fn app_info() -> Value {
    json!({ "version": teksheet_core::VERSION, "repo": teksheet_core::REPO, "platform": std::env::consts::OS, "functions": teksheet_core::functions::catalog().len() })
}

#[tauri::command]
fn close_doc(st: State<AppState>) -> CmdResult<()> {
    let d = st.doc.lock().map_err(err)?;
    if let Some(p) = &d.path {
        files::release_lock(p);
    }
    if d.book.revision == d.saved_revision {
        Journal::new(&st.data_dir).clear(d.path.as_deref(), &st.session);
    }
    Ok(())
}

/// Windows 11 paints a 1px border around frameless windows in the system accent colour
/// (green on some PCs). Paint it a warm Ember brown instead. Windows 10 ignores this; there
/// "shadow": false already removes the accent border.
#[cfg(target_os = "windows")]
fn ember_border(win: &tauri::WebviewWindow) {
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR};
    // COLORREF is 0x00BBGGRR: this is #3D2418, a dark Ember brown.
    const EMBER_BORDER: u32 = 0x0018_243D;
    if let Ok(h) = win.hwnd() {
        unsafe {
            DwmSetWindowAttribute(h.0 as _, DWMWA_BORDER_COLOR as _, &EMBER_BORDER as *const u32 as _, 4);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn ember_border(_win: &tauri::WebviewWindow) {}

fn session_id() -> String {
    format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app: &AppHandle, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("TekSheet"));
            std::fs::create_dir_all(&data_dir).ok();
            let settings_path = data_dir.join("settings.json");
            let settings = Settings::load(&settings_path);
            app.manage(AppState { doc: Mutex::new(Doc::new(Book::new())), settings: Mutex::new(settings), settings_path, data_dir, session: session_id() });
            if let Some(w) = app.get_webview_window("main") {
                ember_border(&w);
            }
            Ok(())
        })
        .on_window_event(|win, ev| {
            if let tauri::WindowEvent::Destroyed = ev {
                if let Some(st) = win.app_handle().try_state::<AppState>() {
                    let _ = close_doc(st);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![apply, doc_info_cmd, new_book, open_path, import_preview, import_csv, save_to, tick, keep_mine, snapshots, snapshot_open, snapshot_restore, recovery_list, recover, discard_recovery, get_settings, set_settings, app_info, close_doc])
        .run(tauri::generate_context!())
        .expect("error while running TekSheet");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(b: &mut Book, j: Value) -> Value {
        apply_action(b, serde_json::from_value(j).unwrap()).unwrap()
    }

    #[test]
    fn actions_from_the_ui_drive_the_engine() {
        let mut b = Book::new();
        act(&mut b, json!({"op": "setInput", "sheet": 0, "row": 1, "col": 1, "text": "2"}));
        act(&mut b, json!({"op": "setInput", "sheet": 0, "row": 2, "col": 1, "text": "=A1*21"}));
        let vp = act(&mut b, json!({"op": "viewport", "rect": {"sheet": 0, "row": 1, "col": 1, "row2": 5, "col2": 5}}));
        assert_eq!(vp["cells"][1]["v"], "42");
        act(&mut b, json!({"op": "style", "rect": {"sheet": 0, "row": 1, "col": 1, "row2": 1, "col2": 1}, "path": "font.b", "value": "true"}));
        assert_eq!(act(&mut b, json!({"op": "content", "sheet": 0, "row": 2, "col": 1}))["content"], "=A1*21");
        act(&mut b, json!({"op": "undo"}));
        let st = act(&mut b, json!({"op": "stats", "rect": {"sheet": 0, "row": 1, "col": 1, "row2": 9, "col2": 1}}));
        assert_eq!(st["sum"], 44.0);
    }

    #[test]
    fn online_formulas_and_validation_are_refused_with_a_message() {
        let mut b = Book::new();
        let r = act(&mut b, json!({"op": "setInput", "sheet": 0, "row": 1, "col": 1, "text": "=WEBSERVICE(\"https://x\")"}));
        assert_eq!(r["ok"], false);
        act(&mut b, json!({"op": "setValidation", "validation": {"range": {"sheet": 0, "row": 2, "col": 1, "row2": 2, "col2": 1}, "rule": {"type": "list", "values": ["Yes", "No"], "source": null}, "allow_blank": true, "error_style": "stop"}}));
        let r = act(&mut b, json!({"op": "setInput", "sheet": 0, "row": 2, "col": 1, "text": "Maybe"}));
        assert_eq!(r["ok"], false);
        assert_eq!(b.formatted(0, 2, 1), "");
        let r = act(&mut b, json!({"op": "validationAt", "sheet": 0, "row": 2, "col": 1}));
        assert_eq!(r["list"], json!(["Yes", "No"]));
    }

    #[test]
    fn sort_filter_find_and_sheets_via_actions() {
        let mut b = Book::new();
        for (i, t) in ["N", "3", "1", "2"].iter().enumerate() {
            act(&mut b, json!({"op": "setInput", "sheet": 0, "row": i + 1, "col": 1, "text": t}));
        }
        let rect = json!({"sheet": 0, "row": 1, "col": 1, "row2": 4, "col2": 1});
        assert_eq!(act(&mut b, json!({"op": "detectHeader", "rect": rect}))["header"], true);
        act(&mut b, json!({"op": "sort", "rect": rect, "keys": [{"col": 1, "ascending": true}], "header": true}));
        assert_eq!(b.formatted(0, 2, 1), "1");
        act(&mut b, json!({"op": "filter", "filter": {"range": rect, "columns": {"1": {"type": "condition", "op": "gt", "value": "1"}}}}));
        assert!(b.row_hidden(0, 2));
        let found = act(&mut b, json!({"op": "find", "options": {"query": "3"}}));
        assert_eq!(found.as_array().unwrap().len(), 1);
        act(&mut b, json!({"op": "addSheet"}));
        act(&mut b, json!({"op": "renameSheet", "sheet": 1, "name": "Notes"}));
        assert_eq!(act(&mut b, json!({"op": "sheets"}))[1]["name"], "Notes");
    }

    #[test]
    fn settings_default_to_ember_and_update_check_off() {
        let s = Settings::default();
        assert_eq!(s.theme, "ember");
        assert!(!s.update_check);
        let partial: Settings = serde_json::from_str(r#"{"theme":"jungle"}"#).unwrap();
        assert_eq!((partial.theme.as_str(), partial.update_check, partial.snapshot_retention), ("jungle", false, 50));
    }

    #[test]
    fn diagnose_passes_with_the_real_config() {
        let r = diagnose();
        println!("{}", r.to_text());
        assert!(r.ok);
        assert!(LINKED_CRATES.lines().count() > 50, "linked crate list is empty");
    }
    /// The shapes the React side (src/App.tsx and the browser demo in src/lib/api.ts) reads.
    /// If one changes here, the matching code there must change too.
    #[test]
    fn response_shapes_match_the_frontend() {
        let mut b = Book::new();
        act(&mut b, json!({"op": "setInput", "sheet": 0, "row": 1, "col": 1, "text": "Crop"}));
        act(&mut b, json!({"op": "setInput", "sheet": 0, "row": 2, "col": 1, "text": "Beans"}));
        act(&mut b, json!({"op": "setInput", "sheet": 0, "row": 3, "col": 1, "text": "Kale"}));
        let c = act(&mut b, json!({"op": "content", "sheet": 0, "row": 1, "col": 1}));
        assert_eq!(c["content"], "Crop");
        assert!(c["style"]["borders"].is_array() && c["style"]["b"].is_boolean());
        let cp = act(&mut b, json!({"op": "copy", "rect": {"sheet": 0, "row": 1, "col": 1, "row2": 2, "col2": 1}, "cut": false}));
        assert_eq!(cp["text"].as_str().unwrap().trim_end(), "Crop
Beans");
        let h = act(&mut b, json!({"op": "detectHeader", "rect": {"sheet": 0, "row": 1, "col": 1, "row2": 3, "col2": 1}}));
        assert!(h["header"].is_boolean());
        act(&mut b, json!({"op": "setValidation", "validation": {"range": {"sheet": 0, "row": 2, "col": 2, "row2": 9, "col2": 2}, "rule": {"type": "list", "values": [], "source": "$A$2:$A$3"}}}));
        let v = act(&mut b, json!({"op": "validationAt", "sheet": 0, "row": 4, "col": 2}));
        assert_eq!(v["validation"]["rule"]["type"], "list");
        assert_eq!(v["list"], json!(["Beans", "Kale"]), "list choices from a range are resolved for the dropdown");
        let j = act(&mut b, json!({"op": "jump", "sheet": 0, "row": 1, "col": 1, "dr": 1, "dc": 0}));
        assert_eq!((j["row"].as_i64(), j["col"].as_i64()), (Some(3), Some(1)));
        let sh = act(&mut b, json!({"op": "sheets"}));
        for k in ["index", "id", "name", "hidden", "color", "frozen_rows", "frozen_cols", "max_row", "max_col"] {
            assert!(sh[0].get(k).is_some(), "sheet info has {k}");
        }
        let vp = act(&mut b, json!({"op": "viewport", "rect": {"sheet": 0, "row": 1, "col": 1, "row2": 5, "col2": 5}}));
        assert!(vp["cells"].is_array() && vp["styles"].is_array() && vp["merges"].is_array());
        let st = act(&mut b, json!({"op": "stats", "rect": {"sheet": 0, "row": 1, "col": 1, "row2": 3, "col2": 1}}));
        assert_eq!(st["count"], 3);
        let f = act(&mut b, json!({"op": "find", "options": {"query": "a", "replacement": "", "caseSensitive": false, "wholeCell": false, "regex": false, "inFormulas": false, "sheet": null}}));
        assert!(f.as_array().is_some_and(|a| a.iter().all(|x| x.get("row").is_some() && x.get("text").is_some())));
        let r = act(&mut b, json!({"op": "replaceAll", "options": {"query": "Kale", "replacement": "Kohl", "caseSensitive": true, "wholeCell": true, "regex": false, "inFormulas": false, "sheet": 0}}));
        assert_eq!(r["count"], 1);
    }

}
