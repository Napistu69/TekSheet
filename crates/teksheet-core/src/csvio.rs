//! CSV / TSV in and out (RFC 4180): encoding and delimiter detection, a preview for the import
//! dialog, per-column types (leading zeros stay text by default), and export.
use serde::{Deserialize, Serialize};

use crate::engine::Book;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Decoded {
    pub text: String,
    /// encoding_rs name, e.g. "UTF-8", "UTF-16LE", "windows-1252".
    pub encoding: String,
    pub had_bom: bool,
    /// True when no BOM and not valid UTF-8, so we guessed.
    pub guessed: bool,
}

/// Decode bytes. A BOM wins; then valid UTF-8; then a chardetng guess (legacy codepages).
/// Pass a label ("windows-1252", "shift_jis", ...) to force an encoding.
pub fn decode(bytes: &[u8], force: Option<&str>) -> Result<Decoded, String> {
    if let Some(label) = force.filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("auto")) {
        let enc = encoding_rs::Encoding::for_label(label.as_bytes()).ok_or_else(|| format!("Unknown encoding: {label}"))?;
        let (bom_enc, bom_len) = encoding_rs::Encoding::for_bom(bytes).unwrap_or((enc, 0));
        let body = if bom_enc == enc { &bytes[bom_len..] } else { bytes };
        let (text, _) = enc.decode_without_bom_handling(body);
        return Ok(Decoded { text: text.into_owned(), encoding: enc.name().into(), had_bom: bom_len > 0 && bom_enc == enc, guessed: false });
    }
    if let Some((enc, len)) = encoding_rs::Encoding::for_bom(bytes) {
        let (text, _) = enc.decode_without_bom_handling(&bytes[len..]);
        return Ok(Decoded { text: text.into_owned(), encoding: enc.name().into(), had_bom: true, guessed: false });
    }
    // UTF-16 without BOM: lots of zero bytes in alternating positions.
    if bytes.len() >= 4 {
        let n = bytes.len().min(4096) / 2;
        let odd_zero = (0..n).filter(|i| bytes[i * 2 + 1] == 0).count();
        let even_zero = (0..n).filter(|i| bytes[i * 2] == 0).count();
        if odd_zero * 10 > n * 4 && even_zero * 10 < n {
            let (t, _) = encoding_rs::UTF_16LE.decode_without_bom_handling(bytes);
            return Ok(Decoded { text: t.into_owned(), encoding: "UTF-16LE".into(), had_bom: false, guessed: true });
        }
        if even_zero * 10 > n * 4 && odd_zero * 10 < n {
            let (t, _) = encoding_rs::UTF_16BE.decode_without_bom_handling(bytes);
            return Ok(Decoded { text: t.into_owned(), encoding: "UTF-16BE".into(), had_bom: false, guessed: true });
        }
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(Decoded { text: s.to_string(), encoding: "UTF-8".into(), had_bom: false, guessed: false });
    }
    let mut det = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    det.feed(bytes, true);
    let enc = det.guess(None, chardetng::Utf8Detection::Allow);
    let (text, _) = enc.decode_without_bom_handling(bytes);
    Ok(Decoded { text: text.into_owned(), encoding: enc.name().into(), had_bom: false, guessed: true })
}

/// Count delimiter characters per line, outside quotes.
fn counts_per_line(text: &str, d: char, max_lines: usize) -> Vec<usize> {
    let mut out = vec![];
    let mut in_q = false;
    let mut n = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if in_q && chars.peek() == Some(&'"') {
                chars.next();
            } else {
                in_q = !in_q;
            }
        } else if !in_q && c == '\n' {
            out.push(n);
            n = 0;
            if out.len() >= max_lines {
                return out;
            }
        } else if !in_q && c == d {
            n += 1;
        }
    }
    if n > 0 || !text.ends_with('\n') {
        out.push(n);
    }
    out
}

