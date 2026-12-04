# vendor/ntfs

The `ntfs` crate 0.4.0 (Colin Finck, MIT OR Apache-2.0; licences beside the source), copied so
that one fix can be carried: `src/index_entry.rs`, `validate_size` – an index entry that reports a
length below its own header is refused instead of panicking later (marked "Ultar:"). Everything else
is unchanged, except one `allow` at the top of `src/lib.rs` for a lint of newer compilers and the
manifest without its example and development dependencies. The fix should go upstream; when a release has it, this copy can go.
