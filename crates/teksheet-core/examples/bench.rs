//! Phase 0 large-file gate. Each step runs in its own process so peak memory is honest.
//!   cargo run --release --example bench -- gen-numeric 100000 10 out.xlsx
//!   cargo run --release --example bench -- gen-formulas 100000 out.xlsx
//!   cargo run --release --example bench -- open out.xlsx
use std::time::Instant;

use teksheet_core::engine::{Book, Rect};

fn peak_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmHWM:")).map(|l| l.split_whitespace().nth(1).unwrap_or("0").parse::<f64>().unwrap_or(0.0) / 1024.0))
        .unwrap_or(0.0)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(|s| s.as_str()) {
        Some("gen-numeric") => {
            let rows: i32 = a[2].parse().unwrap();
            let cols: i32 = a[3].parse().unwrap();
            let t = Instant::now();
            let mut b = Book::new();
            let mut edits = Vec::with_capacity((rows * cols) as usize);
            let mut x: u64 = 12345;
            for r in 1..=rows {
                for c in 1..=cols {
                    x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    edits.push((0u32, r, c, format!("{}", (x >> 40) as f64 / 1000.0)));
                }
            }
            b.set_inputs(&edits).unwrap();
            let build = t.elapsed();
            let t = Instant::now();
            let bytes = b.to_xlsx_bytes().unwrap();
            std::fs::write(&a[4], &bytes).unwrap();
            println!("gen-numeric rows={rows} cols={cols} cells={} build_ms={} save_ms={} size_mb={:.1} peak_mb={:.0}", rows * cols, build.as_millis(), t.elapsed().as_millis(), bytes.len() as f64 / 1e6, peak_mb());
        }
        Some("gen-formulas") => {
            let n: i32 = a[2].parse().unwrap();
            let t = Instant::now();
            let mut b = Book::new();
            let mut edits = Vec::with_capacity(n as usize * 2);
            for r in 1..=n {
                edits.push((0u32, r, 1, format!("{}", r % 1000)));
                // Each formula depends on the cell beside it and on the one above: a long dependency chain.
                let f = if r == 1 { "=A1*2".to_string() } else { format!("=A{r}*2+B{}", r - 1) };
                edits.push((0u32, r, 2, f));
            }
            edits.push((0u32, 1, 4, format!("=SUM(B1:B{n})")));
            edits.push((0u32, 2, 4, format!("=SUMIFS(A1:A{n},A1:A{n},\">500\")")));
            b.set_inputs(&edits).unwrap();
            let build = t.elapsed();
            let t = Instant::now();
            let bytes = b.to_xlsx_bytes().unwrap();
            std::fs::write(&a[3], &bytes).unwrap();
            println!("gen-formulas formulas={} build_ms={} save_ms={} size_mb={:.1} peak_mb={:.0} D1={}", n + 2, build.as_millis(), t.elapsed().as_millis(), bytes.len() as f64 / 1e6, peak_mb(), b.formatted(0, 1, 4));
        }
        Some("open") => {
            let t = Instant::now();
            let bytes = std::fs::read(&a[2]).unwrap();
            let read_ms = t.elapsed().as_millis();
            let t = Instant::now();
            let mut b = Book::from_xlsx_bytes(&bytes, "bench").unwrap();
            let open_ms = t.elapsed().as_millis();
            let (max_r, max_c) = b.used_bounds(0);
            let t = Instant::now();
            let vp = b.viewport(Rect { sheet: 0, row: 1, col: 1, row2: 60, col2: 30 });
            let vp_ms = t.elapsed().as_secs_f64() * 1000.0;
            let t = Instant::now();
            let vp2 = b.viewport(Rect { sheet: 0, row: max_r - 59, col: 1, row2: max_r, col2: 30 });
            let vp_end_ms = t.elapsed().as_secs_f64() * 1000.0;
            let mut edits = vec![];
            for i in 0..5 {
                let t = Instant::now();
                b.set_input(0, 1 + i, 1, &format!("{}", 7 + i)).unwrap();
                edits.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            edits.sort_by(|x, y| x.partial_cmp(y).unwrap());
            let t = Instant::now();
            b.undo().unwrap();
            let undo_ms = t.elapsed().as_millis();
            let t = Instant::now();
            let st = b.stats(Rect { sheet: 0, row: 1, col: 1, row2: max_r, col2: max_c });
            let stats_ms = t.elapsed().as_millis();
            let t = Instant::now();
            let saved = b.to_xlsx_bytes().unwrap();
            let save_ms = t.elapsed().as_millis();
            println!(
                "open file={} size_mb={:.1} cells~{} read_ms={read_ms} open_ms={open_ms} peak_mb={:.0} viewport_top_ms={vp_ms:.1} viewport_end_ms={vp_end_ms:.1} vp_cells={}/{} edit_ms_median={:.1} edit_ms_max={:.1} undo_ms={undo_ms} stats_ms={stats_ms} (count={}) save_ms={save_ms} saved_mb={:.1} D1={}",
                a[2], bytes.len() as f64 / 1e6, max_r as i64 * max_c as i64, peak_mb(), vp.cells.len(), vp2.cells.len(), edits[2], edits[4], st.count, saved.len() as f64 / 1e6, b.formatted(0, 1, 4)
            );
        }
        _ => eprintln!("usage: bench gen-numeric ROWS COLS out.xlsx | gen-formulas N out.xlsx | open file.xlsx"),
    }
}