/// Pick the delimiter (comma, semicolon, tab, pipe) that splits lines most consistently.
pub fn detect_delimiter(text: &str) -> char {
    let mut best = (',', 0.0f64);
    for d in [',', ';', '\t', '|'] {
        let c: Vec<usize> = counts_per_line(text, d, 50).into_iter().filter(|_| true).collect();
        if c.is_empty() || c.iter().all(|n| *n == 0) {
            continue;
        }
        let mode = {
            let mut m = std::collections::HashMap::new();
            for n in &c {
                *m.entry(*n).or_insert(0usize) += 1;
            }
            m.into_iter().filter(|(k, _)| *k > 0).max_by_key(|(k, v)| (*v, *k)).map(|(k, v)| (k, v)).unwrap_or((0, 0))
        };
        let consistency = mode.1 as f64 / c.len() as f64;
        let score = consistency * 10.0 + (mode.0 as f64).min(20.0) * 0.1;
        if score > best.1 {
            best = (d, score);
        }
    }
    best.0
}

pub fn parse(text: &str, delim: char) -> Result<Vec<Vec<String>>, String> {
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delim as u8)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut rows = vec![];
    for rec in rdr.records() {
        let rec = rec.map_err(|e| format!("CSV problem: {e}"))?;
        rows.push(rec.iter().map(|s| s.to_string()).collect());
    }
    Ok(rows)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ColType {
    /// Keep exactly as written (leading zeros, long IDs, phone numbers).
    Text,
    Number,
    Date,
    /// Let the engine decide (numbers become numbers, "TRUE" becomes a boolean...).
    General,
}

fn is_number(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty() && t.parse::<f64>().is_ok() && !t.eq_ignore_ascii_case("nan") && !t.eq_ignore_ascii_case("inf") && !t.eq_ignore_ascii_case("infinity")
}

/// A value that would lose information as a number: "007", "+44...", 16+ digit IDs.
pub fn must_stay_text(s: &str) -> bool {
    let t = s.trim();
    let digits = t.trim_start_matches('-');
    (digits.len() > 1 && digits.starts_with('0') && !digits.starts_with("0.") && digits.chars().all(|c| c.is_ascii_digit()))
        || (t.starts_with('+') && t[1..].chars().all(|c| c.is_ascii_digit()) && t.len() > 1)
        || (digits.chars().all(|c| c.is_ascii_digit()) && digits.len() > 15)
}

fn is_iso_date(s: &str) -> bool {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").is_ok()
}

/// Infer a type per column from the data rows (header excluded).
pub fn infer_types(rows: &[Vec<String>], header: bool) -> Vec<ColType> {
    let width = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let data = if header && !rows.is_empty() { &rows[1..] } else { rows };
    (0..width)
        .map(|c| {
            let vals: Vec<&str> = data.iter().filter_map(|r| r.get(c)).map(|s| s.as_str()).filter(|s| !s.trim().is_empty()).collect();
            if vals.is_empty() {
                ColType::General
            } else if vals.iter().any(|v| must_stay_text(v)) {
                ColType::Text
            } else if vals.iter().all(|v| is_number(v)) {
                ColType::Number
            } else if vals.iter().all(|v| is_iso_date(v)) {
                ColType::Date
            } else {
                ColType::General
            }
        })
        .collect()
}

/// Header guess: first row all non-numeric text while some later row has numbers.
pub fn guess_header(rows: &[Vec<String>]) -> bool {
    if rows.len() < 2 {
        return false;
    }
    let first_text = rows[0].iter().all(|v| !v.trim().is_empty() && !is_number(v));
    let later_num = rows[1..rows.len().min(20)].iter().any(|r| r.iter().any(|v| is_number(v)));
    first_text && later_num
}

