#!/usr/bin/env python3
"""Phase 0 fidelity gate, step 1: build a self-made .xlsx test corpus with openpyxl (MIT, dev-only tool,
never shipped) plus hand-injected OOXML parts for things openpyxl can't author (VBA, pivots, external
links, slicers, sparklines). Usage: python3 scripts/fidelity_corpus.py OUT_DIR"""
import io, os, sys, zipfile
from openpyxl import Workbook
from openpyxl.chart import BarChart, Reference
from openpyxl.comments import Comment
from openpyxl.drawing.image import Image as XLImage
from openpyxl.formatting.rule import CellIsRule, ColorScaleRule, DataBarRule, FormulaRule
from openpyxl.styles import Alignment, Border, Font, PatternFill, Side
from openpyxl.workbook.defined_name import DefinedName
from openpyxl.worksheet.datavalidation import DataValidation

out = sys.argv[1]
os.makedirs(out, exist_ok=True)

def table(ws):
    ws.append(["Name", "Kind", "Qty", "Price"])
    for r in [("Apple", "Fruit", 3, 1.2), ("Kale", "Veg", 5, 2.5), ("Pear", "Fruit", 4, 1.1), ("Leek", "Veg", 2, 3.0), ("Plum", "Fruit", 7, 0.9)]:
        ws.append(list(r))

def save(wb, name):
    wb.save(os.path.join(out, name)); return name

def inject(src, dst, parts, ct_extra=""):
    zin = zipfile.ZipFile(os.path.join(out, src))
    with zipfile.ZipFile(os.path.join(out, dst), "w", zipfile.ZIP_DEFLATED) as z:
        for i in zin.infolist():
            data = zin.read(i.filename)
            if i.filename == "[Content_Types].xml" and ct_extra:
                data = data.replace(b"</Types>", ct_extra.encode() + b"</Types>")
            z.writestr(i, data)
        for n, d in parts.items():
            z.writestr(n, d)

# 1. formulas
wb = Workbook(); ws = wb.active; ws.title = "Data"; table(ws)
f = [("SUM", "=SUM(C2:C6)"), ("SUMIFS", '=SUMIFS(C2:C6,B2:B6,"Fruit")'), ("XLOOKUP", '=_xlfn.XLOOKUP("Leek",A2:A6,D2:D6)'),
     ("IFERROR", '=IFERROR(1/0,"none")'), ("INDEX/MATCH", '=INDEX(D2:D6,MATCH("Pear",A2:A6,0))'), ("COUNTIFS", '=COUNTIFS(B2:B6,"Veg",C2:C6,">2")'),
     ("SUMPRODUCT", "=SUMPRODUCT(C2:C6,D2:D6)"), ("AVERAGEIFS", '=AVERAGEIFS(D2:D6,B2:B6,"Fruit")'), ("TEXTJOIN", '=_xlfn.TEXTJOIN("-",TRUE,A2:A3)'),
     ("ROUND", "=ROUND(D2*C2,1)"), ("DATE", "=DATE(2026,12,11)"), ("IF", '=IF(C2>2,"many","few")'), ("VLOOKUP", '=VLOOKUP("Kale",A2:D6,4,FALSE)')]
for i, (label, formula) in enumerate(f, start=9):
    ws.cell(i, 1, label); ws.cell(i, 2, formula)
ws["F1"] = "=_xlfn._xlws.SORT(C2:C6)"   # dynamic array (spills F1:F5)
ws.formula_attributes = {}
save(wb, "01-formulas.xlsx")

# 2. styles
wb = Workbook(); ws = wb.active; ws.title = "Styles"; table(ws)
thin = Side(style="thin", color="FF112233")
for c in ws[1]:
    c.font = Font(bold=True, italic=True, color="FFE5573B", size=14); c.fill = PatternFill("solid", fgColor="FFD9A441")
    c.border = Border(left=thin, right=thin, top=thin, bottom=thin); c.alignment = Alignment(horizontal="center", vertical="top", wrap_text=True)
ws["A3"].font = Font(underline="single", strike=True)
save(wb, "02-styles.xlsx")

# 3. number formats
wb = Workbook(); ws = wb.active; ws.title = "Formats"
fmts = ["General", "0.00", "#,##0", "$#,##0.00", '_($* #,##0.00_);_($* (#,##0.00);_($* "-"??_);_(@_)', "0%", "0.00E+00", "yyyy-mm-dd", "hh:mm:ss", "@", "[Red]-0.00;0.00"]
for i, fm in enumerate(fmts, start=1):
    ws.cell(i, 1, fm); c = ws.cell(i, 2, 46000.4567 if "yy" in fm or "hh" in fm else 1234.5678); c.number_format = fm
save(wb, "03-numfmts.xlsx")

