# Font pack `Zsym` (symbols) – where the file comes from

A font pack (`platform/ultar-ui/src/text/font_packs.rs`, `docs/archiv/integration/sprachpakete.md`) for what the
embedded Noto faces lack: arrows, dingbats, miscellaneous symbols and the older emoticons (U+1F600 …), drawn in the
colour of the text. The toolkit looks for `Zsye` (emoji) first; no such pack is shipped, so emoji newer than this
face show as "missing".

`DejaVuSans.ttf`: DejaVu Sans 2.37, 759720 bytes, SHA-256
`ae7b7855e115a5966d8b1b3f80f254ccc117ec86f9965e202ee2940453837280`, copied unmodified on 2026-12-24 from the installed
package `fonts-dejavu-core` (2.37-8; its DejaVu Sans Mono is byte for byte `assets/fonts/DejaVuSansMono.ttf`).
Licence: Bitstream Vera Fonts with public-domain DejaVu changes, `LICENSE-DejaVu.txt`.
