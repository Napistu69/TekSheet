//! Behaviour tests for the TekSheet core, written from the user's point of view.
use std::collections::BTreeMap;

use teksheet_core::csvio::{self, ColType, ExportOptions, ImportOptions};
use teksheet_core::data::{self, AutoFilter, ColumnFilter, FindOptions, Rule, SortKey, Validation};
use teksheet_core::diagnose::add_parts;
use teksheet_core::engine::{col_name, parse_a1, parse_range, Book, Rect};
use teksheet_core::{fidelity, files, functions, snapshots};

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("teksheet-core-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn book_with(cells: &[(i32, i32, &str)]) -> Book {
    let mut b = Book::new();
    let edits: Vec<_> = cells.iter().map(|(r, c, t)| (0u32, *r, *c, t.to_string())).collect();
    b.set_inputs(&edits).unwrap();
    b
}

fn rule(range: Rect, rule: Rule) -> Validation {
    Validation { range, rule, allow_blank: true, input_title: String::new(), input_message: String::new(), error_title: String::new(), error_message: String::new(), error_style: "stop".into() }
}

// ---------- addresses ----------

#[test]
fn a1_addresses_round_trip() {
    assert_eq!(col_name(1), "A");
    assert_eq!(col_name(26), "Z");
    assert_eq!(col_name(27), "AA");
    assert_eq!(col_name(16384), "XFD");
    assert_eq!(parse_a1("$B$7"), Some((7, 2)));
    assert_eq!(parse_a1("XFD1048576"), Some((1_048_576, 16_384)));
    assert_eq!(parse_a1("A0"), None);
    assert_eq!(parse_range("Sheet2!C3:A1", 1).unwrap().a1(), "A1:C3");
}

// ---------- formulas ----------

#[test]
fn excel_error_set_is_reported() {
    let mut b = Book::new();
    let cases = [("=1/0", "#DIV/0!"), ("=NA()", "#N/A"), ("=FOO()", "#NAME?"), ("=SQRT(-1)", "#NUM!"), ("=\"a\"+1", "#VALUE!")];
    for (i, (f, want)) in cases.iter().enumerate() {
        b.set_input(0, i as i32 + 1, 1, f).unwrap();
        assert_eq!(b.formatted(0, i as i32 + 1, 1), *want, "{f}");
        assert_eq!(b.kind(0, i as i32 + 1, 1), 4);
    }
}

#[test]
fn dynamic_arrays_spill_and_collide() {
    let mut b = book_with(&[(1, 1, "3"), (2, 1, "1"), (3, 1, "2")]);
    b.set_input(0, 1, 3, "=SORT(A1:A3)").unwrap();
    assert_eq!((b.formatted(0, 1, 3), b.formatted(0, 3, 3)), ("1".into(), "3".into()));
    b.set_input(0, 2, 5, "x").unwrap();
    b.set_input(0, 1, 5, "=SEQUENCE(3)").unwrap();
    assert_eq!(b.formatted(0, 1, 5), "#SPILL!");
}

#[test]
fn circular_reference_is_found_not_hung() {
    let mut b = book_with(&[(1, 1, "=A2"), (2, 1, "=A1")]);
    let circ = b.circular_cells(1000);
    assert!(!circ.is_empty());
    b.set_input(0, 2, 1, "5").unwrap();
    assert!(b.circular_cells(1000).is_empty());
    assert_eq!(b.formatted(0, 1, 1), "5");
}

#[test]
fn online_functions_are_refused_by_design() {
    for f in ["=WEBSERVICE(\"https://x\")", "=importrange(\"a\",\"b\")", "=1+STOCKHISTORY(\"X\",1)"] {
        assert!(Book::names_online_function(f).is_some(), "{f}");
    }
    assert_eq!(Book::names_online_function("=SUM(A1)"), None);
    assert_eq!(Book::names_online_function("WEBSERVICE(1)"), None, "plain text is not a formula");
}

#[test]
fn catalog_has_every_engine_function_and_help_names_are_real() {
    let cat = functions::catalog();
    assert_eq!(cat.len(), 497);
    assert!(functions::help_without_engine().is_empty(), "{:?}", functions::help_without_engine());
    for n in ["XLOOKUP", "SUMIFS", "IFERROR", "INDEX", "MATCH", "FILTER", "LAMBDA", "TEXTSPLIT"] {
        assert!(cat.iter().any(|f| f.name == n), "{n}");
    }
    // Every catalog name is known to the engine (calling it never gives #NAME?).
    let mut b = Book::new();
    let edits: Vec<_> = cat.iter().enumerate().map(|(i, f)| (0u32, i as i32 + 1, 1, format!("={}()", f.name))).collect();
    b.set_inputs(&edits).unwrap();
    let unknown: Vec<&str> = cat.iter().enumerate().filter(|(i, _)| b.formatted(0, *i as i32 + 1, 1) == "#NAME?").map(|(_, f)| f.name.as_str()).collect();
    assert!(unknown.is_empty(), "engine does not know: {unknown:?}");
}

// ---------- undo / redo ----------