#[derive(Clone, Debug, Serialize)]
pub struct Preview {
    pub encoding: String,
    pub had_bom: bool,
    pub guessed_encoding: bool,
    pub delimiter: String,
    pub header: bool,
    pub types: Vec<ColType>,
    pub rows: Vec<Vec<String>>,
    pub total_rows: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ImportOptions {
    /// "auto" or an encoding label.
    #[serde(default)]
    pub encoding: Option<String>,
    /// None = detect.
    #[serde(default)]
    pub delimiter: Option<String>,
    #[serde(default)]
    pub header: Option<bool>,
    /// Override per column; None = inferred.
    #[serde(default)]
    pub types: Option<Vec<ColType>>,
}

fn delim_of(o: &Option<String>, text: &str) -> char {
    match o.as_deref() {
        Some("\\t") | Some("tab") | Some("\t") => '\t',
        Some(s) if s.chars().count() == 1 => s.chars().next().unwrap(),
        _ => detect_delimiter(text),
    }
}

pub fn preview(bytes: &[u8], o: &ImportOptions, max_rows: usize) -> Result<Preview, String> {
    let d = decode(bytes, o.encoding.as_deref())?;
    let delim = delim_of(&o.delimiter, &d.text);
    let rows = parse(&d.text, delim)?;
    let header = o.header.unwrap_or_else(|| guess_header(&rows));
    let types = o.types.clone().unwrap_or_else(|| infer_types(&rows, header));
    Ok(Preview {
        encoding: d.encoding,
        had_bom: d.had_bom,
        guessed_encoding: d.guessed,
        delimiter: if delim == '\t' { "\\t".into() } else { delim.to_string() },
        header,
        types,
        total_rows: rows.len(),
        rows: rows.into_iter().take(max_rows).collect(),
    })
}

/// What to type into the engine for one CSV value of a given column type.
pub fn cell_input(v: &str, t: ColType) -> String {
    if v.is_empty() {
        return String::new();
    }
    match t {
        ColType::Text => {
            if is_number(v) || v.starts_with('=') || v.starts_with('\'') || must_stay_text(v) || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("false") {
                format!("'{v}")
            } else {
                v.to_string()
            }
        }
        // Never let a CSV smuggle in a formula: CSV data is data.
        _ if v.starts_with('=') => format!("'{v}"),
        _ => v.to_string(),
    }
}

/// Build a one-sheet workbook from CSV/TSV bytes.
pub fn import(bytes: &[u8], o: &ImportOptions, sheet_name: &str) -> Result<(Book, Preview), String> {
    let p = preview(bytes, o, 20)?;
    let d = decode(bytes, o.encoding.as_deref())?;
    let delim = if p.delimiter == "\\t" { '\t' } else { p.delimiter.chars().next().unwrap_or(',') };
    let rows = parse(&d.text, delim)?;
    let mut book = Book::new();
    let _ = book.rename_sheet(0, sheet_name);
    let mut edits = Vec::new();
    for (ri, row) in rows.iter().enumerate() {
        for (ci, v) in row.iter().enumerate() {
            let t = if p.header && ri == 0 { ColType::Text } else { p.types.get(ci).copied().unwrap_or(ColType::General) };
            let input = cell_input(v, t);
            if !input.is_empty() {
                edits.push((0u32, ri as i32 + 1, ci as i32 + 1, input));
            }
        }
    }
    book.set_inputs(&edits)?;
    // A fresh import is not an "edit": start with a clean undo history.
    let book = Book::from_internal_bytes(&book.to_internal_bytes())?;
    Ok((book, p))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportOptions {
    pub delimiter: char,
    #[serde(default)]
    pub bom: bool,
    #[serde(default)]
    pub crlf: bool,
}

/// Export one sheet's shown values. Quotes only where needed.
pub fn export(book: &Book, sheet: u32, o: &ExportOptions) -> Result<Vec<u8>, String> {
    let (max_r, max_c) = book.used_bounds(sheet);
    let mut w = csv::WriterBuilder::new()
        .delimiter(o.delimiter as u8)
        .quote_style(csv::QuoteStyle::Necessary)
        .terminator(if o.crlf { csv::Terminator::CRLF } else { csv::Terminator::Any(b'\n') })
        .from_writer(vec![]);
    let pop = book.populated(sheet);
    if pop.is_empty() {
        return Ok(if o.bom { vec![0xEF, 0xBB, 0xBF] } else { vec![] });
    }
    for r in 1..=max_r {
        let rec: Vec<String> = (1..=max_c).map(|c| book.formatted(sheet, r, c)).collect();
        w.write_record(&rec).map_err(|e| e.to_string())?;
    }
    let mut out = if o.bom { vec![0xEF, 0xBB, 0xBF] } else { vec![] };
    out.extend(w.into_inner().map_err(|e| e.to_string())?);
    Ok(out)
}
