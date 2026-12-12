//! "TekSheet --diagnose": a headless self-test anyone can run. It exercises the engine, the
//! .xlsx round-trip, the fidelity scanner, CSV/TSV, atomic saves, locks, snapshots and the
//! crash journal in a temp folder, and checks the app has no telemetry or remote content.
use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::time::Instant;

use crate::data::{self, AutoFilter, ColumnFilter, Rule, SortKey, Validation};
use crate::engine::{Book, Rect};

pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

pub struct Report {
    pub ok: bool,
    pub checks: Vec<Check>,
}

impl Report {
    pub fn to_text(&self) -> String {
        let mut s = format!("TekSheet {} self-test\n", crate::VERSION);
        for c in &self.checks {
            s.push_str(&format!("[{}] {:<28} {}\n", if c.ok { " OK " } else { "FAIL" }, c.name, c.detail));
        }
        let passed = self.checks.iter().filter(|c| c.ok).count();
        s.push_str(&format!("\n{passed}/{} checks passed. RESULT: {}\n", self.checks.len(), if self.ok { "PASS" } else { "FAIL" }));
        s
    }
}

/// Add parts to a zip (used to build test files with charts, macros and so on).
pub fn add_parts(xlsx: &[u8], parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zin = zip::ZipArchive::new(Cursor::new(xlsx)).expect("zip");
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default();
    for i in 0..zin.len() {
        let mut f = zin.by_index(i).unwrap();
        let name = f.name().map(|n| n.to_string()).unwrap_or_default();
        let mut b = vec![];
        f.read_to_end(&mut b).unwrap();
        out.start_file(name, o).unwrap();
        out.write_all(&b).unwrap();
    }
    for (n, b) in parts {
        out.start_file(*n, o).unwrap();
        out.write_all(b).unwrap();
    }
    out.finish().unwrap().into_inner()
}

fn check<F: FnOnce() -> Result<String, String>>(checks: &mut Vec<Check>, name: &'static str, f: F) {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err("crashed".into()));
    match r {
        Ok(d) => checks.push(Check { name, ok: true, detail: d }),
        Err(e) => checks.push(Check { name, ok: false, detail: e }),
    }
}

fn expect(cond: bool, what: &str) -> Result<(), String> {
    if cond { Ok(()) } else { Err(what.to_string()) }
}

/// Formulas, spills, errors and circular references.
pub fn engine_check() -> Result<String, String> {
    let mut b = Book::new();
    let rows = [("Apple", "Fruit", "3"), ("Kale", "Veg", "5"), ("Pear", "Fruit", "4"), ("Leek", "Veg", "2")];
    let mut edits = vec![];
    for (i, (n, c, q)) in rows.iter().enumerate() {
        let r = i as i32 + 1;
        edits.push((0, r, 1, n.to_string()));
        edits.push((0, r, 2, c.to_string()));
        edits.push((0, r, 3, q.to_string()));
    }
    b.set_inputs(&edits)?;
    let cases = [
        ("=SUM(C1:C4)", "14"),
        ("=SUMIFS(C1:C4,B1:B4,\"Fruit\")", "7"),
        ("=XLOOKUP(\"Pear\",A1:A4,C1:C4)", "4"),
        ("=INDEX(C1:C4,MATCH(\"Kale\",A1:A4,0))", "5"),
        ("=IFERROR(1/0,\"none\")", "none"),
        ("=COUNTIFS(B1:B4,\"Veg\",C1:C4,\">2\")", "1"),
        ("=TEXTJOIN(\"-\",TRUE,A1:A2)", "Apple-Kale"),
        ("=LET(x,2,x*21)", "42"),
        ("=1/0", "#DIV/0!"),
        ("=NOSUCHFN(1)", "#NAME?"),
    ];
    for (i, (f, want)) in cases.iter().enumerate() {
        let r = 10 + i as i32;
        b.set_input(0, r, 5, f)?;
        let got = b.formatted(0, r, 5);
        expect(got == *want, &format!("{f} gave {got}, expected {want}"))?;
    }
    b.set_input(0, 30, 1, "=SEQUENCE(3)")?;
    expect(b.formatted(0, 32, 1) == "3", "SEQUENCE(3) did not spill to A32")?;
    b.set_input(0, 40, 1, "=B40+1")?;
    b.set_input(0, 40, 2, "=A40+1")?;
    let circ = b.circular_cells(100_000);
    expect(!circ.is_empty(), "circular reference A40<->B40 not detected")?;
    expect(Book::names_online_function("=WEBSERVICE(\"http://x\")") == Some("WEBSERVICE"), "WEBSERVICE not refused")?;
    let n = crate::functions::catalog().len();
    expect(n >= 490, &format!("only {n} functions in the catalog"))?;
    Ok(format!("{} formulas right, spill + #CIRC! detected, {n} functions", cases.len()))
}