#[test]
fn undo_redo_is_one_step_per_action() {
    let mut b = Book::new();
    b.set_input(0, 1, 1, "1").unwrap();
    b.set_inputs(&[(0, 2, 1, "2".into()), (0, 3, 1, "3".into()), (0, 4, 1, "=SUM(A1:A3)".into())]).unwrap();
    assert_eq!(b.formatted(0, 4, 1), "6");
    b.undo().unwrap();
    assert_eq!(b.formatted(0, 2, 1), "");
    assert_eq!(b.formatted(0, 1, 1), "1");
    b.redo().unwrap();
    assert_eq!(b.formatted(0, 4, 1), "6");
    b.undo().unwrap();
    b.undo().unwrap();
    assert!(!b.can_undo());
    assert_eq!(b.formatted(0, 1, 1), "");
    assert!(!b.undo().unwrap());
}

#[test]
fn new_action_clears_redo() {
    let mut b = Book::new();
    b.set_input(0, 1, 1, "a").unwrap();
    b.undo().unwrap();
    assert!(b.can_redo());
    b.set_input(0, 1, 1, "b").unwrap();
    assert!(!b.can_redo());
}

#[test]
fn filter_and_validation_changes_undo_too() {
    let mut b = book_with(&[(1, 1, "N"), (2, 1, "1"), (3, 1, "9")]);
    let mut cols = BTreeMap::new();
    cols.insert(1, ColumnFilter::Condition { op: "gt".into(), value: "5".into() });
    data::apply_filter(&mut b, AutoFilter { range: Rect { sheet: 0, row: 1, col: 1, row2: 3, col2: 1 }, columns: cols }).unwrap();
    assert!(b.row_hidden(0, 2));
    b.undo().unwrap();
    assert!(!b.row_hidden(0, 2));
    assert!(b.extras.sheets.values().all(|e| e.filter.is_none()));
    data::set_validation(&mut b, rule(Rect::cell(0, 5, 1), Rule::TextLength { op: "lessThanOrEqual".into(), a: "3".into(), b: None })).unwrap();
    assert_eq!(data::validations_for(&b, 0).len(), 1);
    b.undo().unwrap();
    assert!(data::validations_for(&b, 0).is_empty());
    b.redo().unwrap();
    assert_eq!(data::validations_for(&b, 0).len(), 1);
}

// ---------- clipboard ----------

#[test]
fn copy_gives_tsv_and_paste_back_shifts_references() {
    let mut b = book_with(&[(1, 1, "1"), (2, 1, "2"), (1, 2, "=A1*10")]);
    let tsv = b.copy(Rect::cell(0, 1, 2), false).unwrap();
    assert_eq!(tsv, "10");
    b.paste(Rect::cell(0, 2, 2), &tsv).unwrap();
    assert_eq!(b.content(0, 2, 2), "=A2*10");
    assert_eq!(b.formatted(0, 2, 2), "20");
}

#[test]
fn paste_of_outside_tsv_fills_a_block_as_one_step() {
    let mut b = Book::new();
    b.paste(Rect::cell(0, 3, 2), "a\tb\r\n1\t2\r\n").unwrap();
    assert_eq!(b.formatted(0, 3, 2), "a");
    assert_eq!(b.formatted(0, 4, 3), "2");
    b.undo().unwrap();
    assert_eq!(b.formatted(0, 4, 3), "");
}

// ---------- formatting & structure ----------

#[test]
fn formatting_shows_up_in_the_viewport() {
    let mut b = book_with(&[(1, 1, "1234.5"), (2, 1, "0.25"), (3, 1, "hi")]);
    let a1 = Rect::cell(0, 1, 1);
    b.set_style(a1, "font.b", "true").unwrap();
    b.set_style(a1, "font.i", "true").unwrap();
    b.set_style(a1, "fill.color", "#FFEE00").unwrap();
    b.set_style(a1, "num_fmt", "$#,##0.00").unwrap();
    b.set_style(Rect::cell(0, 2, 1), "num_fmt", "0%").unwrap();
    b.set_style(Rect::cell(0, 3, 1), "alignment.horizontal", "center").unwrap();
    b.set_style(Rect::cell(0, 3, 1), "alignment.wrap_text", "true").unwrap();
    b.set_border(Rect { sheet: 0, row: 5, col: 1, row2: 6, col2: 2 }, "All", "thin", "#112233").unwrap();
    let vp = b.viewport(Rect { sheet: 0, row: 1, col: 1, row2: 6, col2: 2 });
    let get = |r, c| vp.cells.iter().find(|x| x.r == r && x.c == c).unwrap();
    let s1 = &vp.styles[get(1, 1).s];
    assert!(s1.b && s1.i);
    assert_eq!(s1.fill.to_lowercase(), "#ffee00");
    assert_eq!(get(1, 1).v, "$1,234.50");
    assert_eq!(get(2, 1).v, "25%");
    let s3 = &vp.styles[get(3, 1).s];
    assert_eq!(s3.h, "center");
    assert!(s3.wrap);
    let s5 = &vp.styles[get(5, 1).s];
    assert!(s5.borders.iter().all(|x| x.starts_with("thin")), "{:?}", s5.borders);
}

