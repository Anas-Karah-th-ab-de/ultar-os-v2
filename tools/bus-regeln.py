#!/usr/bin/env python3
"""Bus-Regeln der Apps aus ihren Manifesten (OFFEN-PLAN 2.7).

   python3 tools/bus-regeln.py            schreibt den erzeugten Abschnitt in rootfs/etc/ultar/bus-policy.toml neu
   python3 tools/bus-regeln.py --check    ändert nichts; Ende 1, wenn der Abschnitt nicht zu den Manifesten passt
   python3 tools/bus-regeln.py --uebernehmen
                                          von Hand geschriebene Regeln einer App (nach dem Zusammenführen zweier
                                          Zweige) samt Kommentar ins Manifest übernehmen, dann neu schreiben

Was eine App am Bus darf, steht an einer Stelle: `[permissions] bus` ihres Manifests, das mit der App unterschrieben
ist. Ein Eintrag ist
   dienst.methode, dienst.*   sie darf das rufen
   fd:dienst.methode          … und dabei eine offene Datei mitgeben
   hears:thema                sie darf das Thema abonnieren
   tells:thema                sie darf das Thema veröffentlichen
   offers:dienst              sie bietet den Dienst an
Was jede App darf (Regel app.*), wird nicht wiederholt. Regeln für Kennungen ohne Manifest (app.foreign,
app.camera.mic …) stehen weiter von Hand in der Datei. Dass beides zusammenpasst, prüft in der CI der Test
`system/core/ultar-launcher/tests/app_manifests.rs`, der selbst rechnet und dieses Skript nicht aufruft."""
import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
POLICY = ROOT / "rootfs/etc/ultar/bus-policy.toml"
START = "# >>> Rules of the apps, made from [permissions] bus of their manifests by tools/bus-regeln.py – do not edit here"
END = "# <<< Rules of the apps"
KEYS = {"": "call", "fd": "pass_fd", "hears": "subscribe", "tells": "publish", "offers": "register"}
ENTRY = re.compile(r"(?:(fd|hears|tells|offers):)?([a-z0-9_*.-]+)")
ORDER = ["register", "publish", "subscribe", "call", "pass_fd"]


def manifests():
    """Kennung -> (Datei, Einträge) jeder App im Repo, nach Kennung geordnet."""
    found = {}
    for path in [*sorted(ROOT.glob("apps/*/ultar-app.toml")), ROOT / "external/ibis-office/host/ultar-app.toml"]:
        table = tomllib.loads(path.read_text())
        found["app." + table["id"]] = (path, table.get("permissions", {}).get("bus", []))
    return dict(sorted(found.items()))


def rule_of(entries, where):
    """Die Regel zu den Einträgen eines Manifests; was keinen Sinn ergibt, beendet das Skript."""
    rule = {key: [] for key in ORDER}
    for entry in entries:
        m = ENTRY.fullmatch(entry)
        if not m or ("." in m[2]) == (m[1] == "offers"):
            sys.exit(f"{where}: „{entry}“ ist kein Bus-Eintrag (dienst.methode, fd:…, hears:…, tells:…, offers:dienst)")
        for key in ["call", "pass_fd"] if m[1] == "fd" else [KEYS[m[1] or ""]]:
            if m[2] not in rule[key]:
                rule[key].append(m[2])
    return rule


def blocks(text):
    """Die von Hand geschriebenen Regelblöcke: (Anfang mit Kommentar, Ende, Regel)."""
    lines, out, i = text.split("\n"), [], 0
    while i < len(lines):
        if lines[i].strip() != "[[rule]]":
            i += 1
            continue
        first = i
        while first > 0 and lines[first - 1].startswith("#") and lines[first - 1] not in (START, END):
            first -= 1
        last = i + 1
        while last < len(lines) and lines[last].strip() and lines[last].strip() != "[[rule]]":
            last += 1
        out.append((first, i, last, tomllib.loads("\n".join(lines[i:last]))["rule"][0]))
        i = last
    return lines, out


def without_section(text):
    if START not in text:
        return text
    head, rest = text.split(START, 1)
    return head.rstrip("\n") + "\n" + rest.split(END, 1)[1].lstrip("\n")