pub fn xlsx_roundtrip_check() -> Result<String, String> {
    let mut b = Book::new();
    b.set_inputs(&[
        (0, 1, 1, "Item".into()),
        (0, 1, 2, "Qty".into()),
        (0, 2, 1, "Seed".into()),
        (0, 2, 2, "12".into()),
        (0, 3, 1, "Tool".into()),
        (0, 3, 2, "3".into()),
        (0, 4, 2, "=SUM(B2:B3)".into()),
        (0, 5, 1, "'007".into()),
    ])?;
    b.set_style(Rect::cell(0, 1, 1), "font.b", "true")?;
    b.set_style(Rect::cell(0, 2, 2), "num_fmt", "#,##0.00")?;
    b.set_col_width(0, 1, 1, 160.0)?;
    b.merge(Rect { sheet: 0, row: 7, col: 1, row2: 7, col2: 3 })?;
    b.freeze(0, 1, 0)?;
    b.add_sheet()?;
    data::set_validation(&mut b, Validation { range: Rect { sheet: 0, row: 2, col: 1, row2: 3, col2: 1 }, rule: Rule::List { values: vec!["Seed".into(), "Tool".into()], source: None }, allow_blank: true, input_title: String::new(), input_message: "Pick one".into(), error_title: String::new(), error_message: String::new(), error_style: "stop".into() })?;
    data::apply_filter(&mut b, AutoFilter { range: Rect { sheet: 0, row: 1, col: 1, row2: 3, col2: 2 }, columns: Default::default() })?;
    let bytes = b.to_xlsx_bytes()?;
    let b2 = Book::from_xlsx_bytes(&bytes, "t")?;
    expect(b2.content(0, 4, 2) == "=SUM(B2:B3)", "formula lost")?;
    expect(b2.formatted(0, 4, 2) == "15", "value lost")?;
    expect(b2.formatted(0, 2, 2) == "12.00", &format!("number format lost: {}", b2.formatted(0, 2, 2)))?;
    expect(b2.formatted(0, 5, 1) == "007", "leading-zero text lost")?;
    expect(b2.cell_style(0, 1, 1).b, "bold lost")?;
    expect((b2.col_width(0, 1) - 160.0).abs() < 1.0, &format!("column width lost: {}", b2.col_width(0, 1)))?;
    expect(b2.viewport(Rect { sheet: 0, row: 7, col: 1, row2: 7, col2: 3 }).merges.len() == 1, "merge lost")?;
    expect(b2.sheets()[0].frozen_rows == 1, "freeze lost")?;
    expect(b2.sheets().len() == 2, "sheet lost")?;
    expect(data::validations_for(&b2, 0).len() == 1, "validation lost")?;
    let id = b2.sheet_id(0).unwrap();
    expect(b2.extras.sheets.get(&id).and_then(|e| e.filter.as_ref()).is_some(), "auto-filter lost")?;
    Ok(format!("formulas, styles, number format, width, merge, freeze, validation, filter kept ({} bytes)", bytes.len()))
}