#[test]
fn number_formats_cover_the_common_kinds() {
    let mut b = book_with(&[(1, 1, "1234.567")]);
    let a = Rect::cell(0, 1, 1);
    for (fmt, want) in [("0.00", "1234.57"), ("#,##0", "1,235"), ("0.00E+00", "1.23E+03"), ("$#,##0.00", "$1,234.57"), ("_($* #,##0.00_)", " $ 1,234.57 ")] {
        b.set_style(a, "num_fmt", fmt).unwrap();
        assert_eq!(b.formatted(0, 1, 1), want, "{fmt}");
    }
    b.set_input(0, 2, 1, "46000").unwrap();
    b.set_style(Rect::cell(0, 2, 1), "num_fmt", "yyyy-mm-dd").unwrap();
    assert_eq!(b.formatted(0, 2, 1), "2025-12-09");
    b.set_input(0, 3, 1, "0.75").unwrap();
    b.set_style(Rect::cell(0, 3, 1), "num_fmt", "hh:mm").unwrap();
    assert_eq!(b.formatted(0, 3, 1), "18:00");
    // Text format: what you type stays exactly as typed.
    b.set_style(Rect::cell(0, 4, 1), "num_fmt", "@").unwrap();
    b.set_input(0, 4, 1, "00123").unwrap();
    assert_eq!((b.formatted(0, 4, 1), b.kind(0, 4, 1)), ("00123".into(), 2));
}

#[test]
fn conditional_formatting_value_rule_and_data_bar() {
    let mut b = book_with(&[(1, 1, "1"), (2, 1, "5"), (3, 1, "10")]);
    let rule = serde_json::json!({"type": "CellIs", "operator": "GreaterThan", "formula": "4", "formula2": null, "format": {"font": null, "fill": {"color": "#FF0000"}, "border": null, "num_fmt": null, "alignment": null}, "stop_if_true": false});
    b.add_conditional_format(0, "A1:A3", &rule).unwrap();
    let bar = serde_json::json!({"type": "DataBar", "min": null, "max": null, "positive_color": "#638EC6", "negative_color": "#FF0000", "is_gradient": false, "show_value": true});
    b.add_conditional_format(0, "A1:A3", &bar).unwrap();
    let vp = b.viewport(Rect { sheet: 0, row: 1, col: 1, row2: 3, col2: 1 });
    let fill = |r: i32| vp.styles[vp.cells.iter().find(|c| c.r == r).unwrap().s].fill.to_lowercase();
    assert_eq!(fill(1), "");
    assert_eq!(fill(3), "#ff0000");
    let bar3 = vp.cells.iter().find(|c| c.r == 3).unwrap().bar.clone().unwrap();
    assert!(bar3.0 > 0.9);
    assert_eq!(b.conditional_formats(0).as_array().unwrap().len(), 2);
}

#[test]
fn sheets_add_rename_duplicate_move_hide_delete() {
    let mut b = book_with(&[(1, 1, "x")]);
    b.add_sheet().unwrap();
    b.rename_sheet(1, "Data").unwrap();
    b.duplicate_sheet(0).unwrap();
    assert_eq!(b.sheets().len(), 3);
    let names: Vec<String> = b.sheets().iter().map(|s| s.name.clone()).collect();
    assert!(names.contains(&"Data".to_string()));
    b.move_sheet(1, 0).unwrap();
    b.set_sheet_color(0, "#E5573B").unwrap();
    assert_eq!(b.sheets()[0].color.to_lowercase(), "#e5573b");
    b.set_sheet_hidden(2, true).unwrap();
    assert!(b.sheets()[2].hidden);
    b.set_sheet_hidden(2, false).unwrap();
    b.delete_sheet(2).unwrap();
    assert_eq!(b.sheets().len(), 2);
}

#[test]
fn insert_rows_moves_formulas() {
    let mut b = book_with(&[(1, 1, "2"), (2, 1, "=A1*2")]);
    b.insert_rows(0, 1, 2).unwrap();
    assert_eq!(b.content(0, 4, 1), "=A3*2");
    assert_eq!(b.formatted(0, 4, 1), "4");
}

#[test]
fn freeze_merge_and_sizes() {
    let mut b = Book::new();
    b.freeze(0, 2, 1).unwrap();
    assert_eq!((b.sheets()[0].frozen_rows, b.sheets()[0].frozen_cols), (2, 1));
    b.merge(Rect { sheet: 0, row: 1, col: 1, row2: 2, col2: 3 }).unwrap();
    b.unmerge(Rect::cell(0, 1, 1)).unwrap();
    assert!(b.viewport(Rect { sheet: 0, row: 1, col: 1, row2: 3, col2: 3 }).merges.is_empty());
    b.set_col_width(0, 2, 3, 140.0).unwrap();
    b.set_row_height(0, 4, 4, 40.0).unwrap();
    let l = b.layout(0).unwrap();
    assert!(l.cols.contains(&(2, 140.0)) && l.cols.contains(&(3, 140.0)));
    assert!(l.rows.contains(&(4, 40.0)));
}

