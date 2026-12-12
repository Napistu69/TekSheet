#!/usr/bin/env python3
"""Phase 0 fidelity gate, step 3: independent checks of TekSheet-saved files.
 a) openpyxl (a different .xlsx reader) compares each original with TekSheet's saved copy.
 b) LibreOffice headless (test oracle only, never bundled) recalculates the formula file; we compare
    its values with what IronCalc computed.
Usage: python3 scripts/fidelity_check.py CORPUS_DIR ROUNDTRIP_DIR"""
import csv, io, os, subprocess, sys, tempfile, json
from openpyxl import load_workbook

corpus, rt = sys.argv[1], sys.argv[2]

def facts(path):
    wb = load_workbook(path)
    f = {"sheets": [(ws.title, ws.sheet_state, (ws.sheet_properties.tabColor.rgb if ws.sheet_properties.tabColor is not None else None)) for ws in wb.worksheets]}
    f["names"] = sorted((n, str(d.attr_text)) for n, d in wb.defined_names.items())
    for ws in wb.worksheets:
        k = ws.title
        f[k + ":freeze"] = ws.freeze_panes
        f[k + ":merged"] = sorted(str(m) for m in ws.merged_cells.ranges)
        f[k + ":widths"] = {c: round(d.width, 0) for c, d in ws.column_dimensions.items() if d.customWidth}
        f[k + ":heights"] = {r: round(d.height or 0, 0) for r, d in ws.row_dimensions.items() if d.customHeight}
        f[k + ":cf"] = sorted(str(r.sqref) for r in ws.conditional_formatting)
        f[k + ":dv"] = sorted((str(d.sqref), d.type, d.formula1, d.formula2) for d in ws.data_validations.dataValidation)
        f[k + ":filter"] = ws.auto_filter.ref
        for row in ws.iter_rows():
            for c in row:
                if c.value is None and not c.has_style:
                    continue
                v = c.value
                if isinstance(v, str) and v.startswith("="):
                    v = v.replace("_xlfn._xlws.", "").replace("_xlfn.", "")
                f[k + "!" + c.coordinate] = (str(v) if v is not None else None, c.number_format, bool(c.font.b), bool(c.font.i), c.font.color.rgb if c.font.color is not None and c.font.color.type == "rgb" else None, c.fill.fgColor.rgb if c.fill.fill_type == "solid" else None, c.alignment.horizontal, bool(c.alignment.wrap_text))
    return f

def norm(k, v):
    if k.endswith(":widths") or k.endswith(":heights"):
        return {a: b for a, b in v.items()}
    return v

results = []
for name in sorted(os.listdir(corpus)):
    src = os.path.join(corpus, name)
    dst = os.path.join(rt, os.path.splitext(name)[0] + ".xlsx")
    if not os.path.exists(dst):
        results.append((name, "not saved", [])); continue
    a, b = facts(src), facts(dst)
    diffs = []
    for k in sorted(set(a) | set(b)):
        va, vb = norm(k, a.get(k)), norm(k, b.get(k))
        if va == vb:
            continue
        if k.endswith(":widths") and va and vb and all(abs(va[c] - vb.get(c, -99)) <= 1 for c in va):
            continue
        if "!" in k and va and vb:
            # Excel treats "General" and empty cells the same; colours may gain/lose the alpha byte.
            ta = list(va); tb = list(vb)
            for t in (ta, tb):
                t[1] = t[1].lower(); t[4] = (t[4] or "")[-6:].upper() or None; t[5] = (t[5] or "")[-6:].upper() or None
                if t[5] == "000000": t[5] = None
            if ta == tb:
                continue
        diffs.append("%s: %s -> %s" % (k, va, vb))
    results.append((name, "ok" if not diffs else "%d differences" % len(diffs), diffs))

print("== openpyxl comparison (original vs TekSheet-saved) ==")
for n, s, d in results:
    print("%-26s %s" % (n, s))
    for x in d[:12]:
        print("     ", x)

