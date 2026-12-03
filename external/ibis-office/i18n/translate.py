#!/usr/bin/env python3
"""Arabic (or, with ULTAR_OFFICE_LANG=de, German) texts of Ultar Office: split the English tables into numbered pieces, check translated pieces, join them.

  translate.py split <upstream i18n/en> <work>          pieces <work>/<owner>.<nnn>.en.txt  (line: number TAB text)
  translate.py check <work>                             which pieces are missing or have refused lines
  translate.py join  <upstream i18n/en> <work> <ar>     <ar>/<owner>.tsv from the lines that pass (others stay English)

A translated piece is <work>/<owner>.<nnn>.ar.txt with the same numbers. A line is refused when its placeholders
({name}), shortcut marks, table bars or the product name differ from the English line, when it has no Arabic
letter although the English has letters, or when it uses Arabic-Indic digits (the system shows 0-9 everywhere).
"""
import os, re, sys, pathlib

# The language worked on: ULTAR_OFFICE_LANG=ar (default) or de. Pieces are <owner>.<nnn>.<lang>.txt.
LANG = os.environ.get("ULTAR_OFFICE_LANG", "ar")
LANG_NAME = {"ar": "Arabic", "de": "German"}[LANG]

PIECE = 120
OWNERS = ["shell", "docx", "xlsx", "pptx", "fix", "menu_planned", "medical"]
PLACE = re.compile(r"\{[A-Za-z_0-9]*\}")
MARKS = re.compile(r"[⌘⌃⌥⇧]+.")
ARABIC = re.compile(r"[؀-ۿ]")
INDIC = re.compile(r"[٠-٩۰-۹]")
LATIN = re.compile(r"[A-Za-z]")


def rows(path):
    out = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#") and "\t" in line:
            key, text = line.split("\t", 1)
            out.append((key, text))
    return out


PROTECTED = [
    re.compile(r"[\d.,]+ ?(pt|cm|mm|px|s|ppi|%)|N pt"),   # a measure
    re.compile(r"[A-Z0-9_.{}]+"),                         # a formula name, an abbreviation, a code
    re.compile(r"\S*_"),                                  # the beginning of a generated name
    re.compile(r"\S*\{\S*\.(png|jpg|pdf|docx|xlsx|pptx)"),  # a file name made from placeholders
]


def protected(en):
    """A text that is data rather than words (a measure, a formula's name, a name's pattern): it stays as it is."""
    return any(p.fullmatch(en.strip()) for p in PROTECTED)


def refusal(en, ar):
    if protected(en):
        return None if ar == en else "protected"
    if "\t" in ar or not ar.strip():
        return "empty or tab"
    if sorted(PLACE.findall(en)) != sorted(PLACE.findall(ar)):
        return "placeholders"
    if sorted(MARKS.findall(en)) != sorted(MARKS.findall(ar)):
        return "shortcut"
    if en.count("|") != ar.count("|"):
        return "bars"
    if en.count("ibisOffice") != ar.count("ibisOffice"):
        return "product name"
    if LANG != "ar" and ARABIC.search(ar):
        return "wrong language"
    if INDIC.search(ar):
        return "digits"
    if LANG == "ar" and LATIN.search(PLACE.sub("", en)) and not ARABIC.search(ar) and len(PLACE.sub("", en).strip()) > 3:
        return "not translated"
    if len(ar) > 4 * len(en) + 40:
        return "too long"
    return None


def pieces(en_dir):
    for owner in OWNERS:
        all_rows = rows(pathlib.Path(en_dir) / f"{owner}.tsv")
        for start in range(0, len(all_rows), PIECE):
            yield owner, start // PIECE, start, all_rows[start:start + PIECE]


def split(en_dir, work):
    work = pathlib.Path(work)
    work.mkdir(parents=True, exist_ok=True)
    count = 0
    for owner, index, start, part in pieces(en_dir):
        lines = [f"{start + i}\t{text}" for i, (_, text) in enumerate(part)]
        (work / f"{owner}.{index:03}.en.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
        count += 1
    print(f"{count} pieces in {work}")


def read_piece(path):
    got = {}
    if not path.exists():
        return None
    for line in path.read_text(encoding="utf-8").splitlines():
        number, tab, text = line.partition("\t")
        if tab and number.strip().isdigit():
            got[int(number)] = text.strip()
    return got


def walk(en_dir, work):
    """(owner, key, english, arabic or None, refusal or None) for every row."""
    work = pathlib.Path(work)
    for owner, index, start, part in pieces(en_dir):
        got = read_piece(work / f"{owner}.{index:03}.{LANG}.txt")
        for i, (key, en) in enumerate(part):
            ar = None if got is None else got.get(start + i)
            why = "missing" if ar is None else refusal(en, ar)
            yield owner, index, key, en, ar, why


def check(en_dir, work):
    bad = {}
    total = good = 0
    for owner, index, key, en, ar, why in walk(en_dir, work):
        total += 1
        if why:
            bad.setdefault(f"{owner}.{index:03}", []).append(why)
        else:
            good += 1
    for piece, whys in sorted(bad.items()):
        kinds = {w: whys.count(w) for w in set(whys)}
        print(piece, kinds)
    print(f"{good} of {total} lines pass")


def join(en_dir, work, out):
    out = pathlib.Path(out)
    out.mkdir(parents=True, exist_ok=True)
    by_owner = {owner: [] for owner in OWNERS}
    total = good = 0
    for owner, _, key, en, ar, why in walk(en_dir, work):
        total += 1
        if not why:
            good += 1
            by_owner[owner].append(f"{key}\t{ar}")
    for owner, lines in by_owner.items():
        head = f"# Ultar Office UI text ({LANG_NAME}): {owner}. key<TAB>text, the keys of upstream's i18n/en/{owner}.tsv; a key that is missing here is shown in English.\n"
        (out / f"{owner}.tsv").write_text(head + "\n".join(lines) + ("\n" if lines else ""), encoding="utf-8")
    print(f"{good} of {total} lines written to {out}")


if __name__ == "__main__":
    args = sys.argv[1:]
    if len(args) == 3 and args[0] == "split":
        split(args[1], args[2])
    elif len(args) == 3 and args[0] == "check":
        check(args[1], args[2])
    elif len(args) == 4 and args[0] == "join":
        join(args[1], args[2], args[3])
    else:
        sys.exit(__doc__)
