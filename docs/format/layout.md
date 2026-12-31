# Stored pictures and drawing views

[Format index](README.md) · [Document sections](document.md) · [Independent scanner](../../tools/layout_audit.py)

The 13 sample layouts share the plan record envelope and have document type 2. At the layout's outer scope **30** is a sheet container. Search its payload from +8. Do not treat the sheets as house floors. The viewer still opens plans for 3D geometry. This specification describes a separate source of checks for that geometry.

## Cached vector drawings

Inside a sheet **39** can contain a **112** drawing. Child types **82**, **84** and **85** also occur. A view can lack **112** and can contain pictures or other information. Offsets here include the eight-byte **112** record header.

* Bytes +8 through +21 constitute a style prefix. The first two u16 fields were (18,10) or (2,1). Their exact use remains unknown.
* At +22 read the u32 entry count. Begin the first entry at +26. Do not infer entry count from record length.
* Each entry starts with a u8 flag mask. If bit 0x08 is clear, advance over 13 more bytes in X17 and X18 or five more in the legacy format. The explicit style starts with the color encoding below. If the bit is set, skip none. This shorter form occurred 23 times in the legacy layout.
* Read a u16 stroke weight candidate, commonly 0, 18, 25, 35 or 50. Physical units and the relationship to the style prefix remain provisional.
* Read the first XY point as two f64 values. Read a second pair unless mask bit 0x20 is set. A single entry in the modern corpus uses 0x21 and occupies 16 fewer bytes. It is treated as a point with unknown drawing behavior.
* Skip four final bytes per modern entry or two per legacy entry. The next entry begins there. A normal line therefore occupies 52 bytes in modern layouts and 42 in the legacy layout. Require a 49-byte modern trailer or 32-byte legacy trailer after the last entry. Trailer semantics are unknown.

Connect each pair of points independently. The observed view coordinates increase to the right and **down**. Preserve aspect ratio when fitting a viewport. The 2D sheet coordinates have a different origin and scale from 3D plan coordinates. The diagnostic exporter does not infer camera transforms, paper scale, clip boxes or physical line widths.

Across 267 drawings the counts and flags consume exactly 79,725,120 bytes including envelopes. There are 1,538,430 segments and one single-point entry. All eight legacy views use the shorter layout. In a sorted run across the current gallery, comparing the following SVGs with the corresponding PDF confirmed orientation, roof silhouettes and window groupings. Indices describe this particular corpus traversal only.

| Project | View number | PDF page | Geometry visible |
| --- | ---: | ---: | --- |
| Austin | 1 | 3 | Stepped masses and upper window groups |
| Chic Cottage | 69 | 2 | Dormers and garage gable |
| Hawksnest | 98 | 3 | Clerestory and garage wing |
| Nashville | 146 | 3 | Central gable and round lights |
| Saguaro | 187 | 3 | Central glazed tower and flanking wings |
| Silverton | 219 | 3 | Peaked window group and garage |

### Explicit stroke color

Offsets in this table start at **the entry flag byte**, not the type 112 tag. Only read this table when `flags & 0x08 == 0`.

| Offset | Width | Observed interpretation |
| ---: | ---: | --- |
| +1 | 1 | Always 00 in these explicit styles. Purpose unknown |
| +2 | 3 | Red, green and blue as three consecutive unsigned bytes in that order |
| +5 | 1 | Always FF. The samples cannot distinguish an opacity value from a constant |
| +6 | 8 | Modern styles only. Variable, still unresolved |

The u16 weight candidate starts at entry +14 in modern explicit styles, +6 in legacy explicit styles and +1 when the style is absent. The audit checks the 00 and FF markers before accepting RGB. An unfamiliar marker leaves color unresolved without moving the following fields. The auditor found 1,509,126 explicit modern styles and 29,282 explicit legacy styles. The 23 omitted styles supply no independent evidence for a default or inherited color.

The [color audit](../../tools/stroke_color_audit.py) compares the native palette to vector stroke colors on all pages of the matching PDF, rounding normalized channels to the nearest byte. Eleven of the 13 layouts supply cached drawings. Count each color once per project, and exclude triples with repeated channels because several permutations give the same result. Of the 20 discriminating project and color pairs, **17** occur in the corresponding PDF in RGB order. Each of the five other orders scores zero. For example, Modern Bungalow has 107 entries with `#604122` and 107 PDF paths with that stroke. Nashville `#8a9880`, Saguaro `#756751` and Silverton `#5a5346` have no exact stroke match in their PDFs. This test supports channel order at the palette level. It cannot establish a correspondence between individual paths, diagnose the three absences or determine print overrides.

## Picture records

Direct **75** children occur in plan floors and layout sheets. Offsets below are relative to the record tag. In X17 set B to 271 and in X18 to 626.

| Offset | Type | Interpretation |
| ---: | --- | --- |
| B | two f64 | Source width and height candidates. Some are fractional, suggesting cropping. Use the image header for pixel dimensions. |
| B+16 | two f64 | Placement XY candidate |
| B+32 | two f64 | Unit direction |
| B+48 | two f64 | Positive displayed height and width candidates |
| B+64 | u8 | 0 selects a source path, 1 a document reference |

At B+65 consume a u32 length, that many path bytes and an extra zero for variant 0. For variant 1 consume a 16-byte identifier. All 11 such identifiers matched asset entries in the enclosing document's [reference table](document.md#reference-table). Never dereference a saved host path. For the legacy variant the counted and terminated path starts at record +149.

The next u8 indicates whether an image is embedded. Zero omits the blob. One precedes a u32 byte count and exactly that many image bytes. After the optional blob, 15 bytes remain for modern pictures and 16 for legacy. In embedded cases the first trailing byte is 0 for PNG and 1 for JPEG. It agrees with the signatures and terminal markers across all 236 images. No compression setting has been verified. Nine records have no embedded image.

Across the 20 plans and 13 layouts these direct **75** records contain 126 PNGs and 110 JPEGs totaling 307,282,257 image bytes. This excludes document thumbnails, ZIP assets and pictures within other objects.

## Reproducing the checks

Run `python3 -B tools/layout_audit.py samples` to check lengths, entry flags, endpoints, image markers, placement direction and picture IDs. Add `--svg samples/renders/drawings` with an empty destination for local vector comparisons. The SVGs preserve segment order and explicit RGB, use black as a diagnostic fallback when color is unknown, and omit the single point. They use numeric filenames independent of saved authoring paths. The script checks framing and image boundaries. It does not decode the compressed pixels or all style fields.

Run `python3 -B tools/stroke_color_audit.py samples` with PyMuPDF installed to repeat the channel comparison. Keep the original same-stem PDFs beside the archives that contain drawing colors. The geometry and range audits do not require PyMuPDF.