# 4. widths & heights, merged, freeze
wb = Workbook(); ws = wb.active; ws.title = "Layout"; table(ws)
ws.column_dimensions["A"].width = 30; ws.column_dimensions["C"].width = 8
ws.row_dimensions[2].height = 40; ws.merge_cells("A8:D9"); ws["A8"] = "Merged block"; ws.freeze_panes = "B2"
save(wb, "04-layout.xlsx")

# 5. names
wb = Workbook(); ws = wb.active; ws.title = "Names"; table(ws)
wb.defined_names["Prices"] = DefinedName("Prices", attr_text="Names!$D$2:$D$6")
wb.defined_names["Rate"] = DefinedName("Rate", attr_text="0.07")
ws["F1"] = "=SUM(Prices)"; ws["F2"] = "=SUM(Prices)*(1+Rate)"
save(wb, "05-names.xlsx")

# 6. conditional formatting
wb = Workbook(); ws = wb.active; ws.title = "CF"; table(ws)
ws.conditional_formatting.add("C2:C6", CellIsRule(operator="greaterThan", formula=["3"], fill=PatternFill("solid", bgColor="FFFF0000")))
ws.conditional_formatting.add("D2:D6", ColorScaleRule(start_type="min", start_color="FFF8696B", end_type="max", end_color="FF63BE7B"))
ws.conditional_formatting.add("C2:C6", DataBarRule(start_type="min", end_type="max", color="FF638EC6"))
ws.conditional_formatting.add("A2:A6", FormulaRule(formula=['$B2="Veg"'], font=Font(bold=True)))
save(wb, "06-conditional.xlsx")

# 7. data validation + auto-filter
wb = Workbook(); ws = wb.active; ws.title = "Valid"; table(ws)
dv = DataValidation(type="list", formula1='"Fruit,Veg,Nut"', allow_blank=True, showErrorMessage=True, error="Pick from the list"); ws.add_data_validation(dv); dv.add("B2:B20")
dv2 = DataValidation(type="whole", operator="between", formula1="1", formula2="100"); ws.add_data_validation(dv2); dv2.add("C2:C20")
ws.auto_filter.ref = "A1:D6"
save(wb, "07-validation-filter.xlsx")

# 8. sheets: several, hidden, coloured
wb = Workbook(); ws = wb.active; ws.title = "One"; ws["A1"] = 1; ws.sheet_properties.tabColor = "FFE5573B"
s2 = wb.create_sheet("Two"); s2["A1"] = "=One!A1+1"; s3 = wb.create_sheet("Hidden"); s3["A1"] = "secret"; s3.sheet_state = "hidden"
save(wb, "08-sheets.xlsx")

# 9. chart (charts + drawing)
wb = Workbook(); ws = wb.active; ws.title = "Chart"; table(ws)
ch = BarChart(); ch.add_data(Reference(ws, min_col=3, min_row=1, max_row=6), titles_from_data=True); ws.add_chart(ch, "F2")
save(wb, "09-chart.xlsx")

# 10. image
wb = Workbook(); ws = wb.active; ws.title = "Image"; ws["A1"] = "picture below"
try:
    from PIL import Image as PILImage
    buf = io.BytesIO(); PILImage.new("RGB", (40, 40), (229, 87, 59)).save(buf, "PNG"); buf.seek(0)
    ws.add_image(XLImage(buf), "B3")
except Exception as e:
    print("image skipped:", e)
save(wb, "10-image.xlsx")

# 11. comments
wb = Workbook(); ws = wb.active; ws.title = "Notes"; ws["A1"] = "has a note"; ws["A1"].comment = Comment("Remember the seeds", "Weaver")
save(wb, "11-comments.xlsx")

# 12-16. parts openpyxl can't author: injected into a plain file
base = save(Workbook(), "_base.xlsx")
inject(base, "12-macro.xlsm", {"xl/vbaProject.bin": b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1" + b"\0" * 504}, '<Default Extension="bin" ContentType="application/vnd.ms-office.vbaProject"/>')
inject(base, "13-pivot.xlsx", {"xl/pivotTables/pivotTable1.xml": b"<pivotTableDefinition xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"/>", "xl/pivotCache/pivotCacheDefinition1.xml": b"<pivotCacheDefinition/>"})
inject(base, "14-external.xlsx", {"xl/externalLinks/externalLink1.xml": b"<externalLink/>"})
inject(base, "15-slicer.xlsx", {"xl/slicers/slicer1.xml": b"<slicers/>", "xl/slicerCaches/slicerCache1.xml": b"<slicerCacheDefinition/>"})
inject(base, "16-form-controls.xlsx", {"xl/ctrlProps/ctrlProp1.xml": b"<formControlPr/>", "xl/activeX/activeX1.xml": b"<ax/>"})
os.remove(os.path.join(out, base))
print("corpus:", ", ".join(sorted(os.listdir(out))))
