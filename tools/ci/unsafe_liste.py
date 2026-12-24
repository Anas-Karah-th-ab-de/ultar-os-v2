#!/usr/bin/env python3
"""Every `unsafe` of kernel, loader and hardware layer with its risk class, and who has read it (SECURITY-REMEDIATION-PLAN R-07,
OFFEN-PLAN 7.23). The rule that each place names its reason (`SAFETY:`) is ultar-check's; this is about a second person reading it.

  unsafe_liste.py                      places per area and class, and how many of them a second person has read in their present form
  unsafe_liste.py liste [CLASS]        every place: file:line, class, what stands there; the classes by risk
  unsafe_liste.py offen [CLASS]        only what nobody has read as it stands now, a file a line: what the reader opens next
  unsafe_liste.py gelesen NAME FILE…   enters NAME as reader of these files as they stand now (unsafe-durchsicht.toml)
  unsafe_liste.py --pruefen            the book fits the sources: exit 1 for an entry without its file, a wrong digest format or a reader who
                                       is the only author of the file (git); unread places are counted, not refused
  unsafe_liste.py --selbsttest

An entry holds for the text of all unsafe places of a file, with their reasons: one changed character there and the file is open again; changes of
safe code do not matter. A machine reads nothing here: classes come from the words in the block and only set the order of reading.
"""
import hashlib
import re
import subprocess
import sys
import tomllib
from collections import Counter
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUCH = ROOT / "tools/ci/unsafe-durchsicht.toml"
BEREICHE = (("Kern", "kernel/ultar-kern/"), ("Lader", "kernel/ultar-loader/"), ("Treiberkisten", "drivers/kernel/"), ("Hardware-Schicht", "system/hal/"))
# (class, why it stands here in the order of reading, words in the place; for the first two also in its reason): the first that fits
KLASSEN = (
    ("benutzerspeicher", "Speicher eines Programms: ein Fehler ist ein Ausbruch", r"(?i)user('s)? (page|memory|address|space|stack)|(read|write|copy)_user|benutzer(speicher|seite|adress)|\bAddrSpace\b|\bstac\b"),
    ("seitentabelle", "Rechte jeder Seite", r"(?i)\bcr3\b|invlpg|\bpte\b|pml4|pdpt|write_cr|flush_tlb|map_identity|page table|seitentabelle"),
    ("dma", "ein Gerät schreibt in den Speicher", r"\bdma|dmar|iommu|\bring\b|descriptor|prdt|doorbell"),
    ("prozessor", "Befehle und Register der CPU", r"\basm!|global_asm|naked|rdmsr|wrmsr|_mm_|core::arch|\bcli\b|\bsti\b|lgdt|lidt|\b(in|out)([bwl]|8|16|32)\(|\bIDT\b|\bTSS\b|arch::"),
    ("firmware", "Aufrufe der Firmware und ihre Zeiger", r"efi::|efiapi|SystemTable|RuntimeServices|\bbs\(|transmute|tcg|acpi|smbios|firmware|\(image, st\)"),
    ("register", "Register eines Geräts", r"(read|write)_volatile|mmio|\br32\(|\bw32\(|\br8\(|\bw8\(|\bregs?\b"),
    ("systemaufruf", "Aufrufe des Kerns aus einem Programm", r"libc::|syscall\(|\bioctl\(|\bmmap\(|\braw\(|\bnr::|Mmap::map|pre_exec"),
    ("bibliothek", "fremde Bibliotheken: Vulkan, WebKit, Level Zero", r"\bvk::|\buw_|\.fns\b|\bfns\.|\.ddi\(\)|CStr::from_ptr|\.(create|destroy|get|cmd|allocate|free|bind|begin|end|queue|reset|map|unmap|wait|device|enumerate|update|flush)_\w+\("),
    ("zusage", "Send, Sync, Zuteiler: eine Zusage an den Übersetzer", r"^unsafe\s+impl\b"),
    ("zeiger", "Zeiger und Längen im eigenen Speicher", r"from_raw|\*(const|mut)\b|ptr::|copy_nonoverlapping|write_bytes|get_unchecked|NonNull|\.add\(|alloc_zeroed|dealloc|zeroed\(|(?<![\w)\]]\s)\*\w"),
    ("zustand", "gemeinsamer Zustand ohne Sperre, Aufruf einer Funktion mit Bedingungen", r""),
)


