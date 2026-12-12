//! Writes and reads the two things IronCalc 0.9 does not keep yet: data validation and the
//! auto-filter range. They go into the real OOXML elements (<dataValidations>, <autoFilter>),
//! so Excel and LibreOffice see them too.
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use regex::Regex;

use crate::data::{AutoFilter, Rule, Validation};
use crate::engine::{parse_range, Rect, SheetExtras};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn unesc(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&apos;", "'").replace("&amp;", "&")
}

/// Ordered sheet part paths ("xl/worksheets/sheet1.xml"), following workbook.xml and its rels.
pub fn sheet_parts(zip: &mut zip::ZipArchive<Cursor<&[u8]>>) -> Result<Vec<String>, String> {
    let read = |zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str| -> Result<String, String> {
        let mut f = zip.by_name(name).map_err(|e| format!("{name}: {e}"))?;
        let mut s = String::new();
        f.read_to_string(&mut s).map_err(|e| e.to_string())?;
        Ok(s)
    };
    let wb = read(zip, "xl/workbook.xml")?;
    let rels = read(zip, "xl/_rels/workbook.xml.rels")?;
    let rel_re = Regex::new(r#"<Relationship\b[^>]*>"#).unwrap();
    let attr = |tag: &str, name: &str| -> Option<String> {
        let re = Regex::new(&format!(r#"\b{name}="([^"]*)""#)).ok()?;
        re.captures(tag).map(|c| c[1].to_string())
    };
    let mut targets = BTreeMap::new();
    for m in rel_re.find_iter(&rels) {
        if let (Some(id), Some(t)) = (attr(m.as_str(), "Id"), attr(m.as_str(), "Target")) {
            let t = t.trim_start_matches('/').to_string();
            let t = if t.starts_with("xl/") { t } else { format!("xl/{t}") };
            targets.insert(id, t);
        }
    }
    let sheet_re = Regex::new(r#"<sheet\b[^>]*>"#).unwrap();
    let rid_re = Regex::new(r#"\br:id="([^"]*)""#).unwrap();
    let mut out = vec![];
    for m in sheet_re.find_iter(&wb) {
        if let Some(c) = rid_re.captures(m.as_str()) {
            if let Some(t) = targets.get(&c[1]) {
                out.push(t.clone());
            }
        }
    }
    Ok(out)
}

fn op_name(op: &str) -> &str {
    op
}

fn validation_xml(v: &Validation) -> String {
    let (ty, op, f1, f2) = match &v.rule {
        Rule::List { values, source } => {
            let f = match source {
                Some(s) => s.trim_start_matches('=').to_string(),
                None => format!("\"{}\"", values.join(",")),
            };
            ("list", None, f, None)
        }
        Rule::Whole { op, a, b } => ("whole", Some(op.as_str()), a.clone(), b.clone()),
        Rule::Decimal { op, a, b } => ("decimal", Some(op.as_str()), a.clone(), b.clone()),
        Rule::Date { op, a, b } => (
            "date",
            Some(op.as_str()),
            crate::data::date_serial(a).map(|n| n.to_string()).unwrap_or(a.clone()),
            b.as_ref().map(|b| crate::data::date_serial(b).map(|n| n.to_string()).unwrap_or(b.clone())),
        ),
        Rule::TextLength { op, a, b } => ("textLength", Some(op.as_str()), a.clone(), b.clone()),
        Rule::Custom { formula } => ("custom", None, formula.trim_start_matches('=').to_string(), None),
    };
    let mut x = format!(r#"<dataValidation type="{ty}""#);
    if let Some(op) = op {
        if op != "between" {
            x.push_str(&format!(r#" operator="{}""#, op_name(op)));
        }
    }
    if v.error_style != "stop" && !v.error_style.is_empty() {
        x.push_str(&format!(r#" errorStyle="{}""#, esc(&v.error_style)));
    }
    if v.allow_blank {
        x.push_str(r#" allowBlank="1""#);
    }
    x.push_str(r#" showInputMessage="1" showErrorMessage="1""#);
    for (k, val) in [("errorTitle", &v.error_title), ("error", &v.error_message), ("promptTitle", &v.input_title), ("prompt", &v.input_message)] {
        if !val.is_empty() {
            x.push_str(&format!(r#" {k}="{}""#, esc(val)));
        }
    }
    x.push_str(&format!(r#" sqref="{}">"#, v.range.a1()));
    x.push_str(&format!("<formula1>{}</formula1>", esc(&f1)));
    if let Some(f2) = f2 {
        x.push_str(&format!("<formula2>{}</formula2>", esc(&f2)));
    }
    x.push_str("</dataValidation>");
    x
}

/// Insert before the first of these tags (schema order), else before </worksheet>.
fn insert_before(xml: &str, tags: &[&str], block: &str) -> String {
    let pos = tags.iter().filter_map(|t| xml.find(t)).min().or_else(|| xml.rfind("</worksheet>")).unwrap_or(xml.len());
    let mut s = String::with_capacity(xml.len() + block.len());
    s.push_str(&xml[..pos]);
    s.push_str(block);
    s.push_str(&xml[pos..]);
    s
}

const AFTER_AUTOFILTER: &[&str] = &["<sortState", "<dataConsolidate", "<customSheetViews", "<mergeCells", "<phoneticPr", "<conditionalFormatting", "<dataValidations", "<hyperlinks", "<printOptions", "<pageMargins", "<pageSetup", "<headerFooter", "<rowBreaks", "<colBreaks", "<drawing", "<legacyDrawing", "<tableParts", "<extLst"];
const AFTER_VALIDATIONS: &[&str] = &["<hyperlinks", "<printOptions", "<pageMargins", "<pageSetup", "<headerFooter", "<rowBreaks", "<colBreaks", "<customProperties", "<drawing", "<legacyDrawing", "<picture", "<oleObjects", "<controls", "<tableParts", "<extLst"];

/// Put <tabColor> into <sheetPr> (which must be the first child of <worksheet>).
fn set_tab_color(xml: &str, rgb: &str) -> String {
    let hex = rgb.trim_start_matches('#').to_uppercase();
    if hex.len() != 6 || xml.contains("<tabColor") {
        return xml.to_string();
    }
    let tag = format!(r#"<tabColor rgb="FF{hex}"/>"#);
    if let Some(i) = xml.find("<sheetPr") {
        let end = i + xml[i..].find('>').unwrap_or(0);
        if xml[..end].ends_with('/') {
            // <sheetPr .../>  ->  <sheetPr ...><tabColor/></sheetPr>
            return format!("{}>{tag}</sheetPr>{}", &xml[..end - 1], &xml[end + 1..]);
        }
        return format!("{}{tag}{}", &xml[..end + 1], &xml[end + 1..]);
    }
    let Some(ws) = xml.find("<worksheet") else { return xml.to_string() };
    let end = ws + xml[ws..].find('>').unwrap_or(0) + 1;
    format!("{}<sheetPr>{tag}</sheetPr>{}", &xml[..end], &xml[end..])
}

pub fn patch_sheet_xml(xml: &str, ex: &SheetExtras, tab_color: &str) -> String {
    let mut out = if tab_color.is_empty() { xml.to_string() } else { set_tab_color(xml, tab_color) };
    if let Some(f) = &ex.filter {
        out = insert_before(&out, AFTER_AUTOFILTER, &format!(r#"<autoFilter ref="{}"/>"#, f.range.a1()));
    }
    if !ex.validations.is_empty() {
        let body: String = ex.validations.iter().map(validation_xml).collect();
        out = insert_before(&out, AFTER_VALIDATIONS, &format!(r#"<dataValidations count="{}">{body}</dataValidations>"#, ex.validations.len()));
    }
    out
}

/// Rewrite an IronCalc-exported .xlsx with TekSheet extras (and tab colours) added to each sheet.
pub fn write_extras(xlsx: &[u8], per_sheet: &[SheetExtras], tab_colors: &[String]) -> Result<Vec<u8>, String> {
    let mut zin = zip::ZipArchive::new(Cursor::new(xlsx)).map_err(|e| e.to_string())?;
    let parts = sheet_parts(&mut zin)?;
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for i in 0..zin.len() {
        let mut f = zin.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().map(|n| n.to_string()).unwrap_or_default();
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        if let Some(idx) = parts.iter().position(|p| *p == name) {
            let ex = per_sheet.get(idx).cloned().unwrap_or_default();
            let color = tab_colors.get(idx).cloned().unwrap_or_default();
            if ex != SheetExtras::default() || !color.is_empty() {
                let xml = String::from_utf8(buf).map_err(|e| e.to_string())?;
                buf = patch_sheet_xml(&xml, &ex, &color).into_bytes();
            }
        }
        out.start_file(name, opts).map_err(|e| e.to_string())?;
        out.write_all(&buf).map_err(|e| e.to_string())?;
    }
    Ok(out.finish().map_err(|e| e.to_string())?.into_inner())
}

fn parse_validations(xml: &str, sheet: u32) -> Vec<Validation> {
    let re = Regex::new(r#"(?s)<dataValidation\b([^>]*)>(.*?)</dataValidation>"#).unwrap();
    let f1 = Regex::new(r#"(?s)<(?:x14:)?formula1>(?:<xm:f>)?(.*?)(?:</xm:f>)?</(?:x14:)?formula1>"#).unwrap();
    let f2 = Regex::new(r#"(?s)<(?:x14:)?formula2>(?:<xm:f>)?(.*?)(?:</xm:f>)?</(?:x14:)?formula2>"#).unwrap();
    let mut out = vec![];
    for c in re.captures_iter(xml) {
        let attrs = &c[1];
        let body = &c[2];
        let get = |k: &str| Regex::new(&format!(r#"\b{k}="([^"]*)""#)).ok().and_then(|r| r.captures(attrs).map(|m| unesc(&m[1])));
        let a = f1.captures(body).map(|m| unesc(&m[1])).unwrap_or_default();
        let b = f2.captures(body).map(|m| unesc(&m[1]));
        let op = get("operator").unwrap_or_else(|| "between".into());
        let rule = match get("type").as_deref() {
            Some("list") => {
                if a.starts_with('"') {
                    Rule::List { values: a.trim_matches('"').split(',').map(|s| s.to_string()).collect(), source: None }
                } else {
                    Rule::List { values: vec![], source: Some(a) }
                }
            }
            Some("whole") => Rule::Whole { op, a, b },
            Some("decimal") => Rule::Decimal { op, a, b },
            Some("date") => Rule::Date { op, a, b },
            Some("textLength") => Rule::TextLength { op, a, b },
            Some("custom") => Rule::Custom { formula: a },
            _ => continue,
        };
        for sq in get("sqref").unwrap_or_default().split_whitespace() {
            if let Some(range) = parse_range(sq, sheet) {
                out.push(Validation {
                    range,
                    rule: rule.clone(),
                    allow_blank: get("allowBlank").is_some_and(|v| v == "1" || v == "true"),
                    input_title: get("promptTitle").unwrap_or_default(),
                    input_message: get("prompt").unwrap_or_default(),
                    error_title: get("errorTitle").unwrap_or_default(),
                    error_message: get("error").unwrap_or_default(),
                    error_style: get("errorStyle").unwrap_or_else(|| "stop".into()),
                });
            }
        }
    }
    out
}

/// Read validation + auto-filter from every sheet of an .xlsx (in workbook order).
pub fn read_extras(xlsx: &[u8]) -> Result<Vec<SheetExtras>, String> {
    let mut zin = zip::ZipArchive::new(Cursor::new(xlsx)).map_err(|e| e.to_string())?;
    let parts = sheet_parts(&mut zin)?;
    let af = Regex::new(r#"<autoFilter\b[^>]*\bref="([^"]+)""#).unwrap();
    let mut out = vec![];
    for (i, p) in parts.iter().enumerate() {
        let mut s = String::new();
        if let Ok(mut f) = zin.by_name(p) {
            let _ = f.read_to_string(&mut s);
        }
        let sheet = i as u32;
        let filter = af.captures(&s).and_then(|c| parse_range(&c[1], sheet)).map(|range: Rect| AutoFilter { range, columns: BTreeMap::new() });
        out.push(SheetExtras { validations: parse_validations(&s, sheet), filter });
    }
    Ok(out)
}

/// Some writers (openpyxl, LibreOffice exports) use absolute part paths like
/// Target="/xl/comments/comment1.xml" in sheet relationships. IronCalc 0.9.1 only understands the
/// relative form Excel writes ("../comments1.xml") and refuses the file. Rewrite them to relative
/// paths before opening. Returns None when nothing needed changing.
pub fn normalize_package(xlsx: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let mut zin = zip::ZipArchive::new(Cursor::new(xlsx)).map_err(|e| e.to_string())?;
    let mut entries = vec![];
    let mut changed = false;
    for i in 0..zin.len() {
        let mut f = zin.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().map(|n| n.to_string()).unwrap_or_default();
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        if name.starts_with("xl/worksheets/_rels/") && name.ends_with(".rels") {
            if let Ok(s) = std::str::from_utf8(&buf) {
                if s.contains("Target=\"/xl/") {
                    let fixed = s.replace("Target=\"/xl/worksheets/", "Target=\"").replace("Target=\"/xl/", "Target=\"../");
                    buf = fixed.into_bytes();
                    changed = true;
                }
            }
        }
        entries.push((name, buf));
    }
    if !changed {
        return Ok(None);
    }
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (n, b) in entries {
        out.start_file(n, opts).map_err(|e| e.to_string())?;
        out.write_all(&b).map_err(|e| e.to_string())?;
    }
    Ok(Some(out.finish().map_err(|e| e.to_string())?.into_inner()))
}
