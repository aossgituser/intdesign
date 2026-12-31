# Saved views and sparse material tables

[Format index](README.md) · [Section checks](../../tools/stored_views.py) · [Range audit](coverage.md)

In all 31 modern plans and layouts, a region outside the usual record envelopes separates a **215** from the first **70** or **57**. The final part of this region consistently contains a versioned macro collection and the start of the tables below. Other gaps between consecutive **215** records have different contents.

## Type 215 collection and camera boundaries

Run `python3 -B tools/camera_audit.py samples` for independent checks. Before the first outer type 215, identify the contiguous run of nine-byte prefixes ending at its marker. Each is byte 1 followed by an eight-byte little-endian handle, whose upper word is zero in this corpus. The preceding u32 counts all entries, including those after the last outer envelope. Each entry has a prefix. If the handle is new, a complete type 215 follows. Otherwise it identifies a previously serialized nested type 215 in the same document. Validate both alternatives against the enclosing boundaries. The 31 modern documents contain 824 distinct entries counted per document, 502 inline definitions and 322 references. Every reference has exactly one earlier definition.

The next u32 counts saved views. The collection ends two flag bytes before the macro JSON length. Check the count against a separate search for candidate headers. The first view immediately follows the count. With zero views the count and final flags occupy six bytes. The collections together span 27,851,383 bytes, including 595 X17 and 108 X18 views.

| Offset from view start | Encoding | Evidence |
| ---: | --- | --- |
| 0 | 16 bytes | Identifier with version 4 UUID bits under one of the two byte orders |
| 16 | u8 | Zero observed |
| 17 | Four bytes | Unresolved, repeated values occur |
| 21 | u32 | Codes 1, 4, 7 and 254 observed |
| 81 on X17, 33 on X18 | Nine bytes | 40, 41 or 42 hex followed by `00 00 00 00 c9 ff ff ff` |
| 107 on X17, 386 on X18 | u32 N | Number of XY points, followed by N pairs of f64 |
| D after the points | Two f64 | Unit vector in the drawing plane |
| D+16 | f64 | 1 throughout |
| D+24 | Two f64 | Second unit pair. The axis convention is unproven |
| D+888 on X17, D+892 on X18 | Counted string | View title, preceded by u32 6 and u32 0 or 1. Byte 1 follows the terminator |

The two vector lengths agree with one to within 1e−7. There are 959 points, with one point in 653 views. Multi-point data occur in section views. The nine-byte sequence also occurs internally, so use point counts, unit vectors, titles, annotation tables and the final image boundary to reject false starts. This establishes the observed saved-view layout. It does not recover a full camera projection matrix.

### Annotation references

