//! TekSheet core: everything that is not drawing pixels.
//! The IronCalc engine sits behind [engine::Book] so it can be swapped or upgraded in one place.
pub mod csvio;
pub mod data;
pub mod diagnose;
pub mod engine;
pub mod fidelity;
pub mod files;
pub mod functions;
pub mod snapshots;
pub mod xlsx_extra;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_NAME: &str = "TekSheet";
pub const REPO: &str = "Napistu69/TekSheet";
