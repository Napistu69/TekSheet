//! The one place TekSheet talks to IronCalc. Everything above this file speaks in plain
//! rectangles, strings and small view structs, so the engine can be upgraded or swapped.
use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;

use ironcalc::base::cf_types::CfRuleInput;
use ironcalc::base::expressions::types::Area;
use ironcalc::base::types::{BorderItem, CellType, Color, HorizontalAlignment, SheetState, Style, VerticalAlignment};
use ironcalc::base::{BorderArea, ClipboardData, Model, UserModel};
use serde::{Deserialize, Serialize};

use crate::data::{AutoFilter, Validation};

pub const LOCALE: &str = "en";
pub const TIMEZONE: &str = "UTC";
pub const LANGUAGE: &str = "en";
pub const MAX_ROW: i32 = 1_048_576;
pub const MAX_COL: i32 = 16_384;

/// A block of cells, 1-based and inclusive on both ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub sheet: u32,
    pub row: i32,
    pub col: i32,
    pub row2: i32,
    pub col2: i32,
}

impl Rect {
    pub fn cell(sheet: u32, row: i32, col: i32) -> Rect {
        Rect { sheet, row, col, row2: row, col2: col }
    }
    pub fn normalized(self) -> Rect {
        Rect {
            sheet: self.sheet,
            row: self.row.min(self.row2).max(1),
            col: self.col.min(self.col2).max(1),
            row2: self.row.max(self.row2).min(MAX_ROW),
            col2: self.col.max(self.col2).min(MAX_COL),
        }
    }
    pub fn area(self) -> Area {
        let r = self.normalized();
        Area { sheet: r.sheet, row: r.row, column: r.col, width: r.col2 - r.col + 1, height: r.row2 - r.row + 1 }
    }
    pub fn contains(&self, row: i32, col: i32) -> bool {
        row >= self.row && row <= self.row2 && col >= self.col && col <= self.col2
    }
    pub fn rows(&self) -> i32 {
        self.row2 - self.row + 1
    }
    pub fn cols(&self) -> i32 {
        self.col2 - self.col + 1
    }
    /// "A1" or "A1:C9".
    pub fn a1(&self) -> String {
        let a = format!("{}{}", col_name(self.col), self.row);
        if self.row == self.row2 && self.col == self.col2 {
            a
        } else {
            format!("{a}:{}{}", col_name(self.col2), self.row2)
        }
    }
}

