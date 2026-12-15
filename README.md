# TekSheet

**A fast spreadsheet that works offline. Opens and saves Excel, CSV and TSV files. Free, MIT licensed, yours.**

TekSheet is a spreadsheet app for Windows (it also builds for macOS and Linux). It opens normal Excel files (`.xlsx`), CSV and TSV files, has 497 Excel-style formulas, and never sends anything anywhere: no account, no cloud, no tracking.

![TekSheet in the Ember theme](docs/shots/ember.png)

| Jungle theme | Typing a formula | Settings |
|---|---|---|
| ![Jungle](docs/shots/jungle.png) | ![Formula help](docs/shots/formula.png) | ![Settings](docs/shots/settings.png) |

## Install (Windows)

1. Go to the [Releases page](https://github.com/Napistu69/TekSheet/releases).
2. Download one of these:
   - **TekSheet_0.1.1_x64-setup.exe**: the installer. Later versions install over it and your shortcuts keep working.
   - **TekSheet-0.1.1-windows-portable.zip**: no install. Unzip it anywhere and run `TekSheet.exe`.
   - **TekSheet-0.1.1-SHA256SUMS.txt**: fingerprints, so you can check the download wasn't changed.
3. Windows may say "Windows protected your PC" because the app isn't signed with a paid certificate. Click **More info → Run anyway**.

TekSheet uses Microsoft Edge WebView2, which is already part of Windows 10 and 11. It looks sharp on 4K screens at any scaling (125%, 150%, 200%).

## Everyday use

It works like Excel. Click a cell and type. Start with `=` for a formula.

| To… | Do this |
|---|---|
| Move around | Arrow keys, **Tab**, **Enter** (Shift goes back). **Ctrl+Arrow** jumps to the edge of your data |
| Select | **Shift+Arrow**, drag with the mouse, or click the row/column headings |
| Edit the cell | **F2**, double-click, or just start typing. **Esc** cancels |
| Copy, cut, paste | **Ctrl+C / Ctrl+X / Ctrl+V** (works with Excel and Google Sheets too) |
| Undo, redo | **Ctrl+Z / Ctrl+Y**. Every action, even a sort or Replace All, undoes in one step |
| Save | **Ctrl+S** (Save as: **Ctrl+Shift+S**) |
| Find, replace | **Ctrl+F / Ctrl+H** |
| Anything else | **Ctrl+K** opens the command palette. Type what you want, a cell like `B12`, or a function name |
| Fill a series | Drag the small square at the corner of the selection |

While you type a formula, TekSheet colours it, suggests function names (press **Tab** to pick one), and shows which argument you're on. Click cells while typing a formula to put their address in.

The status bar shows **Sum, Average, Count, Min and Max** of whatever you select.

### What's in the toolbar

Number formats (currency, percent, dates…), bold/italic/underline/strikethrough, text and fill colours, alignment and wrap, borders, merge cells, freeze panes, sort A→Z / Z→A, filters, data validation (dropdown lists and rules), and conditional formatting (colour scales, data bars, highlight rules).

Sheet tabs at the bottom: **+** adds one. Double-click to rename. Right-click to duplicate, move, colour, hide or delete. Drag a tab to reorder.

## Your files are safe

- **Saving can't corrupt your file.** TekSheet writes to a temporary file first and swaps it in only when it's complete.
- **A backup of the original.** The first time you save over a file, the original is kept as `name.xlsx.bak` (you can switch this off).
- **History.** TekSheet keeps snapshots each time you save and every few minutes while you work. Open **File → Snapshot history** to look at an older version or restore it as a copy. Restoring never touches your file.
- **Crash recovery.** If the app or the computer stops suddenly, TekSheet offers your unsaved work the next time it starts.
- **Opened twice?** If the same file is open on another computer (say, through a synced folder), TekSheet tells you and suggests saving a copy.
- **Changed by another program?** You get a notice and can reload or keep yours.
- **Parts TekSheet can't edit yet** (charts, pivot tables, macros, images, slicers…) are detected when a file opens. A banner says what's there, and Save makes a copy (`name (TekSheet copy).xlsx`) so the original keeps everything. Macros are never run.

## CSV and TSV

Opening a `.csv` or `.tsv` file shows a preview first. TekSheet guesses the text encoding (UTF-8, UTF-16, Windows-1252 and more) and the separator, and you can change either. Columns that look like ZIP codes, phone numbers or long IDs stay as text, so leading zeros aren't lost. Choose a type per column if you want.

## Settings

Click the gear in the title bar.

- **Themes:** Ember (default) and Jungle, plus your own text, accent, background and button colours.
- **Font and text size** for the whole app.
- **Safety net:** backups, snapshots, how often and how many to keep.
- **Updates:** a check for new versions. It is **off** unless you switch it on. When on, it only asks GitHub for the latest version number of Napistu69/TekSheet.

## Privacy

TekSheet has no telemetry, no analytics and no accounts. It doesn't load fonts or scripts from the internet. Formula functions that would need the internet (like `WEBSERVICE`) are switched off. The only network call it can ever make is the optional update check above.

## Check it yourself

Run `TekSheet.exe --diagnose` in a terminal. It runs 9 self-checks (formulas, Excel round-trip, file safety, CSV, sort/filter, snapshots, privacy and speed), prints the results, saves them to `%TEMP%\teksheet-diagnose.txt`, and exits with 0 when everything passes.

## Build from source

You need Node.js 22 and Rust (stable).

```
npm ci
npm test              # frontend tests
cargo test --workspace # engine and app tests
npm run license-audit  # checks every dependency's licence
npx tauri build --bundles nsis
```

The app is Tauri 2 (Rust) with a React/TypeScript front end. Formulas are calculated by [IronCalc](https://github.com/ironcalc/IronCalc). Details on speed and file fidelity are in [docs/PHASE0_SPIKE.md](docs/PHASE0_SPIKE.md).

## Licence

MIT. See [LICENSE](LICENSE). Third-party parts and their licences are listed in [NOTICE](NOTICE) and [docs/license-audit.txt](docs/license-audit.txt).

Part of the TekTribe ecosystem · [overseer.ae](https://overseer.ae) · [GitHub](https://github.com/Napistu69/TekSheet)
