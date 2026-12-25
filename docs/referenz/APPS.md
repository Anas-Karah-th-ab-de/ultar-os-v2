# System-Apps und ihre Rechte

Erzeugt von `tools/doku-generieren.py` aus `apps/*/ultar-app.toml` und `tools/vm/system-apps.sh` · Für: Entwickler, Sicherheitsprüfer

**Nicht von Hand ändern.** Quelle ändern und das Werkzeug neu laufen lassen.

21 Manifeste. „Bus“ ist die Zahl der erlaubten Aufrufe; sie stehen im Manifest.

| Kennung | Ordner unter `apps/` | Im Desktop-Abbild | Netz | Dateibereiche | Bus |
|---|---|---|---|---|---|
| `km-code-craft.appbuilder` | `ultar-appbuilder` | nein | none | `documents:rw`, `app:data:rw` | 2 |
| `backup` | `ultar-backup` | ja | none | `app:data:rw`, `home`, `documents:rw`, `desktop`, `downloads`, `media:pictures`, `media:music`, `media:videos`, `removable:rw` | 4 |
| `calendar` | `ultar-calendar` | ja | none | `downloads`, `documents`, `desktop`, `home`, `removable` | 16 |
| `camera` | `ultar-camera` | ja | none | `media:pictures:rw`, `media:videos:rw`, `documents:rw` | 5 |
| `km-code-craft.codewerk` | `ultar-codewerk` | nein | none | `documents:rw`, `app:data:rw` | 1 |
| `disks` | `ultar-disks` | ja | none | – | 8 |
| `doc` | `ultar-doc` | nein | none | `home:rw`, `documents:rw`, `downloads:rw`, `desktop:rw`, `removable:rw` | 16 |
| `editor` | `ultar-editor` | ja | none | `home:rw`, `documents:rw`, `downloads:rw`, `desktop:rw`, `removable:rw` | 15 |
| `files` | `ultar-files` | ja | none | `home:rw`, `documents:rw`, `downloads:rw`, `media:pictures:rw`, `media:music:rw`, `media:videos:rw`, `desktop:rw`, `trash:rw`, `removable:rw` | 28 |
| `images` | `ultar-images` | ja | none | `home`, `documents`, `downloads`, `media:pictures`, `desktop`, `removable` | 16 |
| `manual` | `ultar-manual` | ja | none | – | 1 |
| `media` | `ultar-media` | ja | none | `home`, `documents`, `downloads`, `media:music`, `media:videos`, `desktop`, `removable` | 4 |
| `pdf` | `ultar-pdf` | ja | none | `home:rw`, `documents:rw`, `downloads:rw`, `desktop:rw`, `removable:rw` | 18 |
| `phone` | `ultar-phone` | ja | none | – | 12 |
| `remote` | `ultar-remote` | ja | none | – | 5 |
| `settings` | `ultar-settings` | ja | none | `documents`, `home`, `downloads`, `media:pictures`, `desktop` | 178 |
| `sheet` | `ultar-sheet` | nein | none | `home:rw`, `documents:rw`, `downloads:rw`, `desktop:rw`, `removable:rw` | 16 |
| `store` | `ultar-store` | ja | allowed | `app:data:rw`, `downloads:rw`, `removable` | 21 |
| `tasks` | `ultar-tasks` | ja | none | – | 5 |
| `terminal` | `ultar-terminal` | ja | none | `home:rw`, `documents:rw`, `downloads:rw`, `desktop:rw`, `removable:rw` | 2 |
| `browser` | `ultar-web` | ja | allowed | `downloads:rw` | 11 |
