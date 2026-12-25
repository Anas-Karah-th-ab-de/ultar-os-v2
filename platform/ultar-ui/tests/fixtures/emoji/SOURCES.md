# Test font: a few emoji

`NotoColorEmoji-Auswahl.ttf` – cut from `fonts/Noto-COLRv1.ttf` of Noto Emoji v2.051
(<https://github.com/googlefonts/noto-emoji>, SHA-256
`0ae57fe58645638523ba35f388d93739d292539a9acb84df5700c81b1e1a28d2`), SIL Open Font License 1.1
(`OFL.txt`), with fontTools:

```
pyftsubset Noto-COLRv1.ttf --layout-features='*' --no-hinting --name-IDs='0,1,2,13,14' \
  --unicodes=U+1F600,U+2764,U+FE0F,U+1F469,U+200D,U+1F4BB,U+1F1F8,U+1F1FE,U+31,U+20E3,U+1F44D,U+1F3FD,U+263A
```

The whole font comes into the image with `scripts/font-packs.sh`; the tests need only these.
