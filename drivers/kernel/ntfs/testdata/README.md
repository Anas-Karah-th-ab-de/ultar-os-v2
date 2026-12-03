`testfs1` is the test volume of the `ntfs` crate (https://github.com/ColinFinck/ntfs, MIT OR
Apache-2.0, © Colin Finck), copied unchanged: 2 MiB, made with `mkntfs -c 512 -L mylabel` and filled
by its `create-testfs1.sh` (`empty-file`, `file-with-12345`, `1000-bytes-file`, `sparse-file`,
`many_subdirs/1…512`). This environment has no tool that makes an NTFS volume.
