# CAproj and native plan format

This specification describes the subset projviewer reads and the fields it can patch in a new copy. Evidence comes from the [public sample corpus](../samples.md), controlled byte comparisons and selected checks in Premier. The revision names are the viewer's labels for observed signatures. Other builds may differ. These notes are insufficient for writing a complete compatible plan. The [experimental copy exporter](../../README.md#experimental-chief-architect-copy) preserves the source plan and patches selected fields in a new copy.

The [design library](library.md#embedded-items-in-pvproj-version-5) stores added meshes in a separate `.pvproj`. [Version 6](library.md#furniture-layouts-in-pvproj-version-6) also records built-in models and source deletions. The native writer can [clear a furniture slot](library.md#native-furniture-collections) and [add static furniture](library.md#native-furniture-additions) in supported X17 and X18 plans.

The exporter accepts directly placed X17 and X18 symbols with one [placement tuple](library.md) in their kind 123 record. For edits to existing objects it writes changed little-endian f64 values in that tuple and the matching [type 109 outline](library.md#world-space-outline-in-type-109), plus selected u32 material references in the associated type 114 descriptor. It can also replace an existing shared PNG or JPEG in an archive.

| Offset from placement | Meaning when editing |
| --- | --- |
| +0, +8 | Back centre in plan inches. Add viewer X and negative viewer Z, converted from metres. Correct for the change in the half-depth vector to preserve the footprint centre. |
| +16, +24 | Unit facing vector, rotated by the requested angle in the plan plane |
| +32, +40, +48 | Depth, width and height in inches |
| +56 | Relative top. Add the height difference and the vertical translation to preserve the requested bottom elevation. |
| +68 | Original base datum, never edited |

Local finish changes require a keyed mesh definition and a single nested kind 114 marker. The importer tracks the original offsets of the four-byte material references starting at D+127, using the [descriptor layout](library.md). A selectable mesh batch must resolve to one material ID. No field may also drive another displayed batch. Replacement IDs must already exist as unique plan-scope type 57 materials. Mixed batches, signed defaults and inherited references are excluded. The exporter leaves mesh definitions and shared material definitions untouched.

For resolved X18 ceiling and wall fixtures the writer also accepts an output change at [S+495](library.md#x18-source-table). The design stores an override by its original byte offset. Export requires a unique binding in the fingerprinted source and the original four bytes must match. On a supported vertical spot the editor can also change the full cut off angle and drop off rate. Export writes half the displayed angle at S+483 and the rate at S+487. All three fields are little-endian f32 values. Only changed fields are written. The writer compares all decoded light records on read-back. Zero output leaves the separate light set flags unchanged. The transforms-only option skips lighting.

A loose X18 test copy changed one pendant from 1,970.37 to 1,425 lumens. Three bytes differed, all within S+495 through S+498. Premier X18 Trial 28.3.0.79 opened the copy. Adjust Lights displayed 1,425 lm and the other pendant remained at 1,970 lm. The trial did not allow saving. For a second loose copy the viewer changed 136 spot beams from 175° and 1.5 to 80° and 4.0. Byte comparison found exactly 136 pairs of changed fields. Premier Light Data showed 80.0° and 4.0 on the checked recessed light with 1,200 lumens, tilt −90°, Z −½ inch and Casts Shadows still selected. These checks cover opening loose copies. They do not establish resave compatibility or test an archive in Premier.

The writer checks the source fingerprint and original values, then imports the copy and checks placements and material references by offset. For added furniture it also [resolves the exported plan drawing](library.md#checking-an-inserted-plan-symbol) and compares its linework with the projected mesh. The Modern Bungalow regression compares the plan bytes with the requested translation and local material change, checks unrelated archive members and verifies the reloaded location. Synthetic X17 and X18 fixtures cover rotating, resizing and repainting with the bottom centre held fixed. These checks cannot establish that Chief will open or resave the result.

* [Document directories, previews, metadata, manifests and references](document.md)
* [Stored pictures and layout drawing views](layout.md)
* [Stored views, macro metadata and sparse material slots](views.md)
* [Document settings, history intervals, project fields and line styles](settings.md)
* [Observed record inventory by revision and scope](inventory.md)
* [Byte coverage, reproducible range audit and unresolved fields](coverage.md)
* [Wall profiles, openings, trim and roof planes](architecture.md)
* [Framing members and attached objects](framing.md)
* [CAD definitions, group counts, polylines and extended arcs](drawings.md)
* [Window defaults, trim, custom grilles, blinds and shapes](windows.md)
* [Skylights and roof openings](architecture.md#roof-lights-and-tunnels)
* [Door operations, panels, hardware and signed material references](doors.md)
* [Counted object properties, room names and type links](properties.md)
* [Rooms, slabs, stairs, site meshes, solids and layer sets](surfaces.md)
* [Library meshes, placements, plants, paints and textures](library.md)
* [X17 and X18 electrical placements in floor plans](library.md#electrical-placements-in-floor-plans)
* [X18 electrical fixtures, source offsets and beam settings](library.md#ceiling-mounted-electrical-objects)
* [Material hatch lines, repeat lengths and cached segments](patterns.md)
* [Cabinet assemblies, face layouts and fixtures](cabinets.md)

**Evidence convention**. Byte sequences, offsets and strides describe observations accepted by the linked decoder. Field names and enum descriptions give the current interpretation. Scanning rules, bounds, unit conversions and fallback geometry describe reader behavior. Gaps in tables are undecoded bytes. Treat them as opaque, including bytes that are zero in known samples.

## Container and plan selection

[Archive reader](../../src/import.rs)

A .CAproj in the corpus is a ZIP archive. A legacy .zip can have the same arrangement. Discover members by case-insensitive .plan extension, preserving each full internal path. Layout documents, previews and individual furniture exports are separate from the plan. Sort plan paths lexicographically for stable selection. Resolve an explicit choice by exact path. The native reader takes at most 512 MiB of decompressed plan data. It keeps the archive open for asset lookup.

A project containing multiple plans triggers selection before any model is loaded. Without an explicit choice, the viewer can also prefer a same-stem external export in GLB, DAE, OBJ, glTF order. With no native plan, it can read a single embedded GLB. These are application policies. Use `--plan` for reproducible native tests.

## Plan header and primitives

[Record scanner and floor dispatch](../../src/plan/mod.rs)

| First six bytes, hex | Decoder label |
| --- | --- |
| 01 ca 1a 10 00 00 | X18 |
| 01 ca 7f 0f 00 00 | X17 |
| 01 ca a2 09 00 00 | Legacy, partial |

Numbers use little-endian byte order. Offsets and record numbers in these notes are decimal unless explicitly hexadecimal. u8, u16 and u32 are unsigned integer types, i32 is signed, and f64 is IEEE 754 binary64. Read unaligned fields. The reader converts f64 to f32 for display. A common text form is u32 byte count followed by UTF-8 and sometimes a terminator. Room labels accept 1 through 128 bytes with no control characters.

Unless otherwise stated, plan lengths are inches with Z up. Convert (x,y,z) to viewer metres as 0.0254 × (x,z,−y). A point is two f64 values. A line is 40 bytes with XY origin at +0, unit direction (dx,dy) at +16 and length at +32. Along-line distance s and transverse distance t locate the point origin + s(dx,dy) + t(−dy,dx). Require finite coordinates, direction length within 0.001 of unity and a positive, bounded length.

## Record envelope

| Offset | Type | Meaning |
| ---: | --- | --- |
| 0 | bytes[2] | cd ab |
| 2 | u16 | Record type |
| 4 | u32 | Size S including the four-byte size field |
| 8 | bytes[S − 4] | Payload |

The next byte after a record at B is B + 4 + S. For example, `cd ab 1e 00 08 00 00 00` starts a type 30 record with four payload bytes and total size 12. This example illustrates the envelope only.

Start the plan scan within the [native object range](document.md#native-stream). Variable data can separate records. Search for the marker inside the current parent range. The generic iterator accepts types below 500 and total lengths of at least 12, with the entire record inside the parent. Advance past accepted records. Resume two bytes after a rejected marker. Do not flatten the hierarchy. Some specialized searches deliberately inspect nested markers, for example grouped openings and symbol definitions. Validate each candidate using surrounding fields because the same two bytes can occur in binary data.

## Collection headers

[Collection checks](../../tools/object_tables.py) compare these prefixes against the boundaries of the independently scanned outer envelopes. Offsets below refer to the first marker of the specified collection. Counts are u32. A handle occupies eight little-endian bytes. All upper words observed here were zero, so a u32 plus padding remains possible.

| Type | Prefix before first marker | Repetition | Verified scope |
| --- | --- | --- | --- |
| 30 | Count at −9 | u32 key, byte 1, envelope | 64 plan levels and 13 layout containers |
| 116 | Count at −9 | u32 key, byte 1, envelope | [2,352 mesh definitions](library.md#definition-keys-and-descriptors) |
| 97 | Count at −13 | Byte 1, handle, envelope | 3,878 CAD definitions in 29 modern documents |
| 376 | Count at −13 | Byte 1, handle, envelope | One leading list of 70 in a modern document, before defaults. The scope excludes [nested records](framing.md) |
| 380 | Count at −13 | Byte 1, handle, envelope | Six lists with 140 entries after the numbered groups. Exclude the single type 380 in each default table |
| 401 | Count at −13 | Byte 1, handle, envelope | 93 records in 31 modern documents |
| 80 | Count at −4 modern or −5 legacy | Consecutive envelopes, with a byte 1 before each legacy envelope | 703 modern records and four legacy records |

Require exact adjacency and strictly increasing keys or handles within each table. A handle's position relative to the byte 1 differs from that of a floor or mesh key. No mapping from a type 401 handle to a particular application setting has been established.

### Sparse defaults before the numbered groups

Modern plans and layouts have a table of mixed record types immediately before the [numbered groups](#numbered-groups). Its first populated entry in the gallery is an outer **9**. Some earlier data can include a separate counted type 376 collection, so beginning at the first envelope in the document is unreliable.

1. Locate the first outer type 9 and read a u32 slot count at −14 relative to its marker. The first slot at −10 is empty in every sample.
2. For each slot, read one byte. Zero denotes an absent slot and consumes nothing further. One precedes an eight-byte handle and a complete record envelope. Reject other markers. Only populated slots have a handle. Require strictly increasing handles, allowing skipped values.
3. Check the count against the independently scanned envelopes and intervening empty slot bytes. The end must be the count field of the next table, exactly 21 bytes before the first outer type 129. The first numbered-group handle also exceeds the last default handle in every tested file.

The 23 X17 documents have 103 slots each. The eight X18 documents have 105 each. This accounts for 3,147 present entries and 62 empty slots. The observed tag sequence was identical across plans and layouts of a given revision. Below, each row starts at the zero-based index shown and a dash represents a single empty slot. The tags identify serialization positions. Repeated tags alone cannot identify which UI setting a slot controls.

| Slots | X17 envelope types | X18 envelope types |
| --- | --- | --- |
| 0–15 | `– 9 9 10 6 15 15 15 15 15 346 209 209 209 255 6` | `– 9 9 10 6 15 15 15 15 15 346 209 209 209 255 6` |
| 16–31 | `6 110 110 110 110 110 110 6 267 268 29 43 64 25 110 110` | `6 110 110 110 110 110 110 6 267 268 29 43 64 25 110 110` |
| 32–47 | `– 15 76 76 6 46 46 304 51 6 6 23 9 9 9 9` | `– 15 76 76 6 46 46 304 51 6 6 23 9 9 9 9` |
| 48–63 | `9 9 6 304 304 304 304 140 140 6 6 110 50 304 341 43` | `9 9 6 304 304 304 304 140 140 6 6 110 50 304 341 43` |
| 64–79 | `43 43 43 43 43 43 43 110 348 141 9 6 6 9 9 351` | `43 43 43 43 43 43 110 348 141 9 6 6 9 9 351 110` |
| 80–95 | `110 369 338 110 43 43 28 263 263 281 380 39 50 346 393 398` | `369 338 110 43 43 28 263 263 281 380 39 50 346 393 398 197` |
| 96–104 | `197 196 202 68 68 68 50` | `196 202 68 68 68 50 23 71 55` |

X17 ends at slot 102. X18 has one fewer consecutive type 43 in the run beginning at slot 63, and adds 23, 71 and 55 at slots 102 through 104. Slot 90 in X17 and slot 89 in X18 contain the type 380 mentioned above. Treat the sequence as an observation for these builds. The [audit](../../tools/object_tables.py) reads the actual counts, gaps and handles rather than selecting a table by project name. The [range output](coverage.md#reading-the-ranges) records each prefix as `defaults/<slot>/index`, including any preceding empty slots and the count for the first populated entry.

### Numbered groups

The sequence beginning with the first outer **129** spans 5,358 envelopes in 31 modern documents. At −21 read a group count (17 to 19). Each group starts with u32 category and u32 member count. Each member has a byte 1, an eight-byte handle and a complete envelope. Categories increase strictly. Handles increase strictly across the whole sequence in one document. Observe the following correspondence, including categories with zero members.

| Category | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Envelope | 129 | 305 | 135 | 134 | 320 | 132 | 133 | 310 | 137 | 139 | 23 | 143 | 344 | 345 | 146 | 370 | 413 | 68 | 429 |

Category 12 occurs empty in 12 documents. Category 13 is absent in 19, empty in four and populated in eight. Category 19 occurs in eight. The next field after the final member is a counted, NUL-terminated label. These checks establish the group boundaries and member types. They do not establish each category's UI meaning. Types 23 and 68 also occur elsewhere.

## Floor traversal

Use the **30** table key as the level number. Of 20 plans, 12 start at 0 and eight at 1. Every sampled layout has just one container with key 1, which can contain many drawing views. The viewer falls back to record order when the table cannot be validated. Keep the lowest physical container distinct from a foundation when drawing slabs.

In X17 and X18, bytes at +8, +9 and +10 respectively mark a layout container, the final plan level (consistent with the attic) and a level with key zero (foundation). These checks agree with the document kind, table end and key for all 72 modern containers. Byte +11 remains unresolved. Read a 16-byte GUID at +12, or +8 on the legacy revision. Interpreting the first three GUID fields in little-endian order gives a version 4 UUID on all 77 containers. All 19 modern plans share the same level 1 GUID even when a foundation is absent. GUID reuse between projects precludes assuming global uniqueness.

Scan children inside the type 30 envelope. A floor can contain roof planes without walls. A roof-only level therefore still contributes to the whole-house view.

| Type | Use in the reader |
| --- | --- |
| 6 | Wall with profiles and nested openings |
| 15 | Cabinet |
| 16 | Block with child placements and prisms in world coordinates |
| 21 | [Electrical placements](library.md#electrical-placements-in-floor-plans) on X17 and X18 and [individual light sources](library.md#x18-source-table) on X18 |
| 23 | Room, label and finish data |
| 46, 47 | Stair run and landing |
| 50, 52 | Roof plane and slab |
| 68, 79 | Framing members and containers, audit only |
| 95, 202, 205, 209 | Cached terrain and site meshes |
| 109 | [Separate rectangular countertops](cabinets.md#custom-countertops) on X18 |
| 123 | Placed symbol or plant |
| 263, 281 | Extruded polygon and boundary representation |

Navigation height is an estimate. Level 1 uses zero, other levels use the median recognized placement base, ignoring implausible heights. Fallbacks are −12 inches for level zero and 120 inches per level above level one. Geometry uses the elevations in its own records.

## Coverage and unresolved data

The inventory counts the envelopes seen by the scanner in the public samples. The same tag can occur in defaults, library definitions and placed objects. Interpret it within its parent. The viewer reads selected fields of supported records. An unrecognized envelope is skipped as a unit, and a missing or undecodable style can produce simplified geometry. A successful render cannot establish that a record was reconstructed faithfully.

Known gaps include legacy library mesh bindings, curved and transformed solid edges, framing and electrical assemblies, camera-specific overrides, built-up trim, per-face cabinet overrides, transformed grille drawings and plan editing metadata. Premier opened the two loose X18 lighting exports described above and [two loose furniture copies](../samples.md#loose-x18-furniture-export), including one with a new projected drawing and two new solid finishes. The managed project reopened in Premier. Saving edits from Premier and reopening them, importing edited archives and other field changes still need independent checks. Treat the layouts as provisional outside these revisions.

## Keeping these notes current

For each decoding change, update the relevant table, specify the revision, parent, offset origin, type and units, and separate the observations from renderer estimates. Add a synthetic boundary or regression test for a new layout. Record the sample and PDF evidence in [the review](../samples.md), outside the runtime decision rules. For new export fields, record the exact byte differences, the receiving application and build, and which fields were inspected after opening. Track resaving separately. When the byte audit changes, reconcile the [category totals](coverage.md) against the same corpus. Rerun the [validation commands](../../README.md#validate) when changing geometry or material resolution.

## Paired X18 project and COLLADA export

A private two-plan archive was compared against a Premier COLLADA 1.4.1 export. The revised proposal member (`REV_PROP`) is the matching plan. Select it explicitly to avoid the existing plan or an automatically discovered companion export. The DAE uses inches and Z up. Map native or exported (x, y, z) to viewer (x, z, −y) × 0.0254 metres. The export contains 199 geometry instances and 1,374,778 triangles. The native room-aware import produced 1,123,910 triangles and resolved 208 of 208 symbol placements. Mesh counts are affected by reconstruction and batching.

| Check | Revised native import | Export |
| --- | --- | --- |
| Horizontal extents in metres | 18.339813 × 59.993782 | 18.339813 × 59.993786 |
| Vertical extent in metres | 14.176661 | 14.176662 |
| Main and upper finished floor heights in inches | 0.875, 115.125, 121.125 | 0.875, 115.125, 121.125 |
| Sample flat ceiling heights in inches | −11.375, 102.875, 108.875, 217.125, 223.125 | −11.375, 102.875, 108.875, 217.125, 223.125 |
| Flat attic soffit in inches | 229.0272 | 229.0272 |

The export has 136 spots, 60 points and a directional sun. Compare placed sources by type and three-dimensional distance, removing each match from the candidate list. Exclude the sun. In this sample the [split ceiling](surfaces.md#split-level-x18-ceilings), [soffit and mount](library.md#ceiling-mounted-electrical-objects) changes recovered all 196 sources. The previous import resolved 180.

| Within 0.01 inch | Initial | Split ceilings and supports | Exterior soffits and pitched mount | Wall links |
| --- | ---: | ---: | ---: | ---: |
| Spot sources | 106 | 129 | 135 | 135 |
| Point sources | 29 | 52 | 55 | 58 |
| Total | 135 | 181 | 190 | 193 |

The [split-level mount estimates](library.md#x18-soffits-and-supported-fixtures) resolve all six exterior spots and the three bulbs under the ridge. The [wall links](library.md#wall-mounted-x18-fixtures) resolve both bulbs of a sconce and one art light even though the stored headings agree with the first source directions. Correcting the art light’s mounting side also raises its deck datum by four inches.

**The three remaining positions differ between the files.** An [independent check](../../tests/test_chief_collada.py) compares type 21 anchors and type 15 cabinet fields directly with COLLADA light nodes before running the Rust importer. The [mesh check](../../tests/chief_collada/fixtures.rs) compares the fixture shapes in their own local frames. The absolute score still excludes all three positions.

| Source on floor 1 | Revised plan evidence | COLLADA evidence |
| --- | --- | --- |
| Tubes 25 and 27 | Cabinet height 32 inches at placement +48. Top 96.875 inches from +56 and +68. The same pair recurs as f64 values at +2596 and +2604 in these records. The underside is 64.875 and the emitter is at 62.875. | The cabinet bodies span 66.875 to 102.875 inches. The housings reach the underside, and the light nodes are at 64.875. Both files put the emitter two inches below the cabinet. |
| Recessed spot 52 | Both P+8 and P+438 give the same Y as spots 1 and 4. The bulb has no horizontal offset. | The other two spots stay on that row. Both the light node and its trim are six inches farther along plan Y. |

The importer retains the native positions. The pair alone cannot establish why the two files differ. A separate [strip geometry correction](library.md#x18-under-cabinet-strip-geometry) preserves the definition origin, stretch plane and mirrored end detail. All six tube meshes and the recessed fixture match in both directions within 0.002 inch of their respective local vertex sets.

The [terrain depth](surfaces.md#cached-terrain) accounts for the previous 48 mm difference in minimum scene elevation. The cached ground surface remains at the same height. This pair supports a subset of X18 placements and does not establish full scene equivalence.

Run the [paired regression](../../tests/chief_collada.rs) with the private archive and extracted DAE outside the checkout. Synthetic layer, geometry and mount tests run without these files.

```sh
export CHIEF_PROJECT=/path/to/project.caproj CHIEF_DAE=/path/to/export.dae
python3 -m unittest discover -s tests -p test_chief_collada.py
cargo test --locked --no-default-features --test chief_collada -- --ignored
```
