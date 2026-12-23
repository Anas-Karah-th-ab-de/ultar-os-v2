# vendor/ntfs

The `ntfs` crate 0.4.0 (Colin Finck, MIT OR Apache-2.0; licences beside the source), copied so
that fixes for hostile volumes can be carried, each marked "Ultar:":

- `src/index_entry.rs`, `validate_size` – an index entry that reports a length below its own
  header is refused instead of panicking later;
- `src/index_record.rs`, `src/structured_values/index_root.rs` – record sizes from the disk are
  bounded, sums saturate, entry ranges that run backwards are refused;
- `src/index.rs` – the in-order walk and the search of an index stop after 32 subnode levels and
  65536 subnodes read: a subnode that names itself or an ancestor made both descend forever
  (fuzzing, main run 48773837532; regression input `tools/fuzz/regressions/ntfs/index-subnode-cycle`).

- `src/attribute.rs`, `compression_unit_exponent` – the exponent of a compression unit is readable, so
  that `ultar-ntfs` can unpack LZNT1-compressed files (OFFEN 9.10b); an addition, no fix.

- `src/attribute.rs`, `src/structured_values/attribute_list.rs`,
  `src/attribute_value/attribute_list_non_resident.rs` – a value stretched over several File Records (a
  strongly fragmented file) is put together by type, name and first cluster; it was matched by the
  instance number, which is unique only within one record: such a file read as empty, without an error
  (found 2026-12-23 with a 2.2-GiB file, OFFEN 9.10a); `each_data_run` and `initialized_size` are
  additions: the runs of such a value at once, and where its written part ends.

Everything else is unchanged, except one `allow` at the top of `src/lib.rs` for a lint of newer
compilers and the manifest without its example and development dependencies. The fixes should go
upstream; when a release has them, this copy can go.
