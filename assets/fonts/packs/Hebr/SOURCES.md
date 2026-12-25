# Font pack `Hebr` (Hebrew script) – where each file comes from

A font pack (`platform/ultar-ui/src/text/font_packs.rs`, `docs/archiv/integration/sprachpakete.md`): a
language whose `lang.toml` says `script = "Hebr"` gets these faces at run time. Debug builds read
this folder; the system reads `/usr/share/ultar/fonts/Hebr/` (image) and `/data/ultar/fonts/Hebr/`
(signed package of kind `font`).

Source: the official distribution repository of the Noto project,
<https://github.com/notofonts/notofonts.github.io>, branch `main` at commit
`1849072fd17c2f59a818adde39331cddbbf77bec` (2026-12-04), paths
`fonts/NotoSansHebrew/unhinted/ttf/<file>`. Unhinted static TTF instances, files unmodified (no
subsetting, no renaming). Fetched on 2026-12-04 twice – on the build server 192.168.100.12 and in
the work container – with identical SHA-256. Licence: SIL Open Font License 1.1, full text in
`OFL.txt` (`fonts/LICENSE` of the same commit, identical to `assets/fonts/OFL.txt`).

| File | Version | Weight | Bytes | SHA-256 |
|---|---|---|---|---|
| `NotoSansHebrew-Regular.ttf` | Version 3.001 | 400 | 16836 | `04272f5600d0ec816d31d0df73b23aa8d3501ea359ebe820da31c11ffcf00853` |
| `NotoSansHebrew-Medium.ttf` | Version 3.001 | 500 | 16948 | `fe7bcc05fd42905e824d07092c059d380dcd89b6fd733cca2688749a05f635a7` |
| `NotoSansHebrew-SemiBold.ttf` | Version 3.001 | 600 | 16964 | `e6d0059bef465781da0258d9b7631cf63c18963a016be0987e50611a1db4aa90` |
| `NotoSansHebrew-Bold.ttf` | Version 3.001 | 700 | 16900 | `dfdb3056de1f4542b888c77a1a8a750548a802e271479f56e52152423b64dde8` |

Cyrillic and Greek need no pack: the embedded Noto Sans and Noto Sans Mono
(`assets/fonts`, from the same repository, project `notofonts/latin-greek-cyrillic`) contain both
scripts; `font_packs::BUILT_IN_SCRIPTS` lists them. A folder `Cyrl/` or `Grek/` would only be read
for characters those faces lack.
