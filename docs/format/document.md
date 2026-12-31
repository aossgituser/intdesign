# Native documents and external references

[Format index](README.md) · [Rust reader](../../src/plan/document.rs) · [Independent reader](../../tools/native_document.py)

The checks below cover 19 modern plans and 12 modern layouts, plus one legacy plan and one legacy layout. Offsets are zero based, lengths are bytes and all native integers below are unsigned little endian. The viewer accepts plans only.

## Outer directory

Legacy starts directly with the stream described below. Modern files begin with the [six-byte signature](README.md#plan-header-and-primitives) followed by six words. Each word is four bytes in X17, eight in X18. Each pair is an **absolute file offset and byte length**. Validate addition, containment and order before slicing. Offsets refer to the uncompressed member.

| Section | X17 pair offsets | X18 pair offsets | Checks |
| --- | --- | --- | --- |
| Native stream | 6, 10 | 6, 14 | Starts at 30 or 54 in the samples. First six bytes repeat the outer signature. |
| File references | 14, 18 | 22, 30 | Starts immediately after the stream in all 31 modern files. |
| Final section | 22, 26 | 38, 46 | One zero byte ending at EOF in all 31 files. Its function is unknown. |

Twelve documents have a total of 7,911 zero bytes between the reference table and the final section. Use the directory even when sections appear contiguous. No semantics have been established for these gaps.

## Native stream

1. Read the six-byte signature. At stream +6 read a u32 preview length P. The P bytes at +10 hold one PNG including its own signature and final IEND chunk. This accounted for 2,319,815 bytes in 33 documents. The viewer skips the preview by length.
2. Read a u32 pair count at +10+P. Each pair comprises two fields, each a u32 byte count L, L bytes and one extra zero byte. Both keys and values can contain embedded zeroes. There were 17 pairs in each sample. The two legacy documents include readable save history labels. Modern values and keys remain opaque. Use the lengths even when the payload looks like text.
3. The next u32 is 1 in all 20 plans and 2 in all 13 layouts. It selects the document type independently of the filename. A layout can share a plan's file signature.
4. The range after this discriminator through the exclusive end of the stream is the object search range. It contains additional settings, defaults, records and intervening bytes. Its first byte need not begin a record. All 33 ranges together occupy 2,039,738,213 of the 2,042,504,862 uncompressed native bytes. These are bounds, not a measure of decoded content.

The independent inventory and viewer use these bounds. The viewer excludes preview bytes, metadata, link records and trailing bytes from object and style searches. A synthetic fixture embeds valid-looking floor records outside the object range to exercise this distinction.

## Reference table

The modern section starts with a u32 count. For each entry at E, the first 16 bytes are a binary lookup identifier. Bytes E+16 through E+38 are zero in the corpus. The u8 at E+39 determines the layout. For both variants, read a u32 length, that many path bytes, and a zero terminator. Let N be the first byte after the terminator.

| Variant | Path length field | Additional bytes | Role code | Next entry |
| ---: | ---: | --- | --- | --- |
| 1 | E+40 | None | u32 at N | N+4 |
| 0 | E+41 | E+40 zero and 16 zero bytes at N in the samples | u32 at N+16 | N+20 |

The declared counts consume exactly 400,149 bytes in 31 tables. The 18 variant 0 entries reference plan documents. Fourteen have role 0 in layouts, three have role 1 in plans and one has role 22 in a layout. The 3,044 variant 1 entries refer to external assets. Role codes distinguish uses of files with the same extension. Their full enumeration remains open. All plan references and 3,042 asset paths match ZIP member names by path suffix. Two layout references lack an exact suffix match, one JPG in Post Frame Design and one PDF in Silverton. This does not establish that their content is absent.

The [texture reader](../../src/plan/textures.rs) compares identifiers to the binary fields of [materials](library.md). Only a single filename after the final `/Assets/` can be resolved. The saved host path is never opened. Unsupported or incomplete link tables disable texture resolution while leaving the object scan bounded.

## Export manifest

Sixteen modern archives carry a root `manifest.json` with `manifest_version` 5, `filename_encoding` Windows-1252 and `schema_version` 13, 14, 18 or 20. These are independent of the native document signature. The legacy ZIP has no such manifest.

* `original_export_path` is the staging prefix. Thirteen manifests have `unmanaged_files_in_export` with 2,193 pairs of `original_path` and `exported`. Removing the staging prefix from the exported path yields a member name for all 2,191 distinct pairs of archive and destination. Multiple source entries can share a destination.
* `project_name_from_doc` occurs in 13 manifests. Three include `parent_child_content_connections` with eight parent entries in total. Parents and children have `name` and `handle` strings. The connections include layout to plan and plan to asset relationships. Three manifests omit the unmanaged file list. Always enumerate ZIP members.
* The arrays `export_errors`, `exported_files`, `missing_resource_parents`, `missing_resource_relinks`, `projects` and `resources` are empty here. The optional `parent_child_managed_connections` and `parent_child_metadata_connections` arrays are also empty wherever present. Their element schemas are unknown.

Export paths can identify the authoring computer. The inventory and tests need no local access to those paths and do not print them.

### New furniture images

The [native export path](../../src/native.rs) uses a new ZIP member in `Assets/` for each distinct encoded PNG. Its ASCII filename includes a source-dependent digest so that a second export from a previously furnished plan can add the same image without replacing the first one. For a project with the observed root manifest, concatenate `original_export_path` and the member name. Use that same string for the native reference and the `exported` and `original_path` values of a new unmanaged file entry. This is a staging name. The writer never reads or writes the host path. Create the unmanaged list if absent, and leave the manifest untouched when no new files are needed.

Append each [material](library.md#writing-new-materials) image reference immediately before the end of the plan's reference section. It consists of a fresh 16-byte identifier, 23 zero bytes, variant byte 1, a u32 byte length followed by the path and a zero terminator, and u32 role 3. The plan's reference count increases by the number of new images. The entry costs 49 bytes plus the path length. Existing references retain their order. Update the reference length and trailing section offset in addition to the offsets affected by the changed object stream. Preserve padding between sections.

This describes the experimental writer for project copies. The samples establish the link format and the staging prefix. Resaving a generated reference with Chief Architect and checking the managed-file relationships remain open tests. Loose plans cannot carry an embedded ZIP image. The full export rejects new texture requirements there, and geometry-only export skips them.