def leer(text):
    """The source with comments, strings and characters blanked, same length: what is left is code."""
    out, i, n = list(text), 0, len(text)
    def weg(a, b):
        for k in range(a, b):
            if out[k] != "\n":
                out[k] = " "
    while i < n:
        if text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
        elif text.startswith("/*", i):
            tiefe, j = 1, i + 2
            while j < n and tiefe:
                if text.startswith("/*", j):
                    tiefe, j = tiefe + 1, j + 2
                elif text.startswith("*/", j):
                    tiefe, j = tiefe - 1, j + 2
                else:
                    j += 1
        elif m := re.compile(r'b?r(#*)"').match(text, i) if (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")) else None:
            e = text.find('"' + m[1], m.end())
            j = n if e < 0 else e + 1 + len(m[1])
        elif text[i] == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            j += 1
        elif m := re.compile(r"'(\\.[^']*|[^\\'])'").match(text, i):
            j = m.end()
        else:
            i += 1
            continue
        weg(i, min(j, n))
        i = j
    return "".join(out)


def ende(code, a):
    """The end of the item or block whose first `{` or `;` outside of brackets follows `a`."""
    tiefe = 0
    for i in range(a, len(code)):
        tiefe += {"(": 1, "[": 1, ")": -1, "]": -1}.get(code[i], 0)
        if code[i] in "{;" and tiefe == 0:
            break
    else:
        return len(code)
    if code[i] == ";":
        return i + 1
    for j in range(i, len(code)):
        tiefe += {"{": 1, "}": -1}.get(code[j], 0)
        if tiefe == 0:
            return j + 1
    return len(code)


def stellen(text, pfad=""):
    """[(line, class, first line, text with its reason)] of every outermost unsafe place."""
    code, out, bis = leer(text), [], 0
    for m in re.finditer(r"\bunsafe\b(?=\s*(\{|fn\b|impl\b|trait\b|extern\b|\(?\w*\)?\s*\{))", code):
        if m.start() < bis:
            continue
        # a type `unsafe extern "C" fn(…)` is no place
        if re.match(r"unsafe\s+(extern\s+)?(\s*)fn\s*\(", code[m.start():]):
            continue
        bis = ende(code, m.end())
        # the comment and attributes right above belong to it
        anfang = text.rfind("\n", 0, m.start()) + 1
        while anfang and re.match(r"\s*(//|#\[)", text[text.rfind("\n", 0, anfang - 1) + 1:anfang]):
            anfang = text.rfind("\n", 0, anfang - 1) + 1
        rumpf = code[m.start():bis]
        klasse = next(k for k, _, muster in KLASSEN if re.search(muster, rumpf) or k in ("benutzerspeicher", "seitentabelle") and re.search(muster, text[anfang:bis])
                      or k == "dma" and re.search(muster, pfad) or k == "seitentabelle" and "/paging" in pfad)
        zeile = text.count("\n", 0, m.start()) + 1
        out.append((zeile, klasse, " ".join(text[m.start():bis].split())[:110], text[anfang:bis]))
    return out


def dateien():
    namen = subprocess.run(["git", "ls-files", "-z", "--", *(p for _, p in BEREICHE)], cwd=ROOT, check=True, capture_output=True, text=True).stdout.split("\0")
    out = {}
    for n in sorted(x for x in namen if x.endswith(".rs")):
        s = stellen((ROOT / n).read_text(encoding="utf-8"), n)
        if s:
            out[n] = s
    return out


def abdruck(orte):
    """The digest of all places of a file, without what formatting changes."""
    return hashlib.sha256("\0".join(" ".join(t.split()) for *_, t in orte).encode()).hexdigest()[:24]


def buch(pfad=BUCH):
    """{file: {reader: (digest, date)}}"""
    return {k: {n: tuple(v) for n, v in e.items()} for k, e in tomllib.loads(pfad.read_text(encoding="utf-8")).get("gelesen", {}).items()} if pfad.exists() else {}


def gelesen(alle, eintraege):
    """The files that somebody has read as they stand now."""
    return {d for d, orte in alle.items() if any(v[0] == abdruck(orte) for v in eintraege.get(d, {}).values())}


def uebersicht(alle, fertig):
    namen = [k for k, _, _ in KLASSEN]
    zeilen = ["| Bereich | " + " | ".join(namen) + " | zusammen | gelesen |", "|---" * (len(namen) + 3) + "|"]
    for bereich, vorn in BEREICHE:
        teil = {d: o for d, o in alle.items() if d.startswith(vorn)}
        z = Counter(k for o in teil.values() for _, k, *_ in o)
        zeilen.append(f"| {bereich} | " + " | ".join(str(z[k]) for k in namen) + f" | {sum(z.values())} | {sum(len(o) for d, o in teil.items() if d in fertig)} |")
    return zeilen


def autoren(datei):
    r = subprocess.run(["git", "log", "--format=%an", "--", datei], cwd=ROOT, capture_output=True, text=True)
    return set(r.stdout.split("\n")) - {""}


def pruefen(alle, eintraege, wer=autoren):
    schlecht = []
    for datei, leser in sorted(eintraege.items()):
        if datei not in alle:
            schlecht.append(f"{datei}: im Buch, hat aber kein unsafe mehr")
        for name, (summe, tag) in leser.items():
            if not re.fullmatch(r"[0-9a-f]{24}", summe) or not re.fullmatch(r"\d{4}-\d\d-\d\d", tag):
                schlecht.append(f"{datei}: Eintrag von {name} ist unleserlich")
            if datei in alle and wer(datei) == {name}:
                schlecht.append(f"{datei}: {name} hat sie allein geschrieben und ist keine zweite Person")
    return schlecht


def eintragen(name, namen, alle, pfad=BUCH):
    e = buch(pfad)
    for d in namen:
        if d not in alle:
            raise SystemExit(f"{d}: keine Datei mit unsafe in {', '.join(p for _, p in BEREICHE)}")
        e.setdefault(d, {})[name] = (abdruck(alle[d]), date.today().isoformat())
    kopf = "# Who has read the unsafe places of a file, in which form and when (tools/ci/unsafe_liste.py gelesen NAME FILE…). Not edited by hand.\n"
    zeilen = [f'[gelesen."{d}"]\n' + "".join(f'"{n}" = ["{s}", "{t}"]\n' for n, (s, t) in sorted(leser.items())) for d, leser in sorted(e.items())]
    pfad.write_text(kopf + "\n" + "\n".join(zeilen), encoding="utf-8")


PROBE = r'''
// unsafe { nur ein Kommentar }
const S: &str = "unsafe { }";
/// Doku
// SAFETY: die Seite gehört uns
unsafe fn eins(p: *mut u8, f: [u8; 4]) -> [u8; 2] { *p = 1; unsafe { invlpg(p) } }
fn zwei() {
    // SAFETY: Register des Geräts
    let v = unsafe { core::ptr::read_volatile(BASIS as *const u32) };
    let f: unsafe extern "C" fn(u8) = x;
    let c = '{'; /* unsafe { } */
}
// SAFETY: nur ein Kern
unsafe impl Send for X {}
'''


def selbsttest():
    s = stellen(PROBE)
    faelle = [
        ("Stellen, nicht Kommentar, Text oder Typ", [(z, k) for z, k, *_ in s], [(6, "seitentabelle"), (9, "register"), (14, "zusage")]),
        ("die Begründung gehört dazu", ["SAFETY" in t for *_, t in s], [True] * 3),
        ("Format zählt nicht, Inhalt schon", [abdruck(stellen(PROBE.replace(a, b))) == abdruck(s) for a, b in (
            ("{ *p = 1;", "{\n    *p = 1;"), ("die Seite gehört uns", "irgendwas"), ("*p = 1", "*p = 2"), ("let c =", "let cc ="))], [True, False, False, True]),
    ]
    alle = {"kernel/ultar-kern/src/x.rs": s, "kernel/ultar-loader/src/y.rs": s[:1]}
    import tempfile
    with tempfile.TemporaryDirectory() as t:
        p = Path(t) / "b.toml"
        eintragen("Zweite Person", ["kernel/ultar-kern/src/x.rs"], alle, p)
        e = buch(p)
    faelle += [
        ("gelesen gilt für diese Fassung", gelesen(alle, e), {"kernel/ultar-kern/src/x.rs"}),
        ("nach einer Änderung nicht mehr", gelesen({"kernel/ultar-kern/src/x.rs": s[:2]}, e), set()),
        ("Übersicht", uebersicht(alle, gelesen(alle, e))[2].split("|")[-3:-1], [" 3 ", " 3 "]),
        ("wer allein schrieb, ist keine zweite Person", len(pruefen(alle, e, lambda _: {"Zweite Person"})), 1),
        ("zwei Autoren: gut; Datei weg: Befund", [len(pruefen(a, e, lambda _: {"A", "Zweite Person"})) for a in (alle, {})], [0, 1]),
    ]
    falsch = [f"FAIL  {n}: {got!r} statt {want!r}" for n, got, want in faelle if got != want]
    print("\n".join(falsch + [f"UNSAFE-SELBSTTEST: {'FEHLER' if falsch else 'ALLES OK'} ({len(faelle)} Fälle)"]))
    return 1 if falsch else 0


def main(a):
    if a == ["--selbsttest"]:
        return selbsttest()
    alle, eintraege = dateien(), buch()
    fertig = gelesen(alle, eintraege)
    rang = [k for k, _, _ in KLASSEN]
    if a[:1] == ["gelesen"] and len(a) >= 3:
        eintragen(a[1], a[2:], alle)
        print(f"UNSAFE-LISTE: {len(a) - 2} Datei(en) von {a[1]} gelesen")
        return 0
    if a[:1] == ["liste"] and len(a) <= 2:
        orte = sorted((rang.index(k), d, z, t) for d, o in alle.items() for z, k, t, _ in o if a[1:] in ([], [k]))
        print("\n".join(f"{d}:{z}: {rang[r]}: {t}" for r, d, z, t in orte))
        return 0
    if a[:1] == ["offen"] and len(a) <= 2:
        for r, d in sorted((min(rang.index(k) for _, k, *_ in o), d) for d, o in alle.items() if d not in fertig):
            z = Counter(k for _, k, *_ in alle[d])
            if a[1:] in ([], [rang[r]]):
                print(f"{d}: " + ", ".join(f"{z[k]} {k}" for k in rang if z[k]))
        return 0
    if a not in ([], ["--pruefen"]):
        sys.exit(__doc__)
    schlecht = pruefen(alle, eintraege) if a else []
    print("\n".join(uebersicht(alle, fertig) + [f"FAIL  {s}" for s in schlecht]))
    zahl, da = sum(map(len, alle.values())), sum(len(alle[d]) for d in fertig)
    print(f"UNSAFE-LISTE: {'FEHLER' if schlecht else 'OK'} ({zahl} Stellen in {len(alle)} Dateien, {da} von einer zweiten Person gelesen)")
    return 1 if schlecht else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