#[test]
fn fill_down_continues_a_series() {
    let mut b = book_with(&[(1, 1, "1"), (2, 1, "2")]);
    b.auto_fill(Rect { sheet: 0, row: 1, col: 1, row2: 2, col2: 1 }, Rect { sheet: 0, row: 1, col: 1, row2: 5, col2: 1 }).unwrap();
    assert_eq!(b.formatted(0, 5, 1), "5");
}

#[test]
fn status_bar_stats_ignore_text() {
    let b = book_with(&[(1, 1, "2"), (2, 1, "x"), (3, 1, "4"), (4, 1, "=A1+A3")]);
    let s = b.stats(Rect { sheet: 0, row: 1, col: 1, row2: 10, col2: 1 });
    assert_eq!((s.sum, s.count, s.count_numbers, s.min, s.max, s.average), (12.0, 4, 3, Some(2.0), Some(6.0), Some(4.0)));
}

// ---------- sort / filter ----------

#[test]
fn multi_column_sort_is_stable_with_header() {
    let mut b = book_with(&[(1, 1, "Team"), (1, 2, "Pts"), (2, 1, "b"), (2, 2, "1"), (3, 1, "a"), (3, 2, "1"), (4, 1, "b"), (4, 2, "3"), (5, 1, "a"), (5, 2, "2")]);
    let r = Rect { sheet: 0, row: 1, col: 1, row2: 5, col2: 2 };
    data::sort_range(&mut b, r, &[SortKey { col: 1, ascending: true }, SortKey { col: 2, ascending: false }], true).unwrap();
    let rows: Vec<(String, String)> = (2..=5).map(|i| (b.formatted(0, i, 1), b.formatted(0, i, 2))).collect();
    assert_eq!(rows, [("a", "2"), ("a", "1"), ("b", "3"), ("b", "1")].map(|(x, y)| (x.to_string(), y.to_string())));
    assert_eq!(b.formatted(0, 1, 1), "Team");
}

#[test]
fn sort_puts_blanks_last_both_ways() {
    let mut b = book_with(&[(1, 1, "3"), (3, 1, "1"), (4, 1, "2")]);
    let r = Rect { sheet: 0, row: 1, col: 1, row2: 4, col2: 1 };
    data::sort_range(&mut b, r, &[SortKey { col: 1, ascending: false }], false).unwrap();
    let v: Vec<String> = (1..=4).map(|i| b.formatted(0, i, 1)).collect();
    assert_eq!(v, ["3", "2", "1", ""]);
}

#[test]
fn filter_by_values_and_text_conditions() {
    let mut b = book_with(&[(1, 1, "Kind"), (2, 1, "Fruit"), (3, 1, "Veg"), (4, 1, "Fruit"), (5, 1, "Nut")]);
    let r = Rect { sheet: 0, row: 1, col: 1, row2: 5, col2: 1 };
    assert_eq!(data::distinct_values(&b, r, 1), ["Fruit", "Nut", "Veg"]);
    let mut cols = BTreeMap::new();
    cols.insert(1, ColumnFilter::Values { values: vec!["Fruit".into(), "Nut".into()] });
    data::apply_filter(&mut b, AutoFilter { range: r, columns: cols }).unwrap();
    assert_eq!((2..=5).map(|i| b.row_hidden(0, i)).collect::<Vec<_>>(), [false, true, false, false]);
    let mut cols = BTreeMap::new();
    cols.insert(1, ColumnFilter::Condition { op: "begins".into(), value: "v".into() });
    data::apply_filter(&mut b, AutoFilter { range: r, columns: cols }).unwrap();
    assert_eq!((2..=5).map(|i| b.row_hidden(0, i)).collect::<Vec<_>>(), [true, false, true, true]);
    data::clear_filter(&mut b, 0).unwrap();
    assert!((2..=5).all(|i| !b.row_hidden(0, i)));
}

// ---------- validation ----------

#[test]
fn list_validation_from_values_and_range() {
    let mut b = book_with(&[(1, 5, "Red"), (2, 5, "Green")]);
    data::set_validation(&mut b, rule(Rect::cell(0, 1, 1), Rule::List { values: vec!["Yes".into(), "No".into()], source: None })).unwrap();
    data::set_validation(&mut b, rule(Rect::cell(0, 2, 1), Rule::List { values: vec![], source: Some("=$E$1:$E$2".into()) })).unwrap();
    assert!(data::check_input(&mut b, 0, 1, 1, "yes").unwrap().ok);
    assert!(!data::check_input(&mut b, 0, 1, 1, "Maybe").unwrap().ok);
    assert!(data::check_input(&mut b, 0, 2, 1, "Green").unwrap().ok);
    assert!(!data::check_input(&mut b, 0, 2, 1, "Blue").unwrap().ok);
    assert_eq!(data::list_values(&b, 0, &data::validation_at(&b, 0, 2, 1).unwrap().rule), ["Red", "Green"]);
    assert!(data::check_input(&mut b, 0, 9, 9, "anything").is_none());
}

