#!/usr/bin/env python3
"""Makes the fixtures with everything the spreadsheet and the word processor cannot keep (run by hand, the results are
checked in): `make_rich.py <folder>`; needs xlsxwriter, python-docx and LibreOffice (soffice).

xlsxwriter-rich.xlsx  written by xlsxwriter 3.2 (its files follow Excel's own byte for byte in its test suite): a merged
                      cell, a chart, a comment, conditional formatting, a rule for entries, a link, borders, a filter,
                      a hidden row, a defined name, theme colours, two formats in one cell, an array formula.
excel-shared.xlsx     the same writer, then the filled column rewritten the way Excel stores it: the formula once with
                      `t="shared"`, the other cells only name its number. NOT saved by Excel.
libreoffice-rich.xlsx xlsxwriter-rich.xlsx opened and saved by LibreOffice.
libreoffice-rich.docx a python-docx file with a header, a merged table cell and nested lists, saved by LibreOffice.
"""
import re
import subprocess
import sys
import zipfile
from pathlib import Path

import docx
import xlsxwriter

out = Path(sys.argv[1])


def rich(path):
    wb = xlsxwriter.Workbook(path)
    ws = wb.add_worksheet("Lager")
    head = wb.add_format({"bold": True, "border": 1, "bg_color": "#4472C4", "font_color": "#FFFFFF"})
    ws.merge_range("A1:C1", "Bestand مخزون", head)
    for r, (name, count) in enumerate([("Schrauben", 10), ("Muttern", 20), ("خشب", 30)], start=2):
        ws.write(f"A{r}", name)
        ws.write(f"B{r}", count)
        ws.write_formula(f"C{r}", f"=B{r}*2", None, count * 2)
    ws.write_rich_string("A6", "halb ", wb.add_format({"bold": True}), "fett")
    ws.write_array_formula("B6:B6", "{=SUM(B2:B4*2)}", None, 120)
    ws.write_comment("A2", "nachzählen")
    ws.conditional_format("B2:B4", {"type": "cell", "criteria": ">", "value": 15, "format": head})
    ws.data_validation("B5", {"validate": "whole", "criteria": ">", "value": 0})
    ws.write_url("A7", "https://code-craft.tech")
    ws.autofilter("A1:C4")
    ws.set_row(4, None, None, {"hidden": True})
    wb.define_name("Bestand", "=Lager!$B$2:$B$4")
    chart = wb.add_chart({"type": "column"})
    chart.add_series({"values": "=Lager!$B$2:$B$4"})
    ws.insert_chart("E2", chart)
    wb.close()


def shared(path):
    plain = out / "plain.tmp"
    wb = xlsxwriter.Workbook(plain)
    ws = wb.add_worksheet("Lager")
    date, clock = wb.add_format({"num_format": 17}), wb.add_format({"num_format": 20})
    for r in range(1, 6):
        ws.write(f"A{r}", r)
        ws.write_formula(f"B{r}", f"=A{r}*$A$1", None, r)
    ws.write("C1", 45292, date)
    ws.write("C2", 0.75, clock)
    wb.close()
    with zipfile.ZipFile(plain) as z, zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as new:
        for name in z.namelist():
            data = z.read(name)
            if name == "xl/worksheets/sheet1.xml":
                text = data.decode()
                text = text.replace("<f>A1*$A$1</f>", '<f t="shared" ref="B1:B5" si="0">A1*$A$1</f>')
                text = re.sub(r"<f>A[2-5]\*\$A\$1</f>", '<f t="shared" si="0"/>', text)
                data = text.encode()
            new.writestr(name, data)
    plain.unlink()


def text(path):
    d = docx.Document()
    d.sections[0].header.paragraphs[0].text = "Kopfzeile"
    d.add_heading("Angebot عرض", 1)
    p = d.add_paragraph("Preis: ")
    p.add_run("12,50 €").bold = True
    d.add_paragraph("eins", style="List Bullet")
    d.add_paragraph("eins eins", style="List Bullet 2")
    t = d.add_table(rows=2, cols=2, style="Table Grid")
    t.cell(0, 0).merge(t.cell(0, 1)).text = "über beide"
    t.cell(1, 0).text, t.cell(1, 1).text = "a", "ب"
    d.save(path)


def by_libreoffice(source, target):
    kind = target.suffix[1:]
    folder = out / "lo.tmp"
    subprocess.run(["soffice", "--headless", "--convert-to", kind, "--outdir", folder, source], check=True)
    (folder / f"{source.stem}.{kind}").replace(target)
    folder.rmdir()


rich(out / "xlsxwriter-rich.xlsx")
shared(out / "excel-shared.xlsx")
by_libreoffice(out / "xlsxwriter-rich.xlsx", out / "libreoffice-rich.xlsx")
text(out / "text.docx")
by_libreoffice(out / "text.docx", out / "libreoffice-rich.docx")
(out / "text.docx").unlink()