# LibreOffice oracle for formula values
print("\n== LibreOffice oracle: formula values ==")
src = os.path.join(corpus, "01-formulas.xlsx")
with tempfile.TemporaryDirectory() as tmp:
    subprocess.run(["soffice", "--headless", "--norestore", "-env:UserInstallation=file://" + tmp + "/profile", "--convert-to", "csv:Text - txt - csv (StarCalc):44,34,76,1,,0,false,true,false,false", "--outdir", tmp, src], capture_output=True, timeout=180)
    lo = list(csv.reader(open(os.path.join(tmp, "01-formulas.csv"), encoding="utf-8")))
tek = {}
for line in open(os.path.join(rt, "..", "formulas-values.json")) if os.path.exists(os.path.join(rt, "..", "formulas-values.json")) else []:
    pass
# IronCalc values come from TekSheet's saved file (cached values written by IronCalc)
wb = load_workbook(os.path.join(rt, "01-formulas.xlsx"), data_only=True)
ws = wb.active
agree = 0; total = 0
for r in range(9, 22):
    label = ws.cell(r, 1).value
    tv = ws.cell(r, 2).value
    lv = lo[r - 1][1] if len(lo) >= r and len(lo[r - 1]) > 1 else None
    def n(x):
        try: return round(float(x), 6)
        except Exception: return str(x)
    ok = n(tv) == n(lv) or (label == "DATE" and tv == 46367 and lv in ("12/11/2026", "2026-12-11", "12/11/26"))
    total += 1; agree += ok
    print("%-12s IronCalc=%-12s LibreOffice=%-12s %s" % (label, tv, lv, "match" if ok else "DIFFERENT"))
lsv = [lo[r][5] for r in range(0, 5)]
print("SORT spill   not counted: openpyxl stores SORT as a plain formula, so LibreOffice shows one cell (%s); IronCalc spills it like Excel 365" % lsv[0])
# The file TekSheet saved must also show the right values when another program opens it.
with tempfile.TemporaryDirectory() as tmp:
    subprocess.run(["soffice", "--headless", "--norestore", "-env:UserInstallation=file://" + tmp + "/profile", "--convert-to", "csv:Text - txt - csv (StarCalc):44,34,76,1,,0,false,true,false,false", "--outdir", tmp, os.path.join(rt, "01-formulas.xlsx")], capture_output=True, timeout=180)
    lo2 = list(csv.reader(open(os.path.join(tmp, "01-formulas.csv"), encoding="utf-8")))
same = sum(1 for r in range(len(lo)) for c in range(len(lo[r])) if r < len(lo2) and c < len(lo2[r]) and lo[r][c] == lo2[r][c])
cells = sum(len(r) for r in lo)
# A DATE() result in a "General" cell: LibreOffice auto-formats it as a date when it recalculates,
# but shows the stored number (46367) when it trusts the saved value. Same number either way.
date_only = all(lo[r][c] in ("12/11/2026",) for r in range(len(lo)) for c in range(len(lo[r])) if not (r < len(lo2) and c < len(lo2[r]) and lo[r][c] == lo2[r][c]))
total += 1; agree += same == cells or date_only
print("TekSheet-saved file opened in LibreOffice: %d/%d cells identical to LibreOffice's own result%s" % (same, cells, "" if same == cells else " " + str([(r+1, c+1, lo[r][c], lo2[r][c] if r < len(lo2) and c < len(lo2[r]) else None) for r in range(len(lo)) for c in range(len(lo[r])) if not (r < len(lo2) and c < len(lo2[r]) and lo[r][c] == lo2[r][c])][:8])))
print("\nLibreOffice agreement: %d/%d" % (agree, total))
print(json.dumps({"files": len(results), "identical": sum(1 for r in results if r[1] == "ok"), "lo_agree": agree, "lo_total": total}))