pub fn fidelity_check() -> Result<String, String> {
    let clean = Book::new().to_xlsx_bytes()?;
    let r0 = crate::fidelity::scan(&clean)?;
    expect(!r0.save_as_copy, "clean file flagged")?;
    let risky = add_parts(&clean, &[("xl/charts/chart1.xml", b"<c:chartSpace/>"), ("xl/charts/chart2.xml", b"<c:chartSpace/>"), ("xl/pivotTables/pivotTable1.xml", b"<pivotTableDefinition/>"), ("xl/vbaProject.bin", b"\xd0\xcf\x11\xe0"), ("xl/externalLinks/externalLink1.xml", b"<externalLink/>")]);
    let r = crate::fidelity::scan(&risky)?;
    expect(r.save_as_copy, "risky file not flagged")?;
    expect(r.macro_enabled, "VBA not noticed")?;
    expect(r.banner.contains("2 charts") && r.banner.contains("1 pivot table"), &format!("banner wrong: {}", r.banner))?;
    // The engine must still open it (macros are never run, just ignored).
    Book::from_xlsx_bytes(&risky, "risky")?;
    Ok(r.banner)
}

pub fn csv_check() -> Result<String, String> {
    use crate::csvio::*;
    let src = "id;name;zip\n001;Ana;02134\n002;Bo, Jr.;10001\n";
    let (b, p) = import(src.as_bytes(), &ImportOptions::default(), "data")?;
    expect(p.delimiter == ";", "semicolon not detected")?;
    expect(b.formatted(0, 2, 1) == "001" && b.kind(0, 2, 1) == 2, "leading zeros lost")?;
    expect(b.formatted(0, 3, 2) == "Bo, Jr.", "quoted comma lost")?;
    let mut u16 = vec![0xFF, 0xFE];
    for ch in "a\tb\n1\tü\n".encode_utf16() {
        u16.extend_from_slice(&ch.to_le_bytes());
    }
    let (b2, p2) = import(&u16, &ImportOptions::default(), "t")?;
    expect(p2.encoding == "UTF-16LE" && p2.delimiter == "\\t", "UTF-16 TSV not detected")?;
    expect(b2.formatted(0, 2, 2) == "ü", "UTF-16 text wrong")?;
    let latin = b"name,city\nJos\xe9,Montr\xe9al\n";
    let (b3, _) = import(latin, &ImportOptions::default(), "t")?;
    expect(b3.formatted(0, 2, 2) == "Montréal", &format!("legacy codepage wrong: {}", b3.formatted(0, 2, 2)))?;
    let out = export(&b, 0, &ExportOptions { delimiter: ',', bom: false, crlf: false })?;
    let text = String::from_utf8(out).map_err(|e| e.to_string())?;
    expect(text.contains("\"Bo, Jr.\"") && text.contains("001"), &format!("export wrong: {text}"))?;
    Ok("delimiter, UTF-8/UTF-16/Windows-1252, leading zeros, quoting".into())
}

pub fn files_check(dir: &Path) -> Result<String, String> {
    use crate::files::*;
    let p = dir.join("Budget.xlsx");
    atomic_write(&p, b"one")?;
    atomic_write(&p, b"two")?;
    expect(std::fs::read(&p).map_err(|e| e.to_string())? == b"two", "atomic write")?;
    let leftovers = std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tektmp")).count();
    expect(leftovers == 0, "temp file left behind")?;
    make_backup(&p)?;
    expect(bak_path(&p).exists(), "no .bak")?;
    expect(acquire_lock(&p)? == LockStatus::Acquired, "lock")?;
    expect(lock_path(&p).exists(), "no lock file")?;
    let stale = LockInfo { app: "TekSheet".into(), pid: 999_999, host: "elsewhere".into(), user: "x".into(), started: 1, heartbeat: 1 };
    std::fs::write(lock_path(&p), serde_json::to_string(&stale).unwrap()).map_err(|e| e.to_string())?;
    expect(matches!(acquire_lock(&p)?, LockStatus::TookOverStale { .. }), "stale lock not taken over")?;
    release_lock(&p);
    expect(!lock_path(&p).exists(), "lock not released")?;
    let fp = fingerprint(&p).ok_or("fingerprint")?;
    std::thread::sleep(std::time::Duration::from_millis(15));
    std::fs::write(&p, b"changed elsewhere!").map_err(|e| e.to_string())?;
    expect(changed_on_disk(&p, &fp), "outside change not noticed")?;
    Ok("atomic write, .bak, lock + stale lock, outside-change notice".into())
}

