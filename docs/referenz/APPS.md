# System-Apps und ihre Rechte

Erzeugt von `tools/doku-generieren.py` aus `apps/*/ultar-app.toml` und `tools/vm/system-apps.sh` · Für: Entwickler, Sicherheitsprüfer

**Nicht von Hand ändern.** Quelle ändern und das Werkzeug neu laufen lassen.

19 Manifeste. „Bus“ ist die Zahl der erlaubten Aufrufe; sie stehen im Manifest.

| Kennung | Ordner unter `apps/` | Im Desktop-Abbild | Netz | Dateibereiche | Bus |
|---|---|---|---|---|---|
| `km-code-craft.appbuilder` | `ultar-appbuilder` | nein | none | `documents:rw`, `app:data:rw` | 2 |
| `camera` | `ultar-camera` | ja | none | `media:pictures:rw`, `media:videos:rw`, `documents:rw` | 3 |
| `km-code-craft.codewerk` | `ultar-codewerk` | nein | none | `documents:rw`, `app:data:rw` | 1 |
| `disks` | `ultar-disks` | ja | none | – | 5 |
| `doc` | `ultar-doc` | nein | none | `home:rw`, `documents:rw`, `downloads:rw`, `desktop:rw`, `removable:rw` | 7 |
| `editor` | `ultar-editor` | ja | none | `home:rw`, `documents:rw`, `downloads:rw`, `desktop:rw`, `removable:rw` | 5 |
| `files` | `ultar-files` | ja | none | `home:rw`, `documents:rw`, `downloads:rw`, `media:pictures:rw`, `media:music:rw`, `media:videos:rw`, `desktop:rw`, `trash:rw`, `removable:rw` | 24 |
| `images` | `ultar-images` | ja | none | `home`, `documents`, `downloads`, `media:pictures`, `desktop`, `removable` | 1 |
| `manual` | `ultar-manual` | ja | none | – | 1 |
| `media` | `ultar-media` | ja | none | `home`, `documents`, `downloads`, `media:music`, `media:videos`, `desktop`, `removable` | 2 |
| `pdf` | `ultar-pdf` | ja | none | `home:rw`, `documents:rw`, `downloads:rw`, `desktop:rw`, `removable:rw` | 13 |
| `phone` | `ultar-phone` | ja | none | – | 9 |
| `remote` | `ultar-remote` | ja | none | – | 5 |
| `settings` | `ultar-settings` | ja | none | `documents`, `home`, `downloads`, `media:pictures`, `desktop` | 25 |
| `sheet` | `ultar-sheet` | nein | none | `home:rw`, `documents:rw`, `downloads:rw`, `desktop:rw`, `removable:rw` | 7 |
| `store` | `ultar-store` | ja | allowed | `app:data:rw`, `downloads:rw`, `removable` | 15 |
| `tasks` | `ultar-tasks` | ja | none | – | 5 |
| `terminal` | `ultar-terminal` | ja | none | `home:rw`, `documents:rw`, `downloads:rw`, `desktop:rw`, `removable:rw` | 2 |
| `browser` | `ultar-web` | ja | allowed | `downloads:rw` | 7 |