The same table occurs directly after the [numbered groups](README.md#numbered-groups) and inside each view. Read a counted NUL-terminated label, byte zero, a 16-byte identifier, four unassigned bytes and a u32 count. The view form follows f64 0.5 and a zero byte. Each row is a u32 category and a counted NUL-terminated 36-byte canonical UUID string. The categories are 1, 3, 4, 5, 6, 7, 15 and 16 in order. X18 adds 19. Confirm the category sequence before accepting an apparent occurrence.

Convert the textual UUID into 16 bytes in printed order. For each category select the corresponding numbered group and look up the identifier in its definition payloads. Every one of the 351 distinct document-local view bindings resolves to exactly one envelope of the expected type. The 31 document-level tables pass this check too. The audit checks byte occurrence inside the definition. The precise offset inside each definition varies. Display overrides, inheritance and evaluation of annotation fields remain unresolved.

### Saved layer-set reference

In the **view** form only, the byte immediately after the final annotation UUID terminator starts a counted string. Read its u32 byte length, name bytes and one NUL. The end of this field is L. Require the whole field and the next 33 bytes to fit before the preview length. The position depends on the annotation table and text lengths. A search for the first matching layer-set title in a view can incorrectly select an annotation label.

Resolve the raw title without trimming or case folding against the [layer sets of this document](surfaces.md#saved-camera-layers). Retain unknown and ambiguous titles without substituting another set. The 703 references occupy 16,804 bytes and represent 150 distinct document-local titles. Exactly 594 of 595 X17 and all 108 X18 references have a unique match. In the Silverton plan, Bath Overview names `3D Camera View, Dollhouse No Pool`. A directory entry reads `3D Camera, Dollhouse No Pool`. The extra word prevents an exact match. The appropriate fallback remains unknown.

| Offset from L | Encoding | Observations |
| --- | --- | --- |
| 0 | Five bytes | Each 0 or 1. The fourth byte was always zero |
| 5 | f64 | 0, 0.08, 0.09, 0.2, 0.5, 0.8 or 1 |
| 13 | Four bytes | First two 0 or 1, last two 0 and 1 |
| 17 | 16 bytes | A second identifier with little-endian GUID version 4 bits. Unique within each document in 703 cases |
| 33 | Six bytes | Five zeros and FE hex throughout |

The second identifier differs from the view's initial identifier, even after swapping the byte order of the first three UUID fields. Its referent and the roles of the flags and scalar remain unresolved. Only the counted title and secondary identifier contribute newly classified bytes.

For each uniquely resolved title, compare the set of raw layer IDs having bit 0 of the first flag set with the corresponding collection for the name trailing the directory. All 702 resolved views differ from that document selection by 40 to 132 IDs. Compare IDs rather than row positions. These are stored visibility candidates. The live application may also apply overrides, dependencies or other display rules.

The Post Frame Design plan gives a visual cross-check. Of 239 layers, 72 have the first flag bit set for `3D Framing - All`, 17 for `3D Framing - Roof Only`, and 102 for `Overview`. Their original JPEGs show respectively the whole framing assembly, the isolated roof frame and the finished exterior. These are embedded previews and may be stale. They do not establish the meaning of every individual flag.

### Inspecting saved views

Run `python3 -B tools/view_index.py samples views.html` with a new output filename, or supply one project archive as the first argument. The [offline index](../../tools/view_index.py) groups the 703 saved views by archive and zero-based plan member, including the 18 entries without an image. Each view has its zero-based index and byte offset in the uncompressed plan. Expand a card to see the layer changes relative to the document selection. The index embeds the original JPEGs and escapes text from the file. Keep the output local when working with private plans.

For a check in Chief Architect Viewer, record the application build and open the corresponding plan and saved view. Compare the actual set title and visible objects, then individual layer checkmarks if available. Use the same camera with alternate layers to separate visibility from projection changes. Keep unsupported controls and missing bindings unresolved. An ordinary overview generated from scratch may have different settings.

### Optional links from type 80

In the modern gallery plans the top-level **80** count equals the number of saved views per plan. A subset contain one direct **378** child. Compare its final 16 bytes with the first 16 bytes of each view in that document, preserving byte order. All 299 X17 and 66 X18 links resolve uniquely with no repeated target in a plan. The remaining 338 views lack this link. The [camera audit](../../tools/camera_audit.py) counts missing or ambiguous targets separately.

Record order is unreliable. In Curran Bath the links target zero-based rows 3 then 0. The observed child sizes vary. Inferring total size as 106 plus 16 times the u32 at +50 fails in Saguaro Kitchen and Saguaro, so use the bounded child end. The link alone establishes neither projection nor clipping. It does not resolve the raw camera code or indicate visibility of framing members. This cross-check leaves the [coverage ledger](coverage.md) unchanged.

### Curran Accessible in Viewer X18

The [project import](../curran/curran-import.jpg) opened without a conversion warning. The [Bath](../curran/bath-title.jpg) and [Kitchen](../curran/kitchen-title.jpg) plan tabs showed Kitchen & Bath. The [Bath](../curran/bath-cabinets.jpg) and [Kitchen](../curran/kitchen-cabinets.jpg) dialogs confirm the set title and checked cabinet rows. The camera rows below are plan display settings. The [regression](../../tests/test_curran_views.py) compares all 36 visible checkboxes to the layer flags, including unchecked rows.

| Plan | Kitchen & Bath checked rows | Walk-Thru checked rows |
| --- | --- | --- |
| Bath | [Orthographic](../curran/bath-camera.jpg) | [Labels, Orthographic, Perspective](../curran/bath-walk-checks.jpg) |
| Kitchen | [Labels, Orthographic, Perspective Overview](../curran/kitchen-camera.jpg) | [Labels, Orthographic, Perspective, Perspective Overview](../curran/kitchen-walk-checks.jpg) |

[Bath callouts](../curran/bath-callouts.jpg) and the [Walk-Thru plan](../curran/bath-walk.jpg) identify B1 Wall Elevation, B2 Sink Section and Sink Camera. In member 121, row 4 has a visible Sink Camera marker despite a zero-length image. B2 has a stored sink section preview. [Kitchen](../curran/kitchen-plan.jpg) shows Island Elev. and Sink Wall, and [Walk-Thru](../curran/kitchen-walk.jpg) shows Kitchen1. Member 123 stores all three previews. Double-clicking markers left the plan visible. Individual camera controls remain unverified.

## Image caches

For each view use the next validated view start or the start of the two final flags as the exclusive end. The image payload ends 99 bytes before that end in X17 or 103 bytes before it in X18. A zero u32 immediately before the footer represents an empty preview. Otherwise require a u32 length and a JPEG spanning exactly the declared number of bytes up to the footer. Check signatures and the final `ff d9`. The first two footer bytes each take values 0 or 1.

All 685 JPEGs identified independently by image scanning fall at these boundaries. They total 25,340,499 bytes in 18 plans and decode at 711 × 400 pixels. Another 18 views have no image. This explains the discrepancy between view counts and the number of image payloads. Unknown settings inside the newly bounded views remain partial in the byte ledger.

Another 17 counted PNGs occupy 622,256 bytes between **97** and **380** or **401**. These are narrow strips sized 754 × 125 or 760 × 120. Their placement is unverified. The same signature, length and IEND checks also recover 380 PNGs inside **39** and **79**. They are separate from the [direct picture records](layout.md#picture-records).

To save the original bytes run `python3 -B tools/byte_audit.py samples --media samples/renders/native` with a new output directory. The [cache](../../README.md#offline-sample-cache) can index the files. Names use the archive basename including extension, zero-based archive member number, field label and uncompressed byte offset. For example the label `view-jpeg` identifies a saved view candidate. The 1,351 files include the above images, 33 native document previews and 236 direct pictures. The exporter never opens an embedded path.

## Macro metadata

The observed string starts with a u32 byte count, then UTF-8 JSON beginning with the bytes for `{\n    "Macros"`, then a zero terminator. Validate the schema and the following two tables in the same document. Treat the text as untrusted data. Never execute macro expressions.

All 31 collections have Version 4 and an array named Macros. Together they contain 99,599 JSON bytes and 228 entries. Each has string fields Name, Value and Context, integer RubyAPIVersion and boolean ShouldEval. Context is owner (116 entries), none (106) or here (6). The API version is 0 in 117 cases and 2 in 111. ShouldEval is true throughout. Scope, evaluation order and other versions remain untested. This separate JSON block does not resolve the opaque metadata next to the document preview.

## Slot tables

1. Immediately after the macro string terminator read a u32 slot count. For each slot read a byte, 0 for absent or 1 followed by a complete **70** record. There are 75 occupied slots in four documents, zero in the others. The function of **70** is uncertain.
2. Advance over byte 1. Read another u32 slot count, then the same presence flags, this time with **57** records. There is no per-record padding. A zero flag consumes a slot without consuming an envelope.
3. Across 13,059 material slots, 563 are empty and 12,496 occupied. In every occupied slot the [material number at C−4](library.md#materials-and-embedded-files) equals the zero-based slot index. The two tables reproduce all independently scanned top-level records of these types, including their exact end offsets.

The observed 0/1 flags are specific to these tables. Extrapolating this rule to mesh and CAD definitions fails the same check.
