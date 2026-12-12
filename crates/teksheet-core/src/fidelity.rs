//! Looks inside an .xlsx package (it is a zip) for parts TekSheet v0.1 cannot keep.
//! If any are found the app shows a one-line banner and makes "Save As a copy" the default,
//! so the original file is never silently degraded. Nothing here runs macros: VBA is only counted.
use std::io::{Cursor, Read};

use serde::Serialize;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Found {
    /// Stable key: charts, pivotTables, drawings, images, vba, externalLinks, slicers, timelines,
    /// formControls, activeX, sparklines, dataModel, tables, comments, queries
    pub kind: &'static str,
    pub count: usize,
    /// Plain words for the banner, e.g. "3 charts".
    pub label: String,
}

#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct FidelityReport {
    pub found: Vec<Found>,
    /// One line for the banner, empty when nothing is at risk.
    pub banner: String,
    /// When true the app defaults Save to "Save As a copy".
    pub save_as_copy: bool,
    pub macro_enabled: bool,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Scan the zip entries (and sheet XML for sparklines) of an .xlsx/.xlsm file.
pub fn scan(bytes: &[u8]) -> Result<FidelityReport, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Not a valid .xlsx package: {e}"))?;
    let names: Vec<String> = (0..zip.len()).filter_map(|i| zip.by_index(i).ok().and_then(|f| f.name().ok().map(|n| n.to_string()))).collect();
    let count = |pred: &dyn Fn(&str) -> bool| names.iter().filter(|n| pred(n.as_str())).count();
    let xml = |n: &str| n.ends_with(".xml");
    let mut sparklines = 0usize;
    for n in names.iter().filter(|n| n.starts_with("xl/worksheets/") && n.ends_with(".xml")) {
        if let Ok(mut f) = zip.by_name(n) {
            let mut s = String::new();
            if f.read_to_string(&mut s).is_ok() {
                sparklines += s.matches("<x14:sparklineGroup ").count() + s.matches("<x14:sparklineGroup>").count();
            }
        }
    }
    let content_types = zip.by_name("[Content_Types].xml").ok().and_then(|mut f| {
        let mut s = String::new();
        f.read_to_string(&mut s).ok().map(|_| s)
    }).unwrap_or_default();

    let checks: Vec<(&'static str, usize, &str, &str)> = vec![
        ("charts", count(&|n| n.starts_with("xl/charts/chart") && xml(n)), "chart", "charts"),
        ("pivotTables", count(&|n| n.starts_with("xl/pivotTables/") && xml(n)), "pivot table", "pivot tables"),
        ("vba", count(&|n| n.ends_with("vbaProject.bin")), "VBA macro project (never run)", "VBA macro projects (never run)"),
        ("drawings", count(&|n| n.starts_with("xl/drawings/drawing") && xml(n)), "drawing layer", "drawing layers"),
        ("images", count(&|n| n.starts_with("xl/media/")), "image", "images"),
        ("externalLinks", count(&|n| n.starts_with("xl/externalLinks/externalLink") && xml(n)), "link to another workbook", "links to other workbooks"),
        ("slicers", count(&|n| n.starts_with("xl/slicers/") && xml(n)), "slicer", "slicers"),
        ("timelines", count(&|n| n.starts_with("xl/timelines/") && xml(n)), "timeline", "timelines"),
        ("formControls", count(&|n| n.starts_with("xl/ctrlProps/") && xml(n)), "form control", "form controls"),
        ("activeX", count(&|n| n.starts_with("xl/activeX/") && xml(n)), "ActiveX control", "ActiveX controls"),
        ("sparklines", sparklines, "sparkline group", "sparkline groups"),
        ("dataModel", count(&|n| n.starts_with("xl/model/")), "data model", "data models"),
        ("tables", count(&|n| n.starts_with("xl/tables/") && xml(n)), "table definition", "table definitions"),
        ("comments", count(&|n| (n.starts_with("xl/comments") || n.starts_with("xl/threadedComments/")) && xml(n)), "cell note", "cell notes"),
        ("queries", count(&|n| n.starts_with("xl/queryTables/") || n.starts_with("customXml/") && n.contains("item") && content_types.contains("Mashup")), "query", "queries"),
    ];
    let found: Vec<Found> = checks
        .into_iter()
        .filter(|(_, n, _, _)| *n > 0)
        .map(|(kind, n, one, many)| Found { kind, count: n, label: plural(n, one, many) })
        .collect();
    let macro_enabled = content_types.contains("macroEnabled") || names.iter().any(|n| n.ends_with("vbaProject.bin"));
    let banner = if found.is_empty() {
        String::new()
    } else {
        let list: Vec<&str> = found.iter().map(|f| f.label.as_str()).collect();
        let joined = match list.len() {
            1 => list[0].to_string(),
            _ => format!("{} and {}", list[..list.len() - 1].join(", "), list[list.len() - 1]),
        };
        let verb = if found.len() == 1 && found[0].count == 1 { "it" } else { "them" };
        format!("This file has {joined} that TekSheet v0.1 cannot edit. Saving over the original would drop {verb}, so Save makes a copy.")
    };
    Ok(FidelityReport { save_as_copy: !found.is_empty(), banner, found, macro_enabled })
}

/// Suggested name for the copy: "Budget.xlsx" -> "Budget (TekSheet copy).xlsx". Always .xlsx (never keeps .xlsm).
pub fn copy_name(path: &std::path::Path) -> std::path::PathBuf {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Workbook");
    path.with_file_name(format!("{stem} (TekSheet copy).xlsx"))
}