pub fn col_name(mut col: i32) -> String {
    let mut s = Vec::new();
    while col > 0 {
        let m = ((col - 1) % 26) as u8;
        s.push(b'A' + m);
        col = (col - 1) / 26;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Parse "B7" into (row 7, col 2). Ignores '$'.
pub fn parse_a1(s: &str) -> Option<(i32, i32)> {
    let s = s.trim().replace('$', "");
    let split = s.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = s.split_at(split);
    if letters.is_empty() || !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut col = 0i32;
    for ch in letters.chars() {
        col = col * 26 + (ch.to_ascii_uppercase() as i32 - 'A' as i32 + 1);
    }
    let row: i32 = digits.parse().ok()?;
    (row >= 1 && row <= MAX_ROW && col >= 1 && col <= MAX_COL).then_some((row, col))
}

/// Parse "A1:C9" / "A1" (optionally "Sheet!A1:C9", sheet part ignored here).
pub fn parse_range(s: &str, sheet: u32) -> Option<Rect> {
    let s = s.rsplit('!').next()?;
    let mut parts = s.split(':');
    let (r1, c1) = parse_a1(parts.next()?)?;
    let (r2, c2) = match parts.next() {
        Some(p) => parse_a1(p)?,
        None => (r1, c1),
    };
    Some(Rect { sheet, row: r1, col: c1, row2: r2, col2: c2 }.normalized())
}

/// What the canvas needs to draw one cell.
#[derive(Clone, Debug, Serialize)]
pub struct CellView {
    pub r: i32,
    pub c: i32,
    /// Formatted display text.
    pub v: String,
    /// 0 empty, 1 number, 2 text, 3 boolean, 4 error.
    pub k: u8,
    /// Index into Viewport::styles.
    pub s: usize,
    /// Data bar fill fraction (0..1) from conditional formatting, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar: Option<(f64, String)>,
}

/// A flattened style for drawing (colours as "#rrggbb", empty = default).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct DrawStyle {
    pub b: bool,
    pub i: bool,
    pub u: bool,
    pub strike: bool,
    pub sz: i32,
    pub color: String,
    pub fill: String,
    pub h: String,
    pub v: String,
    pub wrap: bool,
    /// top, right, bottom, left as "style color" or "".
    pub borders: [String; 4],
    pub num_fmt: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Merge {
    pub row: i32,
    pub col: i32,
    pub row2: i32,
    pub col2: i32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Viewport {
    pub sheet: u32,
    pub cells: Vec<CellView>,
    pub styles: Vec<DrawStyle>,
    pub merges: Vec<Merge>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SheetInfo {
    pub index: u32,
    pub id: u32,
    pub name: String,
    pub hidden: bool,
    pub color: String,
    pub frozen_rows: i32,
    pub frozen_cols: i32,
    pub max_row: i32,
    pub max_col: i32,
}

/// Column widths / row heights that differ from the default, plus hidden flags.
#[derive(Clone, Debug, Serialize)]
pub struct SheetLayout {
    pub sheet: u32,
    pub default_col_width: f64,
    pub default_row_height: f64,
    pub cols: Vec<(i32, f64)>,
    pub rows: Vec<(i32, f64)>,
    pub hidden_rows: Vec<i32>,
    pub hidden_cols: Vec<i32>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Stats {
    pub sum: f64,
    pub average: Option<f64>,
    pub count: u64,
    pub count_numbers: u64,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// TekSheet features that IronCalc does not model yet, kept per sheet (by stable sheet id)
/// and written into the .xlsx by xlsx_extra.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SheetExtras {
    pub validations: Vec<Validation>,
    pub filter: Option<AutoFilter>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Extras {
    pub sheets: BTreeMap<u32, SheetExtras>,
}

/// One user action = one undo step, however many engine steps it took.
#[derive(Clone, Debug)]
struct Txn {
    steps: u32,
    extras_before: Option<Extras>,
    extras_after: Option<Extras>,
}

/// Formula names that would need the internet. TekSheet refuses them by design.
pub const ONLINE_FUNCTIONS: &[&str] = &["WEBSERVICE", "IMPORTRANGE", "IMPORTDATA", "IMPORTHTML", "IMPORTXML", "IMPORTFEED", "STOCKHISTORY", "IMAGE", "GOOGLEFINANCE", "RTD", "FILTERXML"];

pub struct Book {
    um: UserModel<'static>,
    undo: Vec<Txn>,
    redo: Vec<Txn>,
    pub extras: Extras,
    clipboard: Option<(String, serde_json::Value, u32, (i32, i32, i32, i32), bool)>,
    /// Bumps on every change; lets autosave know when there is something new.
    pub revision: u64,
}

fn s<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn color_hex(c: &Color, um: &UserModel) -> String {
    match c {
        Color::None => String::new(),
        other => um.resolve_color(other),
    }
}

impl Book {
    pub fn new() -> Book {
        let um = UserModel::new_empty("Book1", LOCALE, TIMEZONE, LANGUAGE).expect("IronCalc: new empty workbook");
        Book::from_user_model(um)
    }

    fn from_user_model(um: UserModel<'static>) -> Book {
        Book { um, undo: vec![], redo: vec![], extras: Extras::default(), clipboard: None, revision: 0 }
    }

    pub fn from_model(model: Model<'static>) -> Book {
        Book::from_user_model(UserModel::from_model(model))
    }

    /// Open .xlsx bytes. TekSheet extras (validation, auto-filter) are read back too.
    pub fn from_xlsx_bytes(bytes: &[u8], name: &str) -> Result<Book, String> {
        let fixed = crate::xlsx_extra::normalize_package(bytes).ok().flatten();
        let bytes: &[u8] = fixed.as_deref().unwrap_or(bytes);
        let wb = ironcalc::import::load_from_xlsx_bytes(bytes, name, LOCALE, TIMEZONE).map_err(|e| e.user_message())?;
        let model = Model::from_workbook(wb, LANGUAGE)?;
        let mut book = Book::from_model(model);
        book.um.evaluate();
        let ids: Vec<u32> = book.sheets().iter().map(|s| s.id).collect();
        if let Ok(per_sheet) = crate::xlsx_extra::read_extras(bytes) {
            for (i, ex) in per_sheet.into_iter().enumerate() {
                if let Some(id) = ids.get(i) {
                    if ex != SheetExtras::default() {
                        book.extras.sheets.insert(*id, ex);
                    }
                }
            }
        }
        Ok(book)
    }

    pub fn to_xlsx_bytes(&self) -> Result<Vec<u8>, String> {
        let cur = ironcalc::export::save_xlsx_to_writer(self.um.get_model(), Cursor::new(Vec::new())).map_err(|e| e.to_string())?;
        let raw = cur.into_inner();
        let ids: Vec<u32> = self.sheets().iter().map(|s| s.id).collect();
        let per_sheet: Vec<SheetExtras> = ids.iter().map(|id| self.extras.sheets.get(id).cloned().unwrap_or_default()).collect();
        // IronCalc 0.9.1 reads tab colours but does not write them; we add them back.
        let colors: Vec<String> = self.sheets().into_iter().map(|s| s.color).collect();
        if per_sheet.iter().all(|e| *e == SheetExtras::default()) && colors.iter().all(|c| c.is_empty()) {
            return Ok(raw);
        }
        crate::xlsx_extra::write_extras(&raw, &per_sheet, &colors)
    }

    /// Engine-native bytes (fast, used for the crash-recovery journal).
    pub fn to_internal_bytes(&self) -> Vec<u8> {
        let model = self.um.to_bytes();
        let extras = serde_json::to_vec(&self.extras).unwrap_or_default();
        let mut out = Vec::with_capacity(model.len() + extras.len() + 8);
        out.extend_from_slice(&(extras.len() as u64).to_le_bytes());
        out.extend_from_slice(&extras);
        out.extend_from_slice(&model);
        out
    }

    pub fn from_internal_bytes(bytes: &[u8]) -> Result<Book, String> {
        if bytes.len() < 8 {
            return Err("journal too short".into());
        }
        let n = u64::from_le_bytes(bytes[..8].try_into().map_err(s)?) as usize;
        let extras: Extras = serde_json::from_slice(bytes.get(8..8 + n).ok_or("journal truncated")?).map_err(s)?;
        let um = UserModel::from_bytes(&bytes[8 + n..], LANGUAGE)?;
        let mut b = Book::from_user_model(um);
        b.extras = extras;
        Ok(b)
    }

    pub fn model(&self) -> &Model<'_> {
        self.um.get_model()
    }

    // ---------- transactions & undo ----------

    /// Run an action made of several engine steps as one undo step.
    /// The closure returns how many engine history entries it pushed.
    fn txn<F: FnOnce(&mut Book) -> Result<u32, String>>(&mut self, f: F) -> Result<(), String> {
        self.um.pause_evaluation();
        let res = f(self);
        self.um.resume_evaluation();
        self.um.evaluate();
        let steps = res?;
        if steps > 0 {
            self.push_txn(Txn { steps, extras_before: None, extras_after: None });
        }
        Ok(())
    }

    fn push_txn(&mut self, t: Txn) {
        self.undo.push(t);
        self.redo.clear();
        self.revision += 1;
    }

    fn one<F: FnOnce(&mut UserModel<'static>) -> Result<(), String>>(&mut self, f: F) -> Result<(), String> {
        f(&mut self.um)?;
        self.push_txn(Txn { steps: 1, extras_before: None, extras_after: None });
        Ok(())
    }

    /// Change TekSheet extras (optionally with some engine steps) as one undo step.
    pub(crate) fn extras_txn<F: FnOnce(&mut Book) -> Result<u32, String>>(&mut self, f: F) -> Result<(), String> {
        let before = self.extras.clone();
        self.um.pause_evaluation();
        let res = f(self);
        self.um.resume_evaluation();
        self.um.evaluate();
        match res {
            Ok(steps) => {
                let after = self.extras.clone();
                self.push_txn(Txn { steps, extras_before: Some(before), extras_after: Some(after) });
                Ok(())
            }
            Err(e) => {
                self.extras = before;
                Err(e)
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> Result<bool, String> {
        let Some(t) = self.undo.pop() else { return Ok(false) };
        for _ in 0..t.steps {
            self.um.undo()?;
        }
        if let Some(e) = &t.extras_before {
            self.extras = e.clone();
        }
        self.redo.push(t);
        self.revision += 1;
        Ok(true)
    }

    pub fn redo(&mut self) -> Result<bool, String> {
        let Some(t) = self.redo.pop() else { return Ok(false) };
        for _ in 0..t.steps {
            self.um.redo()?;
        }
        if let Some(e) = &t.extras_after {
            self.extras = e.clone();
        }
        self.undo.push(t);
        self.revision += 1;
        Ok(true)
    }

    // ---------- cells ----------

    pub fn set_input(&mut self, sheet: u32, row: i32, col: i32, text: &str) -> Result<(), String> {
        let text = self.as_typed(sheet, row, col, text);
        self.one(|um| um.set_user_input(sheet, row, col, &text))
    }

    /// Cells formatted as Text (@) keep exactly what was typed, like Excel.
    fn as_typed(&self, sheet: u32, row: i32, col: i32, text: &str) -> String {
        if text.is_empty() || text.starts_with('\'') || text.starts_with('=') {
            return text.to_string();
        }
        match self.um.get_cell_style(sheet, row, col) {
            Ok(st) if st.num_fmt == "@" => format!("'{text}"),
            _ => text.to_string(),
        }
    }

    /// Many cells, one undo step.
    pub fn set_inputs(&mut self, edits: &[(u32, i32, i32, String)]) -> Result<(), String> {
        self.txn(|b| {
            let mut n = 0;
            for (sh, r, c, t) in edits {
                let t = b.as_typed(*sh, *r, *c, t);
                b.um.set_user_input(*sh, *r, *c, &t)?;
                n += 1;
            }
            Ok(n)
        })
    }

    /// Raw input as the user typed it ("=SUM(A1:A3)", "12", "'007").
    pub fn content(&self, sheet: u32, row: i32, col: i32) -> String {
        self.um.get_cell_content(sheet, row, col).unwrap_or_default()
    }

    pub fn formatted(&self, sheet: u32, row: i32, col: i32) -> String {
        self.um.get_formatted_cell_value(sheet, row, col).unwrap_or_default()
    }

    pub fn is_formula(&self, sheet: u32, row: i32, col: i32) -> bool {
        self.content(sheet, row, col).starts_with('=')
    }

    pub fn number(&self, sheet: u32, row: i32, col: i32) -> Option<f64> {
        match self.model().get_cell_value_by_index(sheet, row, col) {
            Ok(ironcalc::base::cell::CellValue::Number(n)) => Some(n),
            _ => None,
        }
    }

    pub fn kind(&self, sheet: u32, row: i32, col: i32) -> u8 {
        if self.cell_exists(sheet, row, col) {
            match self.um.get_cell_type(sheet, row, col) {
                Ok(CellType::Number) => 1,
                Ok(CellType::Text) => 2,
                Ok(CellType::LogicalValue) => 3,
                Ok(CellType::ErrorValue) => 4,
                _ => 2,
            }
        } else {
            0
        }
    }

    fn cell_exists(&self, sheet: u32, row: i32, col: i32) -> bool {
        self.model()
            .workbook
            .worksheet(sheet)
            .ok()
            .and_then(|w| w.sheet_data.cell(row, col).map(|c| !matches!(c.as_ref(), ironcalc::base::types::Cell::EmptyCell { .. })))
            .unwrap_or(false)
    }

    /// Every non-empty cell of a sheet as (row, col), row-major.
    pub fn populated(&self, sheet: u32) -> Vec<(i32, i32)> {
        let Ok(ws) = self.model().workbook.worksheet(sheet) else { return vec![] };
        let mut v: Vec<(i32, i32)> = ws
            .sheet_data
            .cells()
            .filter(|(_, _, c)| !matches!(c.as_ref(), ironcalc::base::types::Cell::EmptyCell { .. }))
            .map(|(r, c, _)| (r, c))
            .collect();
        v.sort_unstable();
        v
    }

    /// Ctrl+Arrow, Excel style: inside a block of data go to its last filled cell, otherwise to the
    /// next filled cell, otherwise to the edge of the sheet. dr/dc is the direction (-1, 0 or 1).
    pub fn jump(&self, sheet: u32, row: i32, col: i32, dr: i32, dc: i32) -> (i32, i32) {
        use std::collections::BTreeSet;
        let Ok(ws) = self.model().workbook.worksheet(sheet) else { return (row, col) };
        let empty = |c: &ironcalc::base::types::Cell| matches!(c, ironcalc::base::types::Cell::EmptyCell { .. });
        let line: BTreeSet<i32> = if dc != 0 {
            ws.sheet_data.cells_in_row(row).into_iter().filter(|(_, c)| !empty(c.as_ref())).map(|(c, _)| c).collect()
        } else {
            ws.sheet_data.rows().into_iter().filter(|r| ws.sheet_data.cell(*r, col).is_some_and(|c| !empty(c.as_ref()))).collect()
        };
        let (cur, step, max) = if dc != 0 { (col, dc.signum(), MAX_COL) } else { (row, dr.signum(), MAX_ROW) };
        if step == 0 {
            return (row, col);
        }
        let target = if line.contains(&cur) && line.contains(&(cur + step)) {
            let mut p = cur;
            while line.contains(&(p + step)) {
                p += step;
            }
            p
        } else if step > 0 {
            line.range(cur + 1..).next().copied().unwrap_or(max)
        } else {
            line.range(..cur).next_back().copied().unwrap_or(1)
        };
        if dc != 0 { (row, target) } else { (target, col) }
    }

    pub fn used_bounds(&self, sheet: u32) -> (i32, i32) {
        self.model().workbook.worksheet(sheet).map(|w| {
            let d = w.dimension();
            (d.max_row, d.max_column)
        }).unwrap_or((1, 1))
    }

    pub fn clear_contents(&mut self, r: Rect) -> Result<(), String> {
        let a = r.area();
        self.one(|um| um.range_clear_contents(&a))
    }

    pub fn clear_all(&mut self, r: Rect) -> Result<(), String> {
        let a = r.area();
        self.one(|um| um.range_clear_all(&a))
    }

    /// Fill a block from its first row (down) or first column (right), Ctrl+D / Ctrl+R and the fill handle.
    pub fn auto_fill(&mut self, source: Rect, to: Rect) -> Result<(), String> {
        let src = source.area();
        let s2 = source.normalized();
        let t = to.normalized();
        if t.row2 > s2.row2 {
            self.one(|um| um.auto_fill_rows(&src, t.row2))
        } else if t.row < s2.row {
            self.one(|um| um.auto_fill_rows(&src, t.row))
        } else if t.col2 > s2.col2 {
            self.one(|um| um.auto_fill_columns(&src, t.col2))
        } else if t.col < s2.col {
            self.one(|um| um.auto_fill_columns(&src, t.col))
        } else {
            Ok(())
        }
    }

    // ---------- clipboard ----------

    /// Copy: returns tab-separated text for the system clipboard (pastes straight into other spreadsheets).
    /// TekSheet also keeps the formulas and styles so pasting back here shifts references like Excel.
    pub fn copy(&mut self, r: Rect, cut: bool) -> Result<String, String> {
        let r = r.normalized();
        self.um.set_selected_sheet(r.sheet)?;
        self.um.set_selected_cell(r.row, r.col)?;
        self.um.set_selected_range(r.row, r.col, r.row2, r.col2)?;
        let clip = self.um.copy_to_clipboard()?;
        let v = serde_json::to_value(&clip).map_err(s)?;
        let csv = v["csv"].as_str().unwrap_or_default().to_string();
        let range = serde_json::from_value::<(i32, i32, i32, i32)>(v["range"].clone()).map_err(s)?;
        self.clipboard = Some((csv.clone(), v["data"].clone(), r.sheet, range, cut));
        Ok(csv)
    }

    /// Paste at the top-left of target. If the text is what we copied, paste formulas+styles; else paste as TSV text.
    pub fn paste(&mut self, target: Rect, text: &str) -> Result<(), String> {
        let t = target.normalized();
        let ours = self.clipboard.as_ref().filter(|c| c.0.trim() == text.trim().replace("\r\n", "\n")).cloned();
        if let Some((_, data, sheet, range, cut)) = ours {
            let data: ClipboardData = serde_json::from_value(data).map_err(s)?;
            self.um.set_selected_sheet(t.sheet)?;
            self.um.set_selected_cell(t.row, t.col)?;
            self.um.set_selected_range(t.row, t.col, t.row, t.col)?;
            self.one(|um| um.paste_from_clipboard(sheet, range, &data, cut))?;
            if cut {
                self.clipboard = None;
            }
            Ok(())
        } else {
            let text = text.replace("\r\n", "\n");
            let text = text.strip_suffix('\n').unwrap_or(&text).to_string();
            let a = t.area();
            self.um.set_selected_sheet(t.sheet)?;
            self.um.set_selected_cell(t.row, t.col)?;
            self.one(|um| um.paste_csv_string(&a, &text))
        }
    }

    // ---------- view ----------

    pub fn viewport(&self, r: Rect) -> Viewport {
        let r = r.normalized();
        let mut styles: Vec<DrawStyle> = vec![DrawStyle::default()];
        let mut index: HashMap<DrawStyle, usize> = HashMap::new();
        index.insert(DrawStyle::default(), 0);
        let mut cells = Vec::new();
        let default = Style::default();
        // The sheet's own default look (font size, theme text colour) counts as "plain".
        let plain = self.um.get_cell_style(r.sheet, MAX_ROW, MAX_COL).map(|st| self.draw_style(&st)).unwrap_or_default();
        for row in r.row..=r.row2 {
            for col in r.col..=r.col2 {
                let ext = self.um.get_extended_cell_style(r.sheet, row, col).ok();
                let style = ext.as_ref().map(|e| &e.style).unwrap_or(&default);
                let mut ds = self.draw_style(style);
                // The workbook's default text colour means "theme text" so it stays readable on dark glass.
                if ds.color == plain.color {
                    ds.color = String::new();
                }
                if ds.sz == plain.sz {
                    ds.sz = 0;
                }
                let k = self.kind(r.sheet, row, col);
                let bar = ext.as_ref().and_then(|e| e.data_bar.as_ref()).map(|d| (d.value, color_hex(&d.positive_color, &self.um)));
                if k == 0 && ds == DrawStyle::default() && bar.is_none() {
                    continue;
                }
                let id = *index.entry(ds.clone()).or_insert_with(|| {
                    styles.push(ds);
                    styles.len() - 1
                });
                let v = if k == 0 { String::new() } else { self.formatted(r.sheet, row, col) };
                cells.push(CellView { r: row, c: col, v, k, s: id, bar });
            }
        }
        let merges = self
            .um
            .get_merged_cells(r.sheet)
            .unwrap_or_default()
            .into_iter()
            .map(|m| Merge { row: m.row, col: m.column, row2: m.row + m.height - 1, col2: m.column + m.width - 1 })
            .collect();
        Viewport { sheet: r.sheet, cells, styles, merges }
    }

    fn draw_style(&self, st: &Style) -> DrawStyle {
        let f = &st.font;
        let border = |b: &Option<BorderItem>| -> String {
            b.as_ref().map(|i| format!("{} {}", i.style, { let c = color_hex(&i.color, &self.um); if c.is_empty() { "#000000".to_string() } else { c } })).unwrap_or_default()
        };
        let (h, v, wrap) = match &st.alignment {
            Some(a) => (
                match a.horizontal { HorizontalAlignment::General => String::new(), ref x => format!("{x}") },
                match a.vertical { VerticalAlignment::Bottom => String::new(), ref x => format!("{x}") },
                a.wrap_text,
            ),
            None => (String::new(), String::new(), false),
        };
        DrawStyle {
            b: f.b,
            i: f.i,
            u: f.u,
            strike: f.strike,
            sz: if f.sz == 13 { 0 } else { f.sz },
            color: color_hex(&f.color, &self.um),
            fill: color_hex(&st.fill.color, &self.um),
            h,
            v,
            wrap,
            borders: [border(&st.border.top), border(&st.border.right), border(&st.border.bottom), border(&st.border.left)],
            num_fmt: if st.num_fmt == "general" || st.num_fmt == "General" { String::new() } else { st.num_fmt.clone() },
        }
    }

    pub fn cell_style(&self, sheet: u32, row: i32, col: i32) -> DrawStyle {
        self.um.get_cell_style(sheet, row, col).map(|st| self.draw_style(&st)).unwrap_or_default()
    }

    pub fn sheets(&self) -> Vec<SheetInfo> {
        let props = self.um.get_worksheets_properties();
        props
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let i = i as u32;
                let (max_row, max_col) = self.used_bounds(i);
                SheetInfo {
                    index: i,
                    id: p.sheet_id,
                    name: p.name.clone(),
                    hidden: p.state != "visible",
                    color: color_hex(&p.color, &self.um),
                    frozen_rows: self.um.get_frozen_rows_count(i).unwrap_or(0),
                    frozen_cols: self.um.get_frozen_columns_count(i).unwrap_or(0),
                    max_row,
                    max_col,
                }
            })
            .collect()
    }

    pub fn sheet_id(&self, sheet: u32) -> Option<u32> {
        self.um.get_worksheets_properties().get(sheet as usize).map(|p| p.sheet_id)
    }

    pub fn layout(&self, sheet: u32) -> Result<SheetLayout, String> {
        let ws = self.model().workbook.worksheet(sheet)?;
        let mut cols = Vec::new();
        let mut hidden_cols = Vec::new();
        for c in &ws.cols {
            for col in c.min..=c.max.min(MAX_COL) {
                if c.custom_width {
                    cols.push((col, self.um.get_column_width(sheet, col)?));
                }
                if c.hidden {
                    hidden_cols.push(col);
                }
                if col - c.min > 2000 {
                    break;
                }
            }
        }
        let mut rows = Vec::new();
        let mut hidden_rows = Vec::new();
        for r in &ws.rows {
            if r.custom_height {
                rows.push((r.r, self.um.get_row_height(sheet, r.r)?));
            }
            if r.hidden {
                hidden_rows.push(r.r);
            }
        }
        Ok(SheetLayout {
            sheet,
            default_col_width: 90.0,
            default_row_height: 25.0,
            cols,
            rows,
            hidden_rows,
            hidden_cols,
        })
    }

    pub fn col_width(&self, sheet: u32, col: i32) -> f64 {
        self.um.get_column_width(sheet, col).unwrap_or(90.0)
    }
    pub fn row_height(&self, sheet: u32, row: i32) -> f64 {
        self.um.get_row_height(sheet, row).unwrap_or(25.0)
    }
    pub fn row_hidden(&self, sheet: u32, row: i32) -> bool {
        self.model().workbook.worksheet(sheet).map(|w| w.rows.iter().any(|r| r.r == row && r.hidden)).unwrap_or(false)
    }

    // ---------- structure & format ----------

    pub fn set_col_width(&mut self, sheet: u32, col: i32, col2: i32, width: f64) -> Result<(), String> {
        self.one(|um| um.set_columns_width(sheet, col, col2, width.max(4.0)))
    }
    pub fn set_row_height(&mut self, sheet: u32, row: i32, row2: i32, height: f64) -> Result<(), String> {
        self.one(|um| um.set_rows_height(sheet, row, row2, height.max(4.0)))
    }
    pub fn set_rows_hidden(&mut self, sheet: u32, row: i32, row2: i32, hidden: bool) -> Result<(), String> {
        self.one(|um| um.set_rows_hidden(sheet, row, row2, hidden))
    }
    pub(crate) fn raw_rows_hidden(&mut self, sheet: u32, row: i32, row2: i32, hidden: bool) -> Result<(), String> {
        self.um.set_rows_hidden(sheet, row, row2, hidden)
    }
    pub(crate) fn raw_set_input(&mut self, sheet: u32, row: i32, col: i32, text: &str) -> Result<(), String> {
        self.um.set_user_input(sheet, row, col, text)
    }
    pub(crate) fn raw_undo(&mut self) -> Result<(), String> {
        self.um.undo()
    }
    pub(crate) fn evaluate(&mut self) {
        self.um.evaluate()
    }

    /// Style paths: font.b, font.i, font.u, font.strike, font.size, font.color, fill.color,
    /// num_fmt, alignment.horizontal, alignment.vertical, alignment.wrap_text.
    pub fn set_style(&mut self, r: Rect, path: &str, value: &str) -> Result<(), String> {
        let a = r.area();
        self.one(|um| um.update_range_style(&a, path, value))
    }

    /// kind: All, Inner, Outer, Top, Right, Bottom, Left, None. style: thin, medium, thick, double, dotted.
    pub fn set_border(&mut self, r: Rect, kind: &str, style: &str, color: &str) -> Result<(), String> {
        let a = r.area();
        let v = serde_json::json!({ "item": { "style": style, "color": color }, "type": kind });
        let ba: BorderArea = serde_json::from_value(v).map_err(|e| format!("bad border: {e}"))?;
        self.one(|um| um.set_area_with_border(&a, &ba))
    }

    pub fn merge(&mut self, r: Rect) -> Result<(), String> {
        let a = r.area();
        self.one(|um| um.merge_cells(&a))
    }
    pub fn unmerge(&mut self, r: Rect) -> Result<(), String> {
        let a = r.area();
        self.one(|um| um.unmerge_cells(&a))
    }

    pub fn freeze(&mut self, sheet: u32, rows: i32, cols: i32) -> Result<(), String> {
        self.txn(|b| {
            b.um.set_frozen_rows_count(sheet, rows.max(0))?;
            b.um.set_frozen_columns_count(sheet, cols.max(0))?;
            Ok(2)
        })
    }

    pub fn add_conditional_format(&mut self, sheet: u32, range: &str, rule_json: &serde_json::Value) -> Result<(), String> {
        let rule: CfRuleInput = serde_json::from_value(rule_json.clone()).map_err(|e| format!("bad rule: {e}"))?;
        self.one(|um| um.add_conditional_formatting(sheet, range, rule).map(|_| ()))
    }

    pub fn conditional_formats(&self, sheet: u32) -> serde_json::Value {
        self.model()
            .workbook
            .worksheet(sheet)
            .map(|w| serde_json::to_value(&w.conditional_formatting).unwrap_or_default())
            .unwrap_or_default()
    }

    pub fn delete_conditional_format(&mut self, sheet: u32, index: u32) -> Result<(), String> {
        self.one(|um| um.delete_conditional_formatting(sheet, index))
    }

    pub fn insert_rows(&mut self, sheet: u32, row: i32, n: i32) -> Result<(), String> {
        self.one(|um| um.insert_rows(sheet, row, n))
    }
    pub fn delete_rows(&mut self, sheet: u32, row: i32, n: i32) -> Result<(), String> {
        self.one(|um| um.delete_rows(sheet, row, n))
    }
    pub fn insert_cols(&mut self, sheet: u32, col: i32, n: i32) -> Result<(), String> {
        self.one(|um| um.insert_columns(sheet, col, n))
    }
    pub fn delete_cols(&mut self, sheet: u32, col: i32, n: i32) -> Result<(), String> {
        self.one(|um| um.delete_columns(sheet, col, n))
    }

    // ---------- sheets ----------

    pub fn add_sheet(&mut self) -> Result<(), String> {
        self.one(|um| um.new_sheet())
    }
    pub fn rename_sheet(&mut self, sheet: u32, name: &str) -> Result<(), String> {
        self.one(|um| um.rename_sheet(sheet, name))
    }
    pub fn delete_sheet(&mut self, sheet: u32) -> Result<(), String> {
        self.one(|um| um.delete_sheet(sheet))
    }
    pub fn duplicate_sheet(&mut self, sheet: u32) -> Result<(), String> {
        self.one(|um| um.duplicate_sheet(sheet))
    }
    pub fn move_sheet(&mut self, sheet: u32, to: u32) -> Result<(), String> {
        self.one(|um| um.move_sheet(sheet, to))
    }
    pub fn set_sheet_color(&mut self, sheet: u32, color: &str) -> Result<(), String> {
        let c = if color.is_empty() { Color::None } else { Color::Rgb(color.to_string()) };
        self.one(|um| um.set_sheet_color(sheet, &c))
    }
    pub fn set_sheet_hidden(&mut self, sheet: u32, hidden: bool) -> Result<(), String> {
        self.one(|um| if hidden { um.hide_sheet(sheet) } else { um.unhide_sheet(sheet) })
    }
    pub fn sheet_state(&self, sheet: u32) -> Option<SheetState> {
        self.model().workbook.worksheets.get(sheet as usize).map(|w| w.state.clone())
    }

    // ---------- formulas ----------

    pub fn defined_names(&self) -> Vec<(String, Option<u32>, String)> {
        self.um.get_defined_name_list()
    }
    pub fn add_defined_name(&mut self, name: &str, scope: Option<u32>, formula: &str) -> Result<(), String> {
        self.one(|um| um.new_defined_name(name, scope, formula))
    }

    /// F4: cycle $ anchors of the reference under the cursor.
    pub fn cycle_reference(&self, text: &str, start: usize, end: usize) -> Result<(String, i32, i32), String> {
        self.um.cycle_reference(text, start, end)
    }

    /// Cells whose value is a circular-reference error. Scans at most limit populated cells per sheet.
    pub fn circular_cells(&self, limit: usize) -> Vec<(u32, i32, i32)> {
        let mut out = Vec::new();
        for sh in 0..self.sheets().len() as u32 {
            for (r, c) in self.populated(sh).into_iter().take(limit) {
                if self.kind(sh, r, c) == 4 {
                    let v = self.formatted(sh, r, c);
                    if v == "#CIRC!" {
                        out.push((sh, r, c));
                    }
                }
            }
        }
        out
    }

    pub fn stats(&self, r: Rect) -> Stats {
        let r = r.normalized();
        let mut st = Stats::default();
        let Ok(ws) = self.model().workbook.worksheet(r.sheet) else { return st };
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        for (row, col, cell) in ws.sheet_data.cells() {
            if !r.contains(row, col) || matches!(cell.as_ref(), ironcalc::base::types::Cell::EmptyCell { .. }) {
                continue;
            }
            st.count += 1;
            if let Some(n) = self.number(r.sheet, row, col) {
                st.count_numbers += 1;
                st.sum += n;
                min = min.min(n);
                max = max.max(n);
            }
        }
        if st.count_numbers > 0 {
            st.average = Some(st.sum / st.count_numbers as f64);
            st.min = Some(min);
            st.max = Some(max);
        }
        st
    }

    pub fn names_online_function(text: &str) -> Option<&'static str> {
        if !text.starts_with('=') {
            return None;
        }
        let up = text.to_ascii_uppercase();
        ONLINE_FUNCTIONS.iter().copied().find(|f| {
            up.match_indices(f).any(|(i, _)| {
                let before_ok = i == 0 || !up.as_bytes()[i - 1].is_ascii_alphanumeric() && up.as_bytes()[i - 1] != b'.';
                let after = up[i + f.len()..].trim_start();
                before_ok && after.starts_with('(')
            })
        })
    }
}

impl Default for Book {
    fn default() -> Self {
        Book::new()
    }
}
