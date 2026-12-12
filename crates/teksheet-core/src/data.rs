//! Sort, auto-filter, data validation and find & replace, built on top of the engine.
use std::cmp::Ordering;
use std::collections::BTreeMap;

use regex::RegexBuilder;
use serde::{Deserialize, Serialize};

use crate::engine::{Book, Rect};

// ---------------- sort ----------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SortKey {
    /// Absolute column number.
    pub col: i32,
    pub ascending: bool,
}

/// Guess whether the first row of a block is a header: every cell is text while the row
/// below has at least one number (or the column types differ).
pub fn detect_header(book: &Book, r: Rect) -> bool {
    let r = r.normalized();
    if r.rows() < 2 {
        return false;
    }
    let first: Vec<u8> = (r.col..=r.col2).map(|c| book.kind(r.sheet, r.row, c)).collect();
    let second: Vec<u8> = (r.col..=r.col2).map(|c| book.kind(r.sheet, r.row + 1, c)).collect();
    let all_text = first.iter().all(|k| *k == 2 || *k == 0) && first.iter().any(|k| *k == 2);
    all_text && second.iter().any(|k| *k == 1 || *k == 3)
}

#[derive(Clone, Debug, PartialEq)]
enum SortVal {
    Num(f64),
    Text(String),
    Bool(bool),
    Err(String),
    Empty,
}

fn sort_val(book: &Book, sheet: u32, row: i32, col: i32) -> SortVal {
    match book.kind(sheet, row, col) {
        0 => SortVal::Empty,
        1 => SortVal::Num(book.number(sheet, row, col).unwrap_or(0.0)),
        3 => SortVal::Bool(book.formatted(sheet, row, col).eq_ignore_ascii_case("true")),
        4 => SortVal::Err(book.formatted(sheet, row, col)),
        _ => SortVal::Text(book.formatted(sheet, row, col).to_lowercase()),
    }
}