#[test]
fn number_date_length_and_custom_rules() {
    let mut b = book_with(&[(1, 3, "100")]);
    data::set_validation(&mut b, rule(Rect::cell(0, 1, 1), Rule::Decimal { op: "greaterThan".into(), a: "0.5".into(), b: None })).unwrap();
    data::set_validation(&mut b, rule(Rect::cell(0, 2, 1), Rule::Date { op: "between".into(), a: "2026-01-01".into(), b: Some("2026-12-31".into()) })).unwrap();
    data::set_validation(&mut b, rule(Rect::cell(0, 3, 1), Rule::TextLength { op: "equal".into(), a: "5".into(), b: None })).unwrap();
    data::set_validation(&mut b, rule(Rect::cell(0, 4, 1), Rule::Custom { formula: "=A4<C1".into() })).unwrap();
    let mut ok = |r: i32, v: &str| data::check_input(&mut b, 0, r, 1, v).unwrap().ok;
    assert!(ok(1, "0.6") && !ok(1, "0.4") && !ok(1, "abc"));
    assert!(ok(2, "2026-06-01") && !ok(2, "2025-12-31"));
    assert!(ok(3, "abcde") && !ok(3, "abc"));
    assert!(ok(4, "99") && !ok(4, "101"));
    // The custom check leaves no trace: the cell and the undo history are untouched.
    assert_eq!(b.formatted(0, 4, 1), "");
    assert_eq!(b.formatted(0, 1_048_576, 16_384), "");
}

#[test]
fn whole_number_rule_message_and_style() {
    let mut b = Book::new();
    let mut v = rule(Rect::cell(0, 1, 1), Rule::Whole { op: "between".into(), a: "1".into(), b: Some("5".into()) });
    v.error_message = "1 to 5 please".into();
    v.error_style = "warning".into();
    data::set_validation(&mut b, v).unwrap();
    let o = data::check_input(&mut b, 0, 1, 1, "2.5").unwrap();
    assert!(!o.ok);
    assert_eq!((o.style.as_str(), o.message.as_str()), ("warning", "1 to 5 please"));
}

// ---------- find & replace ----------

#[test]
fn find_with_case_whole_cell_regex_and_formulas() {
    let mut b = book_with(&[(1, 1, "Apple"), (2, 1, "apple pie"), (3, 1, "=SUM(1,2)")]);
    b.add_sheet().unwrap();
    b.set_input(1, 1, 1, "APPLE").unwrap();
    let f = |o: FindOptions, b: &Book| data::find_all(b, &o).unwrap().len();
    let base = FindOptions { query: "apple".into(), ..Default::default() };
    assert_eq!(f(base.clone(), &b), 3);
    assert_eq!(f(FindOptions { case_sensitive: true, ..base.clone() }, &b), 1);
    assert_eq!(f(FindOptions { whole_cell: true, ..base.clone() }, &b), 2);
    assert_eq!(f(FindOptions { sheet: Some(0), ..base.clone() }, &b), 2);
    assert_eq!(f(FindOptions { query: "^a.*e$".into(), regex: true, ..Default::default() }, &b), 3);
    assert_eq!(f(FindOptions { query: "^a.*e$".into(), regex: true, case_sensitive: true, ..Default::default() }, &b), 1);
    assert_eq!(f(FindOptions { query: "SUM".into(), ..Default::default() }, &b), 0);
    assert_eq!(f(FindOptions { query: "SUM".into(), in_formulas: true, ..Default::default() }, &b), 1);
    assert!(data::find_all(&b, &FindOptions { query: "(".into(), regex: true, ..Default::default() }).is_err());
}

#[test]
fn replace_all_is_one_undo_step_and_skips_formulas_unless_asked() {
    let mut b = book_with(&[(1, 1, "cat"), (2, 1, "cat nap"), (3, 1, "=\"cat\"&\"!\"")]);
    let n = data::replace_all(&mut b, &FindOptions { query: "cat".into(), replacement: "dog".into(), ..Default::default() }).unwrap();
    assert_eq!(n, 2);
    assert_eq!((b.formatted(0, 1, 1), b.formatted(0, 2, 1), b.formatted(0, 3, 1)), ("dog".into(), "dog nap".into(), "cat!".into()));
    b.undo().unwrap();
    assert_eq!(b.formatted(0, 2, 1), "cat nap");
    let n = data::replace_all(&mut b, &FindOptions { query: "cat".into(), replacement: "owl".into(), in_formulas: true, ..Default::default() }).unwrap();
    assert_eq!(n, 3);
    assert_eq!(b.formatted(0, 3, 1), "owl!");
}

// ---------- CSV / TSV ----------

#[test]
fn delimiter_detection() {
    assert_eq!(csvio::detect_delimiter("a,b,c\n1,2,3\n"), ',');
    assert_eq!(csvio::detect_delimiter("a;b;c\n1,5;2;3\n"), ';');
    assert_eq!(csvio::detect_delimiter("a\tb\n1\t2\n"), '\t');
    assert_eq!(csvio::detect_delimiter("a|b|c\n1|2|3\n"), '|');
    assert_eq!(csvio::detect_delimiter("\"x,y\";z\n\"p,q\";r\n"), ';');
}

