# Fonts of the browser's engine – where each file comes from

These fonts are packed into the bundle of the full browser engine (`tools/release/web-bundle.sh`,
`share/fonts/web`; the Thai files lie in `../packs/Thai`), so that pages in Chinese, Japanese, Korean and Thai show their letters (OFFEN-PLAN
2.10b; before, WebKit drew a box for every such letter, `external/wpe-host/examples/glyphs.rs`). The
system's own interface loads the same files as font packs from `/usr/share/ultar/fonts` since 2026-12-24
(`scripts/font-packs.sh`). Every file is shipped **unmodified**.

Added on 2026-12-21 from Ubuntu 26.10 packages of the build server, copied from the installed files:

| File | Package (version) | Path of the package | Bytes | SHA-256 | Licence |
|---|---|---|---|---|---|
| `DroidSansFallbackFull.ttf` | `fonts-droid-fallback` (1:8.1.0r7-1~1.gbp36536bbuild1) | `/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf` | 4033420 | `acb6440a713d880a13a21b468ba7cd43f5a2b2934972e51be791c880730777b8` | Apache 2.0 (`LICENSE-Apache-2.0.txt`; "Copyright © 2006–2010 Google Corp.", upstream android.googlesource.com/platform/frameworks/base) |
| `NanumGothic.ttf` | `fonts-nanum` (20250212-1, installed on the build server for this on 2026-12-21) | `/usr/share/fonts/truetype/nanum/NanumGothic.ttf` | 4691820 | `48a28e97b34fc8e5b157657633670cd1b7de126cfc414da65ce9c3d5bc8be733` | SIL OFL 1.1 with reserved font names (`LICENSE-Nanum.txt`, the package's copyright file; "Copyright (c) 2010, NAVER Corporation") |
| `NotoSansThai-Regular.ttf` | `fonts-noto-core` (20201225-6) | `/usr/share/fonts/truetype/noto/NotoSansThai-Regular.ttf` | 37744 | `dfbd5ed0f1e68c3cbc51aa08f646d1ab0e68e7c4ceab70a69e465225ff701f93` | SIL OFL 1.1 (`../OFL.txt`) |
| `NotoSansThai-Bold.ttf` | `fonts-noto-core` (20201225-6) | `/usr/share/fonts/truetype/noto/NotoSansThai-Bold.ttf` | 37788 | `97bbc8ea98328325285f2f552228c7aac1db39d8f38f0096a61ba7df1f1f780e` | SIL OFL 1.1 (`../OFL.txt`) |

Droid Sans Fallback covers the Han characters of Chinese and Japanese, Hiragana and Katakana in one face
of 4 MB, but most Hangul syllables are missing in it (`glyphs.rs`: Korean 1 of 8): Nanum Gothic (4.7 MB)
covers Korean. Noto Sans CJK would be about 20 MB per weight. A later change to Noto Sans CJK is a
size decision for the TV box (OFFEN-PLAN 2.10b).