/// Excel order: numbers < text < booleans < errors, blanks always last.
fn cmp_vals(a: &SortVal, b: &SortVal, asc: bool) -> Ordering {
    use SortVal::*;
    let rank = |v: &SortVal| match v {
        Num(_) => 0,
        Text(_) => 1,
        Bool(_) => 2,
        Err(_) => 3,
        Empty => 4,
    };
    if matches!(a, Empty) || matches!(b, Empty) {
        return rank(a).cmp(&rank(b));
    }
    let o = match (a, b) {
        (Num(x), Num(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (Text(x), Text(y)) => natural_cmp(x, y),
        (Bool(x), Bool(y)) => x.cmp(y),
        (Err(x), Err(y)) => x.cmp(y),
        _ => rank(a).cmp(&rank(b)),
    };
    if asc { o } else { o.reverse() }
}

fn natural_cmp(a: &str, b: &str) -> Ordering {
    a.cmp(b)
}

/// Stable multi-column sort of the rows of a block. Moves cell inputs (formulas keep their text).
pub fn sort_range(book: &mut Book, r: Rect, keys: &[SortKey], has_header: bool) -> Result<(), String> {
    let r = r.normalized();
    let first = if has_header { r.row + 1 } else { r.row };
    if first >= r.row2 || keys.is_empty() {
        return Ok(());
    }
    let rows: Vec<i32> = (first..=r.row2).collect();
    let keyvals: Vec<Vec<SortVal>> = rows.iter().map(|row| keys.iter().map(|k| sort_val(book, r.sheet, *row, k.col)).collect()).collect();
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| {
        for (i, k) in keys.iter().enumerate() {
            let o = cmp_vals(&keyvals[a][i], &keyvals[b][i], k.ascending);
            if o != Ordering::Equal {
                return o;
            }
        }
        Ordering::Equal
    });
    if order.iter().enumerate().all(|(i, o)| i == *o) {
        return Ok(());
    }
    let contents: Vec<Vec<String>> = rows.iter().map(|row| (r.col..=r.col2).map(|c| book.content(r.sheet, *row, c)).collect()).collect();
    let mut edits = Vec::new();
    for (dst, src) in order.iter().enumerate() {
        if dst == *src {
            continue;
        }
        for (ci, c) in (r.col..=r.col2).enumerate() {
            let v = &contents[*src][ci];
            if *v != contents[dst][ci] {
                edits.push((r.sheet, rows[dst], c, v.clone()));
            }
        }
    }
    book.set_inputs(&edits)
}

// ---------------- auto-filter ----------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ColumnFilter {
    /// Show rows whose displayed value is in this list ("" = blanks).
    Values { values: Vec<String> },
    /// op: eq, ne, gt, ge, lt, le, contains, notContains, begins, ends
    Condition { op: String, value: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AutoFilter {
    /// Header row is range.row; data is below it.
    pub range: Rect,
    /// Key = absolute column number. (JSON object keys are strings, so accept "3" as well as 3.)
    #[serde(default, deserialize_with = "int_keys")]
    pub columns: BTreeMap<i32, ColumnFilter>,
}

fn int_keys<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<i32, ColumnFilter>, D::Error> {
    let m: BTreeMap<String, ColumnFilter> = BTreeMap::deserialize(d)?;
    m.into_iter().map(|(k, v)| k.trim().parse::<i32>().map(|k| (k, v)).map_err(serde::de::Error::custom)).collect()
}

fn condition_matches(book: &Book, sheet: u32, row: i32, col: i32, op: &str, value: &str) -> bool {
    let shown = book.formatted(sheet, row, col);
    let num = book.number(sheet, row, col);
    let target = value.trim().parse::<f64>().ok();
    let (a, b) = (shown.to_lowercase(), value.to_lowercase());
    let numeric = |f: fn(f64, f64) -> bool| match (num, target) {
        (Some(x), Some(y)) => f(x, y),
        _ => false,
    };
    match op {
        "eq" => match (num, target) { (Some(x), Some(y)) => x == y, _ => a == b },
        "ne" => match (num, target) { (Some(x), Some(y)) => x != y, _ => a != b },
        "gt" => numeric(|x, y| x > y),
        "ge" => numeric(|x, y| x >= y),
        "lt" => numeric(|x, y| x < y),
        "le" => numeric(|x, y| x <= y),
        "contains" => a.contains(&b),
        "notContains" => !a.contains(&b),
        "begins" => a.starts_with(&b),
        "ends" => a.ends_with(&b),
        _ => true,
    }
}

pub fn row_passes(book: &Book, f: &AutoFilter, row: i32) -> bool {
    f.columns.iter().all(|(col, cf)| match cf {
        ColumnFilter::Values { values } => {
            let shown = book.formatted(f.range.sheet, row, *col);
            values.iter().any(|v| *v == shown)
        }
        ColumnFilter::Condition { op, value } => condition_matches(book, f.range.sheet, row, *col, op, value),
    })
}

/// Distinct displayed values of a column inside the filter range (for the dropdown).
pub fn distinct_values(book: &Book, r: Rect, col: i32) -> Vec<String> {
    let r = r.normalized();
    let mut v: Vec<String> = (r.row + 1..=r.row2).map(|row| book.formatted(r.sheet, row, col)).collect();
    v.sort();
    v.dedup();
    v
}

/// Turn on (or update) the auto-filter and hide rows that fail it, as one undo step.
pub fn apply_filter(book: &mut Book, f: AutoFilter) -> Result<(), String> {
    let sheet = f.range.sheet;
    let id = book.sheet_id(sheet).ok_or("no such sheet")?;
    book.extras_txn(|b| {
        let r = f.range.normalized();
        let mut steps = 0;
        // Hide/show in contiguous runs so a 100k-row filter is a few hundred engine steps, not 100k.
        let mut run: Option<(i32, i32, bool)> = None;
        let flush = |b: &mut Book, run: Option<(i32, i32, bool)>, steps: &mut u32| -> Result<(), String> {
            if let Some((s, e, h)) = run {
                b.raw_rows_hidden(sheet, s, e, h)?;
                *steps += 1;
            }
            Ok(())
        };
        for row in r.row + 1..=r.row2 {
            let hide = !row_passes(b, &f, row);
            if hide == b.row_hidden(sheet, row) {
                flush(b, run.take(), &mut steps)?;
                continue;
            }
            run = match run {
                Some((s, e, h)) if h == hide && e + 1 == row => Some((s, row, h)),
                other => {
                    flush(b, other, &mut steps)?;
                    Some((row, row, hide))
                }
            };
        }
        flush(b, run, &mut steps)?;
        b.extras.sheets.entry(id).or_default().filter = Some(AutoFilter { range: r, columns: f.columns.clone() });
        Ok(steps)
    })
}

/// Remove the auto-filter and show all its rows again.
pub fn clear_filter(book: &mut Book, sheet: u32) -> Result<(), String> {
    let id = book.sheet_id(sheet).ok_or("no such sheet")?;
    let Some(f) = book.extras.sheets.get(&id).and_then(|e| e.filter.clone()) else { return Ok(()) };
    book.extras_txn(|b| {
        let r = f.range.normalized();
        let mut steps = 0;
        if r.row2 > r.row {
            b.raw_rows_hidden(sheet, r.row + 1, r.row2, false)?;
            steps += 1;
        }
        if let Some(e) = b.extras.sheets.get_mut(&id) {
            e.filter = None;
        }
        Ok(steps)
    })
}

// ---------------- data validation ----------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Rule {
    /// Dropdown. Either literal values, or a range like "$A$1:$A$9" / "Lists!A1:A9".
    List { values: Vec<String>, source: Option<String> },
    Whole { op: String, a: String, b: Option<String> },
    Decimal { op: String, a: String, b: Option<String> },
    /// a / b are dates as yyyy-mm-dd or serial numbers.
    Date { op: String, a: String, b: Option<String> },
    TextLength { op: String, a: String, b: Option<String> },
    /// A formula that must be TRUE, written for the top-left cell of the range.
    Custom { formula: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Validation {
    pub range: Rect,
    pub rule: Rule,
    #[serde(default = "yes")]
    pub allow_blank: bool,
    #[serde(default)]
    pub input_title: String,
    #[serde(default)]
    pub input_message: String,
    #[serde(default)]
    pub error_title: String,
    #[serde(default)]
    pub error_message: String,
    /// stop, warning, information
    #[serde(default = "stop")]
    pub error_style: String,
}

fn yes() -> bool {
    true
}
fn stop() -> String {
    "stop".into()
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ValidationOutcome {
    pub ok: bool,
    /// stop blocks the edit; warning/information let the user continue.
    pub style: String,
    pub title: String,
    pub message: String,
}

fn cmp_op(op: &str, x: f64, a: f64, b: Option<f64>) -> bool {
    match op {
        "between" => b.is_some_and(|b| x >= a.min(b) && x <= a.max(b)),
        "notBetween" => b.is_some_and(|b| x < a.min(b) || x > a.max(b)),
        "equal" => x == a,
        "notEqual" => x != a,
        "greaterThan" => x > a,
        "lessThan" => x < a,
        "greaterThanOrEqual" => x >= a,
        "lessThanOrEqual" => x <= a,
        _ => true,
    }
}

/// Excel date serial from yyyy-mm-dd (or a plain number).
pub fn date_serial(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Ok(n) = s.parse::<f64>() {
        return Some(n);
    }
    let d = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").or_else(|_| chrono::NaiveDate::parse_from_str(s, "%m/%d/%Y")).ok()?;
    let base = chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?;
    Some((d - base).num_days() as f64)
}

/// Values a list rule allows (literal list or the displayed values of its source range).
pub fn list_values(book: &Book, sheet: u32, rule: &Rule) -> Vec<String> {
    match rule {
        Rule::List { values, source: None } => values.clone(),
        Rule::List { source: Some(src), .. } => {
            let src = src.trim_start_matches('=');
            let (sh, range) = match src.rsplit_once('!') {
                Some((name, rng)) => {
                    let name = name.trim_matches('\'');
                    (book.sheets().iter().find(|s| s.name.eq_ignore_ascii_case(name)).map(|s| s.index).unwrap_or(sheet), rng)
                }
                None => (sheet, src),
            };
            let Some(r) = crate::engine::parse_range(range, sh) else { return vec![] };
            let mut out = vec![];
            for row in r.row..=r.row2.min(r.row + 5000) {
                for col in r.col..=r.col2 {
                    let v = book.formatted(sh, row, col);
                    if !v.is_empty() {
                        out.push(v);
                    }
                }
            }
            out
        }
        _ => vec![],
    }
}

impl Validation {
    pub fn check(&self, book: &mut Book, sheet: u32, row: i32, col: i32, input: &str) -> ValidationOutcome {
        let pass = ValidationOutcome { ok: true, style: String::new(), title: String::new(), message: String::new() };
        let t = input.trim();
        if t.is_empty() {
            return if self.allow_blank { pass } else { self.fail("This cell cannot be left blank.") };
        }
        let num = |v: &str| v.trim().parse::<f64>().ok();
        let ok = match &self.rule {
            Rule::List { .. } => {
                let allowed = list_values(book, sheet, &self.rule);
                allowed.iter().any(|a| a.eq_ignore_ascii_case(t))
            }
            Rule::Whole { op, a, b } => match num(t) {
                Some(x) if x.fract() == 0.0 => num(a).is_some_and(|a| cmp_op(op, x, a, b.as_deref().and_then(num))),
                _ => false,
            },
            Rule::Decimal { op, a, b } => match num(t) {
                Some(x) => num(a).is_some_and(|a| cmp_op(op, x, a, b.as_deref().and_then(num))),
                None => false,
            },
            Rule::Date { op, a, b } => match date_serial(t) {
                Some(x) => date_serial(a).is_some_and(|a| cmp_op(op, x, a, b.as_deref().and_then(date_serial))),
                None => false,
            },
            Rule::TextLength { op, a, b } => {
                let x = t.chars().count() as f64;
                num(a).is_some_and(|a| cmp_op(op, x, a, b.as_deref().and_then(num)))
            }
            Rule::Custom { formula } => custom_formula_true(book, sheet, row, col, input, formula),
        };
        if ok {
            pass
        } else {
            self.fail("That value doesn't match the rule set for this cell.")
        }
    }

    fn fail(&self, default: &str) -> ValidationOutcome {
        ValidationOutcome {
            ok: false,
            style: self.error_style.clone(),
            title: if self.error_title.is_empty() { "Not allowed".into() } else { self.error_title.clone() },
            message: if self.error_message.is_empty() { default.into() } else { self.error_message.clone() },
        }
    }
}

/// Try the value in the cell, evaluate the rule formula in a scratch cell, then roll both back.
fn custom_formula_true(book: &mut Book, sheet: u32, row: i32, col: i32, input: &str, formula: &str) -> bool {
    let f = if formula.starts_with('=') { formula.to_string() } else { format!("={formula}") };
    let scratch = (crate::engine::MAX_ROW, crate::engine::MAX_COL);
    if book.raw_set_input(sheet, row, col, input).is_err() {
        return false;
    }
    let ok_scratch = book.raw_set_input(sheet, scratch.0, scratch.1, &f).is_ok();
    book.evaluate();
    let v = book.formatted(sheet, scratch.0, scratch.1);
    if ok_scratch {
        let _ = book.raw_undo();
    }
    let _ = book.raw_undo();
    book.evaluate();
    v.eq_ignore_ascii_case("TRUE") || v.parse::<f64>().is_ok_and(|n| n != 0.0)
}

pub fn validations_for(book: &Book, sheet: u32) -> Vec<Validation> {
    book.sheet_id(sheet).and_then(|id| book.extras.sheets.get(&id)).map(|e| e.validations.clone()).unwrap_or_default()
}

pub fn validation_at(book: &Book, sheet: u32, row: i32, col: i32) -> Option<Validation> {
    validations_for(book, sheet).into_iter().rev().find(|v| v.range.contains(row, col))
}

/// Check an edit against the cell's rule (if any). None = no rule.
pub fn check_input(book: &mut Book, sheet: u32, row: i32, col: i32, input: &str) -> Option<ValidationOutcome> {
    let v = validation_at(book, sheet, row, col)?;
    Some(v.check(book, sheet, row, col, input))
}

pub fn set_validation(book: &mut Book, v: Validation) -> Result<(), String> {
    let id = book.sheet_id(v.range.sheet).ok_or("no such sheet")?;
    book.extras_txn(|b| {
        let e = b.extras.sheets.entry(id).or_default();
        let r = v.range.normalized();
        e.validations.retain(|x| x.range != r);
        e.validations.push(Validation { range: r, ..v.clone() });
        Ok(0)
    })
}

pub fn remove_validation(book: &mut Book, sheet: u32, r: Rect) -> Result<(), String> {
    let id = book.sheet_id(sheet).ok_or("no such sheet")?;
    book.extras_txn(|b| {
        if let Some(e) = b.extras.sheets.get_mut(&id) {
            let r = r.normalized();
            e.validations.retain(|x| {
                let x = x.range;
                x.row2 < r.row || x.row > r.row2 || x.col2 < r.col || x.col > r.col2
            });
        }
        Ok(0)
    })
}

// ---------------- find & replace ----------------

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FindOptions {
    pub query: String,
    #[serde(default)]
    pub replacement: String,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub whole_cell: bool,
    #[serde(default)]
    pub regex: bool,
    /// Search the formulas (cell input) instead of the shown values.
    #[serde(default)]
    pub in_formulas: bool,
    /// None = whole workbook.
    pub sheet: Option<u32>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct FoundCell {
    pub sheet: u32,
    pub row: i32,
    pub col: i32,
    pub text: String,
}

fn matcher(o: &FindOptions) -> Result<regex::Regex, String> {
    let pat = if o.regex { o.query.clone() } else { regex::escape(&o.query) };
    let pat = if o.whole_cell { format!("^(?:{pat})$") } else { pat };
    RegexBuilder::new(&pat).case_insensitive(!o.case_sensitive).build().map_err(|e| format!("That search pattern isn't valid: {e}"))
}

pub fn find_all(book: &Book, o: &FindOptions) -> Result<Vec<FoundCell>, String> {
    if o.query.is_empty() {
        return Ok(vec![]);
    }
    let re = matcher(o)?;
    let sheets: Vec<u32> = match o.sheet {
        Some(s) => vec![s],
        None => (0..book.sheets().len() as u32).collect(),
    };
    let mut out = vec![];
    for sh in sheets {
        for (r, c) in book.populated(sh) {
            let text = if o.in_formulas { book.content(sh, r, c) } else { book.formatted(sh, r, c) };
            if re.is_match(&text) {
                out.push(FoundCell { sheet: sh, row: r, col: c, text });
            }
        }
    }
    Ok(out)
}

/// Replace in cell inputs (formulas or values) of every match. One undo step. Returns count.
pub fn replace_all(book: &mut Book, o: &FindOptions) -> Result<usize, String> {
    let re = matcher(o)?;
    let found = find_all(book, &FindOptions { in_formulas: true, ..o.clone() })?;
    let mut edits = vec![];
    for f in found {
        // A formula is only touched when searching formulas; values are replaced in the input text.
        if f.text.starts_with('=') && !o.in_formulas {
            continue;
        }
        let new = re.replace_all(&f.text, o.replacement.as_str()).to_string();
        if new != f.text {
            edits.push((f.sheet, f.row, f.col, new));
        }
    }
    let n = edits.len();
    book.set_inputs(&edits)?;
    Ok(n)
}
