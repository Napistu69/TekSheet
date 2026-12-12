//! Phase 0 fidelity gate, step 2: open every corpus file, scan it, save it with TekSheet, open the
//! saved copy and compare everything we can see. Prints one JSON line per file.
//!   cargo run --release -p teksheet-core --example fidelity_gate -- CORPUS_DIR OUT_DIR
use std::collections::BTreeMap;

use teksheet_core::engine::{Book, Rect};
use teksheet_core::{data, fidelity};

fn snapshot(b: &Book) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for s in b.sheets() {
        let i = s.index;
        m.insert(format!("{}!props", s.name), format!("hidden={} color={} frozen={}x{}", s.hidden, s.color.to_lowercase(), s.frozen_rows, s.frozen_cols));
        let l = b.layout(i).unwrap();
        m.insert(format!("{}!cols", s.name), format!("{:?}", l.cols.iter().map(|(c, w)| (*c, w.round() as i64)).collect::<Vec<_>>()));
        m.insert(format!("{}!rows", s.name), format!("{:?}", l.rows.iter().map(|(r, h)| (*r, h.round() as i64)).collect::<Vec<_>>()));
        let vp = b.viewport(Rect { sheet: i, row: 1, col: 1, row2: s.max_row.max(1), col2: s.max_col.max(1) });
        m.insert(format!("{}!merges", s.name), format!("{:?}", vp.merges.iter().map(|x| (x.row, x.col, x.row2, x.col2)).collect::<Vec<_>>()));
        m.insert(format!("{}!cf", s.name), b.conditional_formats(i).as_array().map(|a| a.len()).unwrap_or(0).to_string());
        m.insert(format!("{}!dv", s.name), format!("{:?}", data::validations_for(b, i).iter().map(|v| (v.range.a1(), format!("{:?}", v.rule))).collect::<Vec<_>>()));
        m.insert(format!("{}!filter", s.name), format!("{:?}", b.sheet_id(i).and_then(|id| b.extras.sheets.get(&id)).and_then(|e| e.filter.as_ref()).map(|f| f.range.a1())));
        for c in vp.cells {
            let st = &vp.styles[c.s];
            m.insert(format!("{}!{}", s.name, Rect::cell(i, c.r, c.c).a1()), format!("{} | {} | {:?}", b.content(i, c.r, c.c), c.v, st));
        }
    }
    for (n, scope, f) in b.defined_names() {
        m.insert(format!("name:{n}:{scope:?}"), f);
    }
    m
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (dir, out) = (std::path::PathBuf::from(&a[1]), std::path::PathBuf::from(&a[2]));
    std::fs::create_dir_all(&out).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "xlsx" || x == "xlsm")).collect();
    files.sort();
    let mut total_diffs = 0;
    for p in files {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        let bytes = std::fs::read(&p).unwrap();
        let scan = fidelity::scan(&bytes).unwrap();
        let (status, diffs, cells, detail) = match Book::from_xlsx_bytes(&bytes, &name) {
            Err(e) => ("open-failed", 0, 0, e),
            Ok(b) => {
                let s1 = snapshot(&b);
                let saved = b.to_xlsx_bytes().unwrap();
                let out_name = p.with_extension("xlsx").file_name().unwrap().to_string_lossy().to_string();
                std::fs::write(out.join(&out_name), &saved).unwrap();
                let b2 = Book::from_xlsx_bytes(&saved, &name).unwrap();
                let s2 = snapshot(&b2);
                let mut d = vec![];
                for k in s1.keys().chain(s2.keys()).collect::<std::collections::BTreeSet<_>>() {
                    if s1.get(k) != s2.get(k) {
                        d.push(format!("{k}: {:?} -> {:?}", s1.get(k), s2.get(k)));
                    }
                }
                let cells = s1.keys().filter(|k| !k.ends_with("props") && !k.contains("!cols") && !k.contains("!rows") && !k.contains("!merges") && !k.contains("!cf") && !k.contains("!dv") && !k.contains("!filter") && !k.starts_with("name:")).count();
                total_diffs += d.len();
                ("ok", d.len(), cells, d.join(" ; "))
            }
        };
        println!("{}", serde_json::json!({"file": name, "status": status, "cells": cells, "roundtrip_diffs": diffs, "detail": detail, "banner": scan.banner, "save_as_copy": scan.save_as_copy, "found": scan.found.iter().map(|f| f.kind).collect::<Vec<_>>()}));
    }
    eprintln!("total round-trip differences: {total_diffs}");
}
