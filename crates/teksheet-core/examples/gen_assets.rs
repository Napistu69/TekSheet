//! Writes frontend assets that come from the real engine:
//!   src/lib/functions.json  the 497-function autocomplete catalog
//!   src/lib/demo.json       a sample workbook view used by the browser preview and screenshots
//! Usage: cargo run -p teksheet-core --example gen_assets -- <repo root>
use teksheet_core::data::{self, Rule, Validation};
use teksheet_core::engine::{Book, Rect};

fn main() {
    let root = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    let lib = root.join("src").join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(lib.join("functions.json"), serde_json::to_string(&teksheet_core::functions::catalog()).unwrap()).unwrap();

    let mut b = Book::new();
    b.rename_sheet(0, "Harvest").unwrap();
    let rows: &[(&str, &str, &str, &str, &str)] = &[
        ("Crop", "Bed", "Planted", "Yield (kg)", "Price / kg"),
        ("Tomatoes", "North", "2026-04-12", "182", "3.2"),
        ("Garlic", "East", "2025-10-30", "64", "9.5"),
        ("Kale", "North", "2026-03-02", "75", "4.1"),
        ("Squash", "South", "2026-05-20", "240", "1.8"),
        ("Beans", "East", "2026-05-03", "96", "3.6"),
        ("Potatoes", "South", "2026-03-28", "310", "1.2"),
        ("Basil", "Herb", "2026-05-14", "18", "22"),
        ("Onions", "East", "2026-03-15", "140", "1.9"),
        ("Peppers", "South", "2026-04-25", "58", "5.4"),
        ("Carrots", "North", "2026-03-20", "120", "2.3"),
    ];
    let mut edits = vec![];
    for (i, (a, bb, c, d, e)) in rows.iter().enumerate() {
        let r = i as i32 + 1;
        for (ci, v) in [a, bb, c, d, e].iter().enumerate() {
            edits.push((0u32, r, ci as i32 + 1, v.to_string()));
        }
        if r == 1 {
            edits.push((0, 1, 6, "Value".into()));
        } else {
            edits.push((0, r, 6, format!("=D{r}*E{r}")));
        }
    }
    let n = rows.len() as i32;
    edits.push((0, n + 2, 1, "Total".into()));
    edits.push((0, n + 2, 4, format!("=SUM(D2:D{n})")));
    edits.push((0, n + 2, 6, format!("=SUM(F2:F{n})")));
    edits.push((0, n + 3, 1, "East beds".into()));
    edits.push((0, n + 3, 6, format!("=SUMIFS(F2:F{n},B2:B{n},\"East\")")));
    edits.push((0, n + 4, 1, "Best crop".into()));
    edits.push((0, n + 4, 6, format!("=INDEX(A2:A{n},MATCH(MAX(F2:F{n}),F2:F{n},0))")));
    edits.push((0, 1, 8, "Bed".into()));
    edits.push((0, 1, 9, "Yield".into()));
    edits.push((0, 2, 8, "=SORT(UNIQUE(B2:B11))".into()));
    edits.push((0, 2, 9, "=SUMIFS($D$2:$D$11,$B$2:$B$11,H2)".into()));
    edits.push((0, 3, 9, "=SUMIFS($D$2:$D$11,$B$2:$B$11,H3)".into()));
    edits.push((0, 4, 9, "=SUMIFS($D$2:$D$11,$B$2:$B$11,H4)".into()));
    edits.push((0, 5, 9, "=SUMIFS($D$2:$D$11,$B$2:$B$11,H5)".into()));
    b.set_inputs(&edits).unwrap();
    let hdr = Rect { sheet: 0, row: 1, col: 1, row2: 1, col2: 6 };
    b.set_style(hdr, "font.b", "true").unwrap();
    b.set_style(hdr, "fill.color", "#3A1E14").unwrap();
    b.set_style(hdr, "font.color", "#F7EBDF").unwrap();
    b.set_style(Rect { sheet: 0, row: 1, col: 8, row2: 1, col2: 9 }, "font.b", "true").unwrap();
    b.set_style(Rect { sheet: 0, row: 2, col: 3, row2: n, col2: 3 }, "num_fmt", "yyyy-mm-dd").unwrap();
    b.set_style(Rect { sheet: 0, row: 2, col: 5, row2: n, col2: 5 }, "num_fmt", "$#,##0.00").unwrap();
    b.set_style(Rect { sheet: 0, row: 2, col: 6, row2: n + 3, col2: 6 }, "num_fmt", "$#,##0.00").unwrap();
    b.set_style(Rect { sheet: 0, row: n + 2, col: 1, row2: n + 4, col2: 6 }, "font.b", "true").unwrap();
    b.set_border(Rect { sheet: 0, row: n + 2, col: 1, row2: n + 2, col2: 6 }, "Top", "medium", "#D9A441").unwrap();
    b.set_col_width(0, 1, 1, 120.0).unwrap();
    b.set_col_width(0, 3, 3, 110.0).unwrap();
    b.set_col_width(0, 4, 6, 104.0).unwrap();
    b.set_col_width(0, 7, 7, 30.0).unwrap();
    b.freeze(0, 1, 0).unwrap();
    let bar = serde_json::json!({"type": "DataBar", "min": null, "max": null, "positive_color": "#D9A441", "negative_color": "#E5573B", "is_gradient": false, "show_value": true});
    b.add_conditional_format(0, &format!("D2:D{n}"), &bar).unwrap();
    let hot = serde_json::json!({"type": "CellIs", "operator": "GreaterThan", "formula": "400", "formula2": null, "format": {"font": {"b": true}, "fill": {"color": "#5C2615"}, "border": null, "num_fmt": null, "alignment": null}, "stop_if_true": false});
    b.add_conditional_format(0, &format!("F2:F{n}"), &hot).unwrap();
    data::set_validation(&mut b, Validation { range: Rect { sheet: 0, row: 2, col: 2, row2: n, col2: 2 }, rule: Rule::List { values: vec!["North".into(), "East".into(), "South".into(), "Herb".into()], source: None }, allow_blank: true, input_title: "Bed".into(), input_message: "Pick a garden bed".into(), error_title: String::new(), error_message: String::new(), error_style: "stop".into() }).unwrap();
    b.add_sheet().unwrap();
    b.rename_sheet(1, "Seeds").unwrap();
    b.add_sheet().unwrap();
    b.rename_sheet(2, "Budget 2027").unwrap();
    b.set_sheet_color(0, "#E5573B").unwrap();
    b.set_sheet_color(1, "#D9A441").unwrap();

    let view = Rect { sheet: 0, row: 1, col: 1, row2: 60, col2: 26 };
    let demo = serde_json::json!({
        "sheets": b.sheets(),
        "layout": b.layout(0).unwrap(),
        "viewport": b.viewport(view),
        "contents": (1..=20).flat_map(|r| (1..=9).map(move |c| (r, c))).filter_map(|(r, c)| { let v = b.content(0, r, c); (!v.is_empty()).then(|| serde_json::json!([r, c, v])) }).collect::<Vec<_>>(),
        "stats": b.stats(Rect { sheet: 0, row: 2, col: 4, row2: n, col2: 4 }),
        "validations": data::validations_for(&b, 0),
    });
    std::fs::write(lib.join("demo.json"), serde_json::to_string(&demo).unwrap()).unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::write(root.join("docs").join("sample-harvest.xlsx"), b.to_xlsx_bytes().unwrap()).unwrap();
    println!("wrote functions.json ({} functions), demo.json, docs/sample-harvest.xlsx", teksheet_core::functions::catalog().len());
}
