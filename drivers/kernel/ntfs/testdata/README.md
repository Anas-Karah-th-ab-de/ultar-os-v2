`testfs1` is the test volume of the `ntfs` crate (https://github.com/ColinFinck/ntfs, MIT OR
Apache-2.0, © Colin Finck), copied unchanged: 2 MiB, made with `mkntfs -c 512 -L mylabel` and filled
by its `create-testfs1.sh` (`empty-file`, `file-with-12345`, `1000-bytes-file`, `sparse-file`,
`many_subdirs/1…512`). `gepackt` (2 MiB, 21.12.2026) was made with `mkntfs -c 4096 -L GEPACKT` and filled through
`ntfs-3g -o compression` (ntfs-3g 2022.10.3) into the folder `gepackt`, marked compressed
(`system.ntfs_attrib_be` 0x810): `text.txt` (4000 lines `Zeile NNNNNN: das ist gut zu packen`),
`gemischt.bin` (70 000 bytes of that text, 70 000 random bytes of Python's `random.seed(1)`,
140 000 zeros, 33 333 bytes of the text) and `klein.txt` (`hallo`, resident).
`stuecke` (2 MiB, 23.12.2026) was made with `mkntfs -c 512 -L STUECKE` and one file through ntfs-3g, `stuecke.bin`
(1 024 077 bytes): 512 bytes `(k * 7 + i) & 255` at every `k * 1024` for k below 1000, holes between.