pub fn snapshot_check(dir: &Path) -> Result<String, String> {
    use crate::snapshots::*;
    let store = SnapshotStore::new(dir, 3);
    let doc = dir.join("Plan.xlsx");
    let mut b = Book::new();
    for i in 0..5 {
        b.set_input(0, 1, 1, &i.to_string())?;
        store.take(&doc, &b.to_xlsx_bytes()?, "save")?;
    }
    let list = store.list(&doc);
    expect(list.len() == 3, &format!("retention kept {}", list.len()))?;
    let dest = dir.join("Plan (restored).xlsx");
    store.restore_as_copy(&list[0].file, &dest)?;
    let rb = Book::from_xlsx_bytes(&std::fs::read(&dest).map_err(|e| e.to_string())?, "r")?;
    expect(rb.formatted(0, 1, 1) == "4", "restored wrong version")?;
    let j = Journal::new(dir);
    b.set_input(0, 2, 2, "unsaved work")?;
    let id = j.write(Some(&doc), "s1", &b)?;
    expect(j.entries().len() == 1, "journal entry missing")?;
    let rec = j.recover(&id)?;
    expect(rec.formatted(0, 2, 2) == "unsaved work", "journal recovery wrong")?;
    j.clear(Some(&doc), "s1");
    expect(j.entries().is_empty(), "journal not cleared")?;
    Ok("snapshots (retention 3 of 5), restore-as-copy, crash journal".into())
}

/// No remote scripts/fonts/frames, and the only allowed outside address is the opt-in update check.
pub fn csp_check(tauri_conf: &str, linked_crates: &str) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_str(tauri_conf).map_err(|e| e.to_string())?;
    let csp = v["app"]["security"]["csp"].as_str().ok_or("no CSP set")?;
    for directive in csp.split(';') {
        let d = directive.trim();
        let mut parts = d.split_whitespace();
        let name = parts.next().unwrap_or_default();
        for src in parts {
            let remote = src.starts_with("https:") || src.starts_with("http:") || src == "*" || src.starts_with("wss:");
            let local = src == "http://ipc.localhost" || src == "http://asset.localhost";
            if remote && !local {
                expect(name == "connect-src" && src == "https://api.github.com", &format!("remote source in CSP: {name} {src}"))?;
            }
        }
    }
    for must in ["default-src 'self'", "script-src 'self'", "object-src 'none'", "frame-src 'none'"] {
        expect(csp.contains(must), &format!("CSP missing {must}"))?;
    }
    let banned = ["sentry", "reqwest", "hyper", "ureq", "posthog", "segment", "opentelemetry", "rust-analytics", "tauri-plugin-updater"];
    let crates: Vec<&str> = linked_crates.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if !crates.is_empty() {
        for c in &crates {
            expect(!banned.iter().any(|b| c == b || c.starts_with(&format!("{b}-"))), &format!("network/telemetry crate linked: {c}"))?;
        }
    }
    Ok(format!("strict CSP, {} linked crates, no network/telemetry crate", crates.len()))
}

