# Byte coverage and unresolved ranges

[Format index](README.md) · [Audit program](../../tools/byte_audit.py)

```sh
python3 -B tools/light_audit.py samples
python3 -B tools/byte_audit.py samples --ranges ranges.csv.gz
python3 -B -m unittest discover -s tests
```

The program opens each local sample archive, reads every member to EOF for ZIP CRC checking and partitions each uncompressed member into disjoint ranges. It requires no network service or 3D context. Use a fresh output filename or omit the range option for the text summary. The input set can be verified with [the cache utility](../../tools/sample_cache.py).

## What the numbers measure

The gallery has 17 archives with 2,730 members totaling **3,518,949,722 uncompressed bytes**. The 20 plans and 13 layouts account for **2,042,504,862**. The other 2,697 members contribute 1,476,444,860 bytes. Those include images, PDFs, a license, manifests and a nested ZIP of 111 image files. The outer member sizes count the nested archive once. These totals exclude ZIP headers and compressed storage overhead. The separately published PDFs and gallery previews are comparison material outside these archives.

| Native range category | Bytes | What the program identifies |
| --- | ---: | --- |
| geometry | 952,716,685 | Coordinates, index, mapping and geometric parameter fields |
| topology | 14,716,859 | [Counted Open CASCADE V3 streams](surfaces.md#counted-solids-and-shape-references) with validated shape graphs. Individual curve and surface parameters remain partly understood |
| media | 385,741,264 | Previews and bounded picture payloads |
| structure | 49,651,851 | Headers, counts, names, directory fields and binary keys |
| attribute | 8,966,177 | Selected material attributes, stroke RGB, macro JSON, view layer-set titles, layer scales, flags and light settings |
| partial | 630,465,049 | Remaining bytes within bounded records and repeated rows |
| unmapped | 131,162 | Intervening bytes outside accepted top-level envelopes |
| opaque | 115,815 | Metadata, unassigned directory bytes and final section |

These categories measure structural accounting. They cannot measure semantic completeness. A recognized image does not establish its placement in an authored scene. The geometry category includes interpretations still under test, such as hatch pitch. A zero-valued field may have an important effect in another document. Conversely, the conservative ledger leaves some documented fields in partial ranges, particularly in walls and cabinets where the renderer uses local anchors and value checks. It makes no claim that all bytes of those ranges are unknown.

Two successive checks on the same archive set reduced the unmapped total from 52,280,521 bytes to 26,201,791 through the [image and material tables](views.md), then to 3,530,550 through the [layer directory](surfaces.md#saved-camera-layers). The latter also moved 10,643,211 bytes into partial status because the 171-byte extensions have known boundaries but uncertain meanings.

The [saved view directory](views.md) and its surrounding tables identified another 2,528,375 bytes of the previously unmapped space. The net partial total increased by 2,149,723 bytes in that pass because view settings now have record boundaries.

The [post-layer settings](settings.md) locate another 739,452 bytes, with 244,367 retained as partial. These include unassigned line-style parameters and bytes between validated fields.

The [stroke color checks](layout.md#explicit-stroke-color) assign three bytes in each of 1,538,408 explicit entries to the attribute category, moving 4,615,224 bytes out of partial. Entries without the style field contribute no color bytes.

The [sparse default table and adjacent lists](README.md#sparse-defaults-before-the-numbered-groups) account for another 30,427 bytes of structure. The default table contributes 28,509 bytes across 31 modern documents. The optional leading type 376 and later type 380 collections contribute 634 and 1,284 bytes respectively. This leaves 131,162 bytes outside recognized object envelopes and tables.

The [CAD group and contour checks](drawings.md#linked-contours-and-trailers) identify a further 17,491,835 bytes of the type 97 remainder. Of these, 322,178 are coordinates or arc parameters. The other 17,169,657 are structural fields including document-local identifiers, sequence numbers and metadata. The interpretation of compound paths as cutouts still needs a rendered comparison.

The [per-view layer-set field](views.md#saved-layer-set-reference) identifies a further 16,804 attribute bytes. The following 703 identifiers account for 11,248 structural bytes. The reader leaves the intervening flag and scalar values partial.

## Electrical source coverage

The [X18 source table](library.md#x18-source-table) audit found 477 direct floor children of type 21 in five gallery plans. Of these, 268 met every source check. The other 209 retain their existing classifications. The plan counts in the table overlap.

| Candidate mount | Plans with matches | Records | Point sources | Spot sources |
| --- | ---: | ---: | ---: | ---: |
| Ceiling | 4 | 230 | 186 | 60 |
| Wall | 3 | 38 | 69 | 0 |

The ledger moves **17,119 bytes** out of partial. Each placement contributes 24 geometry bytes for XY and heading and four structural bytes for the count. Each of 315 sources contributes 24 geometry bytes for local offsets and five attribute bytes for type and output. The 60 spots add eight attribute bytes each for half angle and drop off. The respective increases are 13,992 geometry, 1,072 structure and 2,055 attribute bytes. The native total is unchanged. Unassigned ranges under `30/21` still account for 5,725,478 bytes across revisions.

| Evidence | Scope and limits |
| --- | --- |
| Gallery repetition | The 545-byte spacing works for one, two, three and six sources. Only X18 plan records receive credit. |
| Premier X18 Trial 28.3.0.79 | [Two lighting copies](README.md) confirmed output and the spot controls on selected fixtures. [Two loose furniture copies](../samples.md#loose-x18-furniture-export) displayed a bench in plan and 3D. The current export showed the blue seat and light legs. Exact dimensions and RGBA come from the file. A pendant, recessed light and wall sconce supplied local offset checks. |
| Visible controls with unresolved storage | Light On, Casts Shadows, Use Area Light(s), direction, tilt and light set brightness stay outside the ledger. Zero lumens leaves the activation settings unchanged. |
| Display estimates | Wall height, ceiling intersection, beam softness and shadow limits belong to the renderer. The [porch opening and step](surfaces.md) also rely on geometry comparisons from a single design. |

## Reading the ranges

Each archive name and zero-based central-directory member index identifies a stream without publishing internal paths. The extension and revision distinguish layouts, plans and other assets. For each row read the half-open interval [start, stop) in that uncompressed stream. Numeric components in field names are record types or column indices, with hierarchy where available. The CSV has one row per range, including gaps.

* Zero stride applies the category to the whole range.
* With nonzero stride S, each S-byte row contributes `width` bytes beginning at `offset` to the named category. A second, disjoint interval begins at `attribute_offset` and contributes `attribute_width` bytes to attributes. Both offsets are relative to the start of each row. Zero attribute width means this second interval is absent.
* The rest of the row is partial. A modern explicit line with S=52 has 32 geometry bytes at offset 16 and three RGB bytes at offset 2, leaving 17 partial bytes. A face with S=80, offset 0 and width 72 has no secondary interval and leaves eight partial bytes. The program rejects overlaps, invalid strides, unaccounted suffixes and inconsistent totals.
* External members are recorded by suffix. The ledger does not parse image codecs or execute document contents. The native envelope scan is heuristic. Further validation for each supported family is in the linked field audits.

## High-priority uncertainties

| Range | Bytes retained for review | Evidence still needed |
| --- | ---: | --- |
| 116/xyz/remainder | 130,853,784 | [Optional directions with inconsistent winding](library.md#class-zero-and-triangle-mapping) |
| 116/faces/remainder | 79,038,784 | Final f64, zero or π/2. All nonzero occurrences are in parts with empty UV and direction channels |
| 30/6 | 56,447,619 | Complete wall, opening and layer field boundaries |
| 97 | 40,252,052 | Drawing styles, remaining header flags, trailer parameters and other primitives |
| 210 | 39,447,847 | Nested records in legacy defaults |
| 112/points/remainder | 25,860,231 | Line appearance, weights, flags and record suffixes |
| 30/79/68 | 24,587,133 | [Grouped framing](framing.md) transforms, profile and end cuts |

Some hypotheses cannot be separated by this corpus. The six bytes after every mesh part class are always zero. The final section of every modern document is one zero byte. Empty arrays in the export manifests do not demonstrate their element types. Controlled saves with a single changed setting, or an authoritative schema, are needed to resolve such ambiguities. Keep unsupported meanings open even if the range sum reconciles exactly.


## Evidence needed to distinguish remaining interpretations

Use a minimal project per experiment. Preserve the original and one no-edit resave to identify automatically changing IDs, times and caches. Make each variant from the original, changing only the named property. Record the application build, units, old and new values, and include the native plan or layout with the exported PDF, dimensioned section or settings screenshot where applicable. Keep X17 and X18 series separate.

| Question | Discriminating evidence |
| --- | --- |
| Can a stored mesh direction be trusted for shading? | Export a mesh with known split vertex normals and a mirrored instance. Compare class, sign and vertex duplication before and after editing only the smoothing angle. |
| What selects π/2 in a triangle row? | Compare two exports of the same solid with one face mapping rotated, then repeat with explicit UVs. Check which rows change. |
| Which controls select repeated default records? | Save an empty template, then change only the default width of one door class without placing a door. Repeat for a different class. Compare the populated slots of the same tag. A template populating slot 0 or 32 would also test the limits of the observed empty-slot rule. |
| How are the wall layers and opening offsets stored? | Save an empty plan, one straight wall, the same wall with a single layer thickness changed and a separate variant with one window at a measured offset. Include a section through the wall. For legacy type 210, also vary a single default in an otherwise empty legacy plan. |
| Which frame coordinates are local? | Save a member of known section and endpoint elevations, first level, then sloped. Compare identical instances before and after grouping, rotating the group or cutting one end, one change per save. |
| Which settings control a saved projection? | Keep camera position and target fixed. Change only field of view, then only clipping distance in another variant. Include the rendered views and a separate section view with a known cut plane. |
| Which stroke bytes encode print appearance? | Use one line with unequal RGB channels. Vary weight, dash style, opacity where supported, and explicit versus layer color in separate saves. Export vector PDFs at a fixed print scale. |
| Which pattern representation governs a mismatch? | Compare a saved pattern with one edited segment against the resulting vector elevation. Verify the changed segment in each representation. |
| How are window hardware and the roof tunnel dimensioned? | Use dimensioned sections and saves varying only headrail setback, dome height or trim orientation. The published non-scale drawings do not supply these controls. |
| How are empty manifest arrays populated? | Provide an archive with at least one item in a currently empty collection and a second with two distinguishable items of the same kind. |
| Do invariant bytes represent reserved space or unsupported options? | An authoring schema or an independent file where a specific option changes the value is needed. Repeating a scan over identical inputs cannot establish this. |

These are proposed checks. No result is attributed to an export that has not been observed.
