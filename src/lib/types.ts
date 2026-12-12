// Shapes shared with the Rust side (src-tauri). Field names match what Rust sends.
export interface Rect { sheet: number; row: number; col: number; row2: number; col2: number }
export interface DrawStyle {
  b: boolean; i: boolean; u: boolean; strike: boolean; sz: number;
  color: string; fill: string; h: string; v: string; wrap: boolean;
  /** top, right, bottom, left as "style #rrggbb" or "". */
  borders: [string, string, string, string];
  num_fmt: string;
}
/** k: 0 empty, 1 number, 2 text, 3 true/false, 4 error. bar: data bar [fraction, colour]. */
export interface CellView { r: number; c: number; v: string; k: number; s: number; bar?: [number, string] }
export interface Merge { row: number; col: number; row2: number; col2: number }
export interface Viewport { sheet: number; cells: CellView[]; styles: DrawStyle[]; merges: Merge[] }
export interface SheetInfo { index: number; id: number; name: string; hidden: boolean; color: string; frozen_rows: number; frozen_cols: number; max_row: number; max_col: number }
export interface SheetLayout { sheet: number; default_col_width: number; default_row_height: number; cols: [number, number][]; rows: [number, number][]; hidden_rows: number[]; hidden_cols: number[] }
export interface Stats { sum: number; average: number | null; count: number; count_numbers: number; min: number | null; max: number | null }
export interface FidelityFinding { kind: string; count: number; label: string }
export interface FidelityReport { found: FidelityFinding[]; banner: string; save_as_copy: boolean; macro_enabled: boolean }
export type LockStatus = { status: "acquired" } | { status: "tookOverStale"; previous: unknown } | { status: "heldByOther"; holder: { user?: string; host?: string; since?: string } };
export interface DocInfo { path: string | null; name: string; dirty: boolean; report: FidelityReport; copyName: string | null; lock: LockStatus | null; conflicts: string[]; canUndo: boolean; canRedo: boolean }
export interface Custom { text: string | null; accent: string | null; background: string | null; button: string | null }
export interface Settings {
  theme: string; custom: Custom; fontFamily: string; fontSize: number;
  autosaveMinutes: number; snapshotsEnabled: boolean; snapshotRetention: number; backupOnFirstSave: boolean;
  updateCheck: boolean; recent: string[];
}
export type ColType = "Text" | "Number" | "Date" | "General";
export interface Preview { encoding: string; had_bom: boolean; guessed_encoding: boolean; delimiter: string; header: boolean; types: ColType[]; rows: string[][]; total_rows: number }
export interface ImportOptions { encoding?: string; delimiter?: string; header?: boolean; types?: ColType[] }
export interface FunctionInfo { name: string; category: string; signature: string; description: string }
export interface Snapshot { file: string; when: string; reason: string; bytes: number }
export interface RecoveryEntry { id: string; meta: { doc: string | null; when: string; revision: number } }
export interface FoundCell { sheet: number; row: number; col: number; text: string }
export interface FindOptions { query: string; replacement: string; caseSensitive: boolean; wholeCell: boolean; regex: boolean; inFormulas: boolean; sheet: number | null }
export interface InputResult { ok: boolean; style?: string; title?: string; message?: string; circular?: string[] }
export interface TickResult { changedOnDisk: boolean; journaled: boolean; snapshot: boolean }
export type Action = { op: string; [k: string]: unknown };