#[test]
fn rfc4180_quotes_newlines_and_doubled_quotes() {
    let rows = csvio::parse("a,\"b \"\"q\"\"\",\"line1\nline2\"\n1,,3\n", ',').unwrap();
    assert_eq!(rows[0], ["a", "b \"q\"", "line1\nline2"]);
    assert_eq!(rows[1], ["1", "", "3"]);
}

#[test]
fn encodings_utf8_bom_utf16_be_and_legacy() {
    let d = csvio::decode(b"\xEF\xBB\xBFname\n", None).unwrap();
    assert_eq!((d.text.as_str(), d.encoding.as_str(), d.had_bom), ("name\n", "UTF-8", true));
    let mut be = vec![0xFE, 0xFF];
    for u in "Zoë".encode_utf16() {
        be.extend_from_slice(&u.to_be_bytes());
    }
    assert_eq!(csvio::decode(&be, None).unwrap().text, "Zoë");
    let mut le_nobom = vec![];
    for u in "id,name\n1,Ana\n".encode_utf16() {
        le_nobom.extend_from_slice(&u.to_le_bytes());
    }
    let d = csvio::decode(&le_nobom, None).unwrap();
    assert_eq!((d.encoding.as_str(), d.guessed), ("UTF-16LE", true));
    let d = csvio::decode(b"caf\xe9 cr\xe8me br\xfbl\xe9e", None).unwrap();
    assert_eq!(d.text, "café crème brûlée");
    let d = csvio::decode("Привет".as_bytes(), Some("utf-8")).unwrap();
    assert_eq!(d.text, "Привет");
    let cp1251 = [0xcf, 0xf0, 0xe8, 0xe2, 0xe5, 0xf2];
    assert_eq!(csvio::decode(&cp1251, Some("windows-1251")).unwrap().text, "Привет");
}

#[test]
fn leading_zeros_ids_and_phone_numbers_stay_text() {
    let src = "zip,phone,id,amount\n02134,+15551234567,12345678901234567890,3.5\n";
    let (b, p) = csvio::import(src.as_bytes(), &ImportOptions::default(), "s").unwrap();
    assert!(p.header);
    assert_eq!(p.types, [ColType::Text, ColType::Text, ColType::Text, ColType::Number]);
    assert_eq!(b.formatted(0, 2, 1), "02134");
    assert_eq!(b.formatted(0, 2, 2), "+15551234567");
    assert_eq!(b.formatted(0, 2, 3), "12345678901234567890");
    assert_eq!(b.number(0, 2, 4), Some(3.5));
    assert!(!b.can_undo(), "a fresh import starts with clean history");
}

#[test]
fn csv_cannot_smuggle_formulas() {
    let (b, _) = csvio::import(b"a\n=1+1\n", &ImportOptions { header: Some(false), ..Default::default() }, "s").unwrap();
    assert_eq!(b.formatted(0, 2, 1), "=1+1");
    assert!(!b.is_formula(0, 2, 1));
}

#[test]
fn user_can_override_types_and_delimiter() {
    let o = ImportOptions { delimiter: Some(";".into()), header: Some(false), types: Some(vec![ColType::General]), encoding: None };
    let (b, _) = csvio::import(b"007;x\n", &o, "s").unwrap();
    assert_eq!(b.number(0, 1, 1), Some(7.0));
}

#[test]
fn export_quotes_only_when_needed_with_bom_and_crlf() {
    let b = book_with(&[(1, 1, "plain"), (1, 2, "a,b"), (2, 1, "say \"hi\""), (2, 2, "=1+1")]);
    let out = csvio::export(&b, 0, &ExportOptions { delimiter: ',', bom: true, crlf: true }).unwrap();
    assert_eq!(out, b"\xEF\xBB\xBFplain,\"a,b\"\r\n\"say \"\"hi\"\"\",2\r\n".to_vec());
    let tsv = csvio::export(&b, 0, &ExportOptions { delimiter: '\t', bom: false, crlf: false }).unwrap();
    assert_eq!(String::from_utf8(tsv).unwrap(), "plain\ta,b\n\"say \"\"hi\"\"\"\t2\n");
}

#[test]
fn csv_preview_reports_choices() {
    let p = csvio::preview(b"name|qty\nnails|100\n", &ImportOptions::default(), 10).unwrap();
    assert_eq!((p.delimiter.as_str(), p.header, p.total_rows), ("|", true, 2));
}

// ---------- fidelity ----------

