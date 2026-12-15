# Changelog

All notable changes to TekSheet. Versions follow [Semantic Versioning](https://semver.org).

## Unreleased (proposed 0.1.1)
- No MPL-2.0 code ships: option-ext is replaced by an MIT version in patches/option-ext (as in TekWave 0.2); the licence audit now counts only what is compiled into the app, and scripts/test_no_mpl_shipped.py checks it.
- Jungle theme accent changed to #55FF00 (was #005500); other Jungle colours unchanged.

## [0.1.0] - 2026-12-11

First release.

### Added
- Spreadsheet grid drawn on a canvas, sharp on 4K screens at any Windows scaling, smooth on sheets with a million rows.
- Opens and saves `.xlsx`, `.csv` and `.tsv`. CSV import preview with encoding, separator, header and per-column type choices.
- 497 Excel-style functions (IronCalc engine), formula colouring, autocomplete and argument hints. Internet-only functions are switched off.
- Full Excel keyboard model, copy/paste with other spreadsheet apps, fill handle, one-step undo/redo for every action.
- Formatting: number formats, fonts, colours, alignment, wrap, borders, merge, freeze panes, column and row resizing.
- Sort, filter, data validation (lists and rules) and conditional formatting (colour scales, data bars, highlight rules).
- Find & Replace (match case, whole cell, regex, formulas, all sheets) and a command palette (Ctrl+K).
- Sheet tabs: add, rename, duplicate, reorder, colour, hide, delete.
- Status bar with Sum, Average, Count, Min and Max.
- File safety: atomic saves, `.bak` of the original, snapshots with restore-as-copy, crash recovery, open-elsewhere lock, outside-change notice, sync-conflict detection.
- Fidelity banner for parts TekSheet can't edit yet (charts, pivots, macros…), with Save as a copy.
- Ember (default) and Jungle themes, custom colours, font and text size. 34px frosted title bar.
- Settings and About screens with GitHub and overseer.ae links. Optional update check, off by default.
- `--diagnose` self-test (9 checks, exit code 0/1).
- Windows installer and portable zip, with SHA-256 checksums.