pub fn perf_check() -> Result<String, String> {
    let mut b = Book::new();
    let mut edits = Vec::with_capacity(20_000);
    for r in 1..=2000 {
        for c in 1..=10 {
            edits.push((0, r, c, ((r * c) % 97).to_string()));
        }
    }
    let t = Instant::now();
    b.set_inputs(&edits)?;
    let fill = t.elapsed();
    let t = Instant::now();
    b.set_input(0, 1, 12, "=SUM(A1:J2000)")?;
    let edit = t.elapsed();
    let t = Instant::now();
    let vp = b.viewport(Rect { sheet: 0, row: 1, col: 1, row2: 60, col2: 30 });
    let view = t.elapsed();
    expect(!vp.cells.is_empty(), "viewport empty")?;
    Ok(format!("20k cells in {} ms, edit+recalc {} ms, 60x30 viewport {} ms", fill.as_millis(), edit.as_millis(), view.as_millis()))
}

pub fn sort_filter_check() -> Result<String, String> {
    let mut b = Book::new();
    b.set_inputs(&[(0, 1, 1, "Name".into()), (0, 1, 2, "Score".into()), (0, 2, 1, "Cy".into()), (0, 2, 2, "2".into()), (0, 3, 1, "Al".into()), (0, 3, 2, "9".into()), (0, 4, 1, "Bo".into()), (0, 4, 2, "2".into())])?;
    let r = Rect { sheet: 0, row: 1, col: 1, row2: 4, col2: 2 };
    expect(data::detect_header(&b, r), "header not detected")?;
    data::sort_range(&mut b, r, &[SortKey { col: 2, ascending: true }], true)?;
    let names: Vec<String> = (2..=4).map(|row| b.formatted(0, row, 1)).collect();
    expect(names == ["Cy", "Bo", "Al"], &format!("stable sort wrong: {names:?}"))?;
    b.undo()?;
    expect(b.formatted(0, 2, 1) == "Cy" && b.formatted(0, 3, 1) == "Al", "sort undo is not one step")?;
    let mut cols = std::collections::BTreeMap::new();
    cols.insert(2, ColumnFilter::Condition { op: "gt".into(), value: "5".into() });
    data::apply_filter(&mut b, AutoFilter { range: r, columns: cols })?;
    expect(b.row_hidden(0, 2) && !b.row_hidden(0, 3) && b.row_hidden(0, 4), "filter rows wrong")?;
    data::set_validation(&mut b, Validation { range: Rect::cell(0, 6, 1), rule: Rule::Whole { op: "between".into(), a: "1".into(), b: Some("10".into()) }, allow_blank: true, input_title: String::new(), input_message: String::new(), error_title: String::new(), error_message: String::new(), error_style: "stop".into() })?;
    let bad = data::check_input(&mut b, 0, 6, 1, "11").ok_or("no rule")?;
    let good = data::check_input(&mut b, 0, 6, 1, "7").ok_or("no rule")?;
    expect(!bad.ok && good.ok, "validation wrong")?;
    Ok("stable multi-key sort, one-step undo, filter, validation".into())
}

pub fn run(linked_crates: &str, tauri_conf: &str) -> Report {
    let dir = std::env::temp_dir().join(format!("teksheet-diagnose-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let mut checks = vec![];
    check(&mut checks, "IronCalc formulas", engine_check);
    check(&mut checks, ".xlsx round-trip", xlsx_roundtrip_check);
    check(&mut checks, "Fidelity scanner", fidelity_check);
    check(&mut checks, "CSV / TSV", csv_check);
    check(&mut checks, "Sort, filter, validation", sort_filter_check);
    check(&mut checks, "Atomic save and locks", || files_check(&dir));
    check(&mut checks, "Snapshots and recovery", || snapshot_check(&dir));
    check(&mut checks, "Zero telemetry / CSP", || csp_check(tauri_conf, linked_crates));
    check(&mut checks, "Speed", perf_check);
    let _ = std::fs::remove_dir_all(&dir);
    Report { ok: checks.iter().all(|c| c.ok), checks }
}