#[test]
fn scanner_lists_every_unsupported_kind() {
    let clean = Book::new().to_xlsx_bytes().unwrap();
    let parts: Vec<(&str, &[u8])> = vec![
        ("xl/drawings/drawing1.xml", b"<xdr:wsDr/>"),
        ("xl/media/image1.png", b"\x89PNG"),
        ("xl/slicers/slicer1.xml", b"<slicers/>"),
        ("xl/ctrlProps/ctrlProp1.xml", b"<formControlPr/>"),
        ("xl/model/item.data", b"x"),
        ("xl/pivotTables/pivotTable1.xml", b"<p/>"),
    ];
    let r = fidelity::scan(&add_parts(&clean, &parts)).unwrap();
    let kinds: Vec<&str> = r.found.iter().map(|f| f.kind).collect();
    for k in ["drawings", "images", "slicers", "formControls", "dataModel", "pivotTables"] {
        assert!(kinds.contains(&k), "{k} missing from {kinds:?}");
    }
    assert!(r.save_as_copy && !r.macro_enabled);
    assert!(r.banner.starts_with("This file has 1 pivot table, 1 drawing layer, 1 image"), "{}", r.banner);
}

#[test]
fn scanner_finds_sparklines_inside_sheet_xml() {
    let mut b = Book::new();
    b.set_input(0, 1, 1, "1").unwrap();
    let x = b.to_xlsx_bytes().unwrap();
    let mut zin = zip::ZipArchive::new(std::io::Cursor::new(&x[..])).unwrap();
    let mut parts = vec![];
    use std::io::Read;
    for i in 0..zin.len() {
        let mut f = zin.by_index(i).unwrap();
        let n = f.name().unwrap().to_string();
        let mut buf = vec![];
        f.read_to_end(&mut buf).unwrap();
        if n == "xl/worksheets/sheet1.xml" {
            let s = String::from_utf8(buf).unwrap().replace("</worksheet>", "<extLst><ext><x14:sparklineGroups><x14:sparklineGroup type=\"line\"></x14:sparklineGroup></x14:sparklineGroups></ext></extLst></worksheet>");
            buf = s.into_bytes();
        }
        parts.push((n, buf));
    }
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    use std::io::Write;
    for (n, b) in parts {
        out.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&b).unwrap();
    }
    let bytes = out.finish().unwrap().into_inner();
    let r = fidelity::scan(&bytes).unwrap();
    assert_eq!(r.found.iter().find(|f| f.kind == "sparklines").map(|f| f.count), Some(1));
}

#[test]
fn scanner_rejects_non_zip_and_names_the_copy() {
    assert!(fidelity::scan(b"not a zip").is_err());
    assert_eq!(fidelity::copy_name(std::path::Path::new("/x/Budget.xlsm")), std::path::PathBuf::from("/x/Budget (TekSheet copy).xlsx"));
}

// ---------- files ----------

#[test]
fn lock_held_by_a_live_teksheet_is_respected() {
    let d = tmp("lock");
    let p = d.join("Shared.xlsx");
    std::fs::write(&p, b"x").unwrap();
    let parent_pid = std::fs::read_to_string("/proc/self/stat").ok().and_then(|s| s.split_whitespace().nth(3).and_then(|x| x.parse::<u32>().ok())).unwrap_or(1);
    let host = std::env::var("HOSTNAME").unwrap_or_else(|_| std::fs::read_to_string("/etc/hostname").map(|s| s.trim().to_string()).unwrap_or_default());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let live = files::LockInfo { app: "TekSheet".into(), pid: parent_pid, host, user: "u".into(), started: now, heartbeat: now };
    std::fs::write(files::lock_path(&p), serde_json::to_string(&live).unwrap()).unwrap();
    assert!(matches!(files::acquire_lock(&p).unwrap(), files::LockStatus::HeldByOther { .. }));
    let old = files::LockInfo { heartbeat: now - 3600, ..live };
    std::fs::write(files::lock_path(&p), serde_json::to_string(&old).unwrap()).unwrap();
    assert!(matches!(files::acquire_lock(&p).unwrap(), files::LockStatus::TookOverStale { .. }));
    files::heartbeat(&p).unwrap();
    files::release_lock(&p);
    assert!(!files::lock_path(&p).exists());
}

#[test]
fn atomic_write_failure_leaves_original_intact() {
    let d = tmp("atomic");
    let p = d.join("Keep.xlsx");
    files::atomic_write(&p, b"original").unwrap();
    let bad = d.join("no-such-folder").join("x.xlsx");
    assert!(files::atomic_write(&bad, b"x").is_err());
    assert_eq!(std::fs::read(&p).unwrap(), b"original");
}

#[test]
fn sync_conflict_copies_are_found() {
    let d = tmp("conflict");
    let p = d.join("Budget.xlsx");
    std::fs::write(&p, b"x").unwrap();
    std::fs::write(d.join("Budget.sync-conflict-20261211-101010-ABCDEF.xlsx"), b"y").unwrap();
    std::fs::write(d.join("Other.xlsx"), b"z").unwrap();
    assert_eq!(files::find_sync_conflicts(&p).len(), 1);
}

#[test]
fn snapshots_never_overwrite_and_reject_outside_paths() {
    let d = tmp("snaps");
    let store = snapshots::SnapshotStore::new(&d, 50);
    let doc = d.join("A.xlsx");
    let s = store.take(&doc, &Book::new().to_xlsx_bytes().unwrap(), "auto").unwrap();
    assert_eq!(store.list(&doc)[0].reason, "auto");
    std::fs::write(&doc, b"mine").unwrap();
    assert!(store.restore_as_copy(&s.file, &doc).is_err());
    assert_eq!(std::fs::read(&doc).unwrap(), b"mine");
    assert!(store.read(&doc).is_err());
    let name = snapshots::restored_name(&doc, "2026-12-11 23:05:10");
    assert_eq!(name.file_name().unwrap().to_str().unwrap(), "A (restored 2026-12-11 2305).xlsx");
}