def wrap(names, first, indent):
    """Die Namen als Liste, umgebrochen bei 110 Zeichen; `first` steht vor dem ersten, `]` nach dem letzten."""
    lines, row = [], first
    for n, name in enumerate(names):
        word = f'"{name}"' + ("," if n + 1 < len(names) else "]")
        if len(row) + len(word) > 110:
            lines.append(row.rstrip())
            row = " " * indent
        row += word + " "
    return [*lines, row.rstrip()]


def section(everyone):
    out = [START]
    for identity, (path, entries) in manifests().items():
        rule = rule_of(entries, path.relative_to(ROOT))
        rule = {k: [n for n in names if n not in everyone.get(k, [])] for k, names in rule.items()}
        if not any(rule.values()):
            continue
        out += ["", "[[rule]]", f"# {path.relative_to(ROOT)}", f'identity  = "{identity}"']
        for key in ORDER:
            out += wrap(rule[key], f"{key:<9} = [", 13) if rule[key] else []
    return "\n".join([*out, "", END]) + "\n"


def everyone_of(text):
    rules = [r for r in tomllib.loads(text)["rule"] if r["identity"] == "app.*"]
    return {k: [n for r in rules for n in r.get(k, [])] for k in ORDER}


def by_hand(text):
    """Von Hand geschriebene Regeln für Apps, die ein Manifest haben."""
    known = manifests()
    return [b for b in blocks(text)[1] if b[3]["identity"] in known]


def take_over():
    """Schreibt von Hand geschriebene Regeln in die Manifeste und nimmt sie aus der Bus-Richtlinie."""
    text = without_section(POLICY.read_text())
    known, lines = manifests(), blocks(text)[0]
    for first, start, last, rule in reversed(by_hand(text)):
        path, entries = known[rule["identity"]]
        have = rule_of(entries, path)
        prefix = {v: k for k, v in KEYS.items()}
        new = [
            (f"{prefix[key]}:" if prefix[key] else "") + name
            for key in ORDER
            for name in rule.get(key, [])
            if name not in have[key] and not (key == "call" and name in rule.get("pass_fd", []))
        ]
        note = [line for line in lines[first:start] if line.strip("# ")]
        if new:
            add(path, new, note)
            known = manifests()
        del lines[first:last]
        while first < len(lines) and first > 0 and not lines[first].strip() and not lines[first - 1].strip():
            del lines[first]
        print(f"{rule['identity']}: {len(new)} Einträge nach {path.relative_to(ROOT)}")
    POLICY.write_text("\n".join(lines))


def add(path, new, note):
    """Hängt Einträge an die Liste `bus` des Manifests an, den Kommentar der Regel davor."""
    lines = path.read_text().split("\n")
    at = next(i for i, line in enumerate(lines) if re.match(r"bus\s*=\s*\[", line))
    end = next(i for i in range(at, len(lines)) if "]" in lines[i].split("#")[0])
    code, rest = lines[end].split("]", 1)
    body = lines[at:end] + ([code] if code.strip() else [])
    for i in reversed(range(len(body))):
        entry = body[i].split("#")[0].rstrip()
        if entry.endswith('"'):
            body[i] = entry + "," + body[i][len(entry):]
        if entry:
            break
    rows = wrap(new, " " * 15, 15)
    lines[at : end + 1] = [*note, *body, *rows[:-1], rows[-1] + rest]
    path.write_text("\n".join(lines))


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else ""
    if mode == "--uebernehmen":
        take_over()
    elif mode not in ("", "--check"):
        sys.exit(__doc__)
    text = POLICY.read_text()
    rest = without_section(text)
    hand = [b[3]["identity"] for b in by_hand(rest)]
    if hand:
        sys.exit("von Hand geschriebene Regeln für Apps mit Manifest (python3 tools/bus-regeln.py --uebernehmen): "
                 + ", ".join(sorted(set(hand))))
    new = rest.rstrip("\n") + "\n\n" + section(everyone_of(rest))
    if mode == "--check":
        if new != text:
            sys.exit("bus-policy.toml passt nicht zu den Manifesten: python3 tools/bus-regeln.py")
        print("bus-regeln: Manifeste und Bus-Richtlinie passen zusammen")
    elif new != text:
        POLICY.write_text(new)
        print("bus-regeln: Abschnitt neu geschrieben")


if __name__ == "__main__":
    main()
