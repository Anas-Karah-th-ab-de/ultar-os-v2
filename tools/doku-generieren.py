#!/usr/bin/env python3
"""Writes the lists in docs/referenz/ that come from the code, so nobody maintains them by hand.

  doku-generieren.py            writes docs/referenz/DIENSTE.md and docs/referenz/APPS.md
  doku-generieren.py --pruefen  exit 1 when a list does not match the code (called by tools/doku-check.py)

Sources: rootfs/etc/ultar/services/*.toml, apps/*/ultar-app.toml, tools/vm/system-apps.sh.
"""
import glob
import os
import re
import sys
import tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, 'docs', 'referenz')
HEAD = ('# %s\n\nErzeugt von `tools/doku-generieren.py` aus %s · Für: %s\n\n'
        '**Nicht von Hand ändern.** Quelle ändern und das Werkzeug neu laufen lassen.\n\n')


def load(path):
    with open(path, 'rb') as f:
        return tomllib.load(f)


def names(values):
    return ', '.join('`%s`' % v for v in values) if values else '–'


def services():
    rows = []
    for path in sorted(glob.glob(os.path.join(ROOT, 'rootfs/etc/ultar/services/*.toml'))):
        d = load(path)
        start = ('bei Bedarf' if d.get('wake') else 'durch das System' if d.get('manual')
                 else 'nur mit freigegebenem Gerät' if d.get('geraete') else 'beim Start')
        rows.append('| `%s` | %s | %s | %s | %s | %s |' % (
            os.path.basename(path)[:-5], d.get('user', 'root'), names(d.get('rights', [])), d.get('netz', 'ohne Angabe'),
            ', '.join(d.get('editions', [])) or 'alle', start))
    text = HEAD % ('Dienste und ihre Rechte', '`rootfs/etc/ultar/services/`', 'Entwickler, Sicherheitsprüfer')
    text += ('%d Dienstdateien. „Kennung“ ist die Benutzernummer. Bedeutung der Rechte: [technik/kern.md](../technik/kern.md).\n\n'
             '| Dienst | Kennung | Kernrechte | Netz | Ausgabe | Startet |\n|---|---|---|---|---|---|\n' % len(rows))
    return text + '\n'.join(rows) + '\n'


def apps():
    with open(os.path.join(ROOT, 'tools/vm/system-apps.sh'), encoding='utf-8') as f:
        block = re.search(r'SYSTEM_APPS="settings.*', f.read()).group(0)
    desktop = set(re.findall(r'(ultar-[a-z]+):', block))
    rows = []
    for path in sorted(glob.glob(os.path.join(ROOT, 'apps/*/ultar-app.toml'))):
        d = load(path)
        crate = os.path.basename(os.path.dirname(path))
        perm = d.get('permissions', {})
        rows.append('| `%s` | `%s` | %s | %s | %s | %s |' % (
            d['id'], crate, 'ja' if crate in desktop else 'nein', perm.get('network', 'none'),
            names(perm.get('files', [])), len(perm.get('bus', []))))
    text = HEAD % ('System-Apps und ihre Rechte', '`apps/*/ultar-app.toml` und `tools/vm/system-apps.sh`', 'Entwickler, Sicherheitsprüfer')
    text += ('%d Manifeste. „Bus“ ist die Zahl der erlaubten Aufrufe; sie stehen im Manifest.\n\n'
             '| Kennung | Ordner unter `apps/` | Im Desktop-Abbild | Netz | Dateibereiche | Bus |\n|---|---|---|---|---|---|\n' % len(rows))
    return text + '\n'.join(rows) + '\n'


def main():
    stale = []
    for name, text in (('DIENSTE.md', services()), ('APPS.md', apps())):
        path = os.path.join(OUT, name)
        old = open(path, encoding='utf-8').read() if os.path.exists(path) else ''
        if old == text:
            continue
        if '--pruefen' in sys.argv[1:]:
            stale.append('docs/referenz/%s does not match the code; run python3 tools/doku-generieren.py' % name)
        else:
            with open(path, 'w', encoding='utf-8') as f:
                f.write(text)
            print('written: docs/referenz/%s' % name)
    for line in stale:
        print(line)
    return 1 if stale else 0


if __name__ == '__main__':
    sys.exit(main())
