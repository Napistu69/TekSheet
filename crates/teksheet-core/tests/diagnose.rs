//! The same self-test the app runs with --diagnose, check by check.
use teksheet_core::diagnose::*;

const CONF: &str = r#"{"app":{"security":{"csp":"default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' ipc: http://ipc.localhost https://api.github.com; object-src 'none'; frame-src 'none'"}}}"#;

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("teksheet-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn engine() { println!("{}", engine_check().unwrap()); }
#[test]
fn xlsx_roundtrip() { println!("{}", xlsx_roundtrip_check().unwrap()); }
#[test]
fn fidelity() { println!("{}", fidelity_check().unwrap()); }
#[test]
fn csv() { println!("{}", csv_check().unwrap()); }
#[test]
fn sort_filter_validation() { println!("{}", sort_filter_check().unwrap()); }
#[test]
fn files() { println!("{}", files_check(&tmp("files")).unwrap()); }
#[test]
fn snapshots() { println!("{}", snapshot_check(&tmp("snap")).unwrap()); }
#[test]
fn csp_ok() { println!("{}", csp_check(CONF, "tauri\nserde\n").unwrap()); }
#[test]
fn csp_rejects_remote_script() {
    let bad = CONF.replace("script-src 'self'", "script-src 'self' https://cdn.example.com");
    assert!(csp_check(&bad, "").is_err());
}
#[test]
fn csp_rejects_network_crate() {
    assert!(csp_check(CONF, "tauri\nreqwest\n").is_err());
}
#[test]
fn full_report_passes() {
    let r = run("tauri\nserde\n", CONF);
    println!("{}", r.to_text());
    assert!(r.ok);
}