#[test]
fn journal_for_an_untitled_book() {
    let d = tmp("journal");
    let j = snapshots::Journal::new(&d);
    let mut b = Book::new();
    b.set_input(0, 3, 3, "draft").unwrap();
    let id = j.write(None, "sess42", &b).unwrap();
    assert!(id.starts_with("untitled-"));
    assert_eq!(j.recover(&id).unwrap().formatted(0, 3, 3), "draft");
    assert!(j.recover("../etc").is_err());
    j.discard(&id);
    assert!(j.entries().is_empty());
}

// ---------- xlsx extras ----------

#[test]
fn validation_xml_is_in_schema_order_and_reads_back() {
    let mut b = book_with(&[(1, 1, "x")]);
    b.merge(Rect { sheet: 0, row: 3, col: 1, row2: 3, col2: 2 }).unwrap();
    let mut v = rule(Rect { sheet: 0, row: 1, col: 1, row2: 9, col2: 1 }, Rule::List { values: vec!["A & B".into(), "C".into()], source: None });
    v.error_message = "Pick <one>".into();
    data::set_validation(&mut b, v.clone()).unwrap();
    data::set_validation(&mut b, rule(Rect::cell(0, 1, 2), Rule::Decimal { op: "greaterThan".into(), a: "0".into(), b: None })).unwrap();
    let bytes = b.to_xlsx_bytes().unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
    let mut xml = String::new();
    use std::io::Read;
    z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut xml).unwrap();
    let dv = xml.find("<dataValidations").unwrap();
    assert!(xml.find("<mergeCells").unwrap() < dv);
    if let Some(pm) = xml.find("<pageMargins") {
        assert!(dv < pm);
    }
    let back = Book::from_xlsx_bytes(&bytes, "t").unwrap();
    let vs = data::validations_for(&back, 0);
    assert_eq!(vs.len(), 2);
    assert_eq!(vs[0].rule, v.rule);
    assert_eq!(vs[0].error_message, "Pick <one>");
}

#[test]
fn ctrl_arrow_jumps_like_excel() {
    let b = book_with(&[(1, 1, "a"), (2, 1, "b"), (3, 1, "c"), (7, 1, "d"), (1, 4, "x")]);
    assert_eq!(b.jump(0, 1, 1, 1, 0), (3, 1), "inside a block: to its end");
    assert_eq!(b.jump(0, 3, 1, 1, 0), (7, 1), "at the end: to the next filled cell");
    assert_eq!(b.jump(0, 7, 1, 1, 0), (1_048_576, 1), "nothing below: to the sheet edge");
    assert_eq!(b.jump(0, 7, 1, -1, 0), (3, 1));
    assert_eq!(b.jump(0, 1, 1, 0, 1), (1, 4));
    assert_eq!(b.jump(0, 1, 4, 0, -1), (1, 1));
}

#[test]
fn viewport_skips_plain_empty_cells() {
    let b = book_with(&[(2, 2, "x")]);
    let vp = b.viewport(Rect { sheet: 0, row: 1, col: 1, row2: 40, col2: 20 });
    assert_eq!(vp.cells.len(), 1, "only the one filled cell is sent to the screen");
    assert_eq!(vp.styles[vp.cells[0].s].color, "", "default text colour is left to the theme");
}

#[test]
fn colour_scale_rule_from_the_ui_paints_cells() {
    let mut b = book_with(&[(1, 1, "1"), (2, 1, "5"), (3, 1, "10")]);
    let rule = serde_json::json!({"type": "ColorScale", "thresholds": [{"cfvo": "Min", "color": "#F8696B"}, {"cfvo": {"Percentile": 50.0}, "color": "#FFEB84"}, {"cfvo": "Max", "color": "#63BE7B"}]});
    b.add_conditional_format(0, "A1:A3", &rule).unwrap();
    let vp = b.viewport(Rect { sheet: 0, row: 1, col: 1, row2: 3, col2: 1 });
    let fills: Vec<String> = vp.cells.iter().map(|c| vp.styles[c.s].fill.to_uppercase()).collect();
    assert_eq!(fills.first().map(String::as_str), Some("#F8696B"), "lowest value gets the min colour: {fills:?}");
    assert_eq!(fills.last().map(String::as_str), Some("#63BE7B"), "highest value gets the max colour: {fills:?}");
    let hot = serde_json::json!({"type": "CellIs", "operator": "GreaterThan", "formula": "4", "formula2": null, "format": {"font": {"b": true}, "fill": {"color": "#5C2615"}, "border": null, "num_fmt": null, "alignment": null}, "stop_if_true": false});
    b.add_conditional_format(0, "B1:B3", &hot).unwrap();
}
