# Library and asset records

[Format index](README.md) · [Mesh reader](../../src/plan/symbols.rs) · [Texture resolver](../../src/plan/textures.rs)

## Design library in the editor

The [library browser](../../src/desktop/editor/library.rs) groups display parts by their editable object ID, including floor and placement index. Two chairs with the same definition or label keep independent entries. Multiple regions on the same chair use one entry with the individual surface choices in the inspector. Width, depth and height use the local placement dimensions after applied scale. Each resolved light source also has an output entry identified by its fixture and bulb. A fixture mesh and its light sources serve different controls.

Categories describe the editor's available targets. Furniture and fixtures include placed symbols and designated export parts. Built-ins refer to rendered cabinet batches. Other surfaces can include grouped or fixed architecture. These labels and counts do not imply a native category field or an exact count of physical items.

## Embedded items in PVPROJ version 5

This section describes [viewer design files](../../src/document.rs). It does not assign any new meaning to a Chief record. A design with new furniture retains its original source, plan choice, fingerprint and edits. Version 5 adds `base_version` for the source layout and an ordered `items` array. The source fingerprint must match in full before appending anything. Older layouts stay readable. Without placed imports the writer uses the previous base version.

| Field in each item | Interpretation |
| --- | --- |
| `asset` | Name without extension, format (`glb` or `obj`) and base64 data containing the original file bytes. No companion paths are followed. |
| `id.Imported` | Floor number and zero-based index in the items array. Floor 0 is used for mesh exports. |
| `origin` | Bottom centre in viewer metres, Y up. With a native floor this is the decoded top of the slab. |
| `scale` | Metres per source unit, applied uniformly before user edits. |
| `dimensions` | Original depth, height and width in metres along local X, Y and Z after the unit conversion. |
| `parts` | Number of nonempty triangle meshes after decoding. |

The [item reader](../../src/library.rs) bakes node transforms and recentres all meshes about one pivot. Each item has its own placement, with finishes per mesh. Display indices follow the base model in item order. Reopening checks IDs, floors, mesh counts and dimensions before restoring edits. Removal and undo exclude an item from rendering, collisions and the next save. The writer compacts remaining indices, placement IDs and finish references separately from the live undo history. Numeric edits use round-trip JSON decoding.

Each item is limited to 12 MiB before encoding, 512 meshes, 512 materials and 500,000 triangles. Dimensions must be 1 mm to 50 m. A session can retain 128 items including undo entries. The design file has a 40 MiB limit. The selection preview uses flat shading and base colours. The [placement check](../../src/desktop/editor/placement.rs) tests the entire footprint against the chosen level, wall profile and placed boxes before adding an item. The same movement rules then apply as for an existing symbol. Imported assets gain native offsets only when a supported Chief copy is written and reopened.

## Furniture layouts in PVPROJ version 6

Version 6 retains the version 5 item structure and `base_version`. The writer selects it for designs that contain at least one built-in model or one deleted source object. A deletion-only design can omit `items`. Designs containing only imported GLB or OBJ additions use version 5. A design without additions or deletions uses the original importer layout version.

* The [built-in models](../../src/library/furniture.rs) use `asset.format` equal to `furniture-v1`. The `asset.data` field is a stable text key. Valid keys are `chair`, `armchair`, `sofa`, `table`, `coffee-table`, `bed`, `bookcase`, `dresser` and `rug`. The reader checks `asset.name` against the corresponding label. Each cuboid generates one mesh with twelve triangles. Its position in the model determines the finish index. Changes to the part ordering or geometry require a new template version.
* Both built-in and file-based additions use the same `Imported` IDs, floor coordinates, collision dimensions, placement transforms and per-part finishes. Removing an addition omits it from the next save. The writer remaps surviving IDs and finishes while leaving source part numbers unchanged.
* The optional `edits.removed` array stores source object IDs. A native entry has the form `{"Symbol":{"floor":2,"index":7}}`. This suppresses the entire placed instance across material batches, leaving other instances of the definition intact. A mesh export may instead name a `Part` that is listed in `edits.furniture`. The reader rejects unknown IDs and fixed elements. Source geometry stays in the original file.
* The editor retains deleted objects for undo during the session. Reopening restores only the saved layout.

## Room surfaces in PVPROJ source layout 7

The design loader [subdivides](../../src/plan/room_surfaces.rs) the display meshes for new native designs. The standalone file uses `version: 7` if any displayed part has room ownership. With added or deleted items the outer version stays 5 or 6 as above, with `base_version: 7`. Source layouts 1 through 4 retain their original batching when reopened and saved. No room table is written to the source plan.

* The starting geometry is the worktop layout. Clip horizontal floor triangles in model X/Z metres to the recorded room rectangles. Ignore attic, chase and open-below labels. Process smaller rectangles first. For vertical faces on each wall solid, check the centre is on the facing side, then test 90 mm in front of the face. Interpolate height along split edges. Caps and unmatched areas remain unassigned. The clipper falls back to the original triangle for more than 64 candidate rectangles or when splitting exceeds 128 pieces.
* Within each source primitive, sort batches by the optional material ID followed by the optional zero-based room index, absent first. Keep wall placement, door geometry and collision decks independent of this subdivision. Before hashing each assigned part's asset, feed the compact JSON array `[floor_number,room_index]` to the existing design fingerprint. Rebuild the same ownership on load. MCP `inspect_object` uses the one-based room number within the floor, or null.
* Surface edits still address individual display parts. Rectangular bounds approximate rooms with irregular outlines. The room assignments are derived for the viewer and do not create Chief material field offsets.

The [starter materials](../../src/desktop/editor/finishes.rs) reuse the ordinary custom image path. Paint embeds white pixels to provide a neutral base for the sRGB tint. The five other choices embed an RGB PNG of the generated repeating pattern. Neither the label nor a generator version is needed to render a saved finish. The sheen shortcuts set the same optional roughness used by the slider. Matte uses 0.85, satin 0.48, gloss 0.19 and Auto removes the override.

## Native furniture collections

In the cached X17 and X18 plans, 34 populated floor collections include 3,993 direct type 123 instances. The collection inside a type 30 floor begins with a little-endian u32 slot count. An empty slot is one byte `00`. A populated slot is `01`, a nonzero little-endian u64 handle and a complete record. The same list holds types 15, 16, 123 and 125. The [copy writer](../../src/plan/furniture/mod.rs) requires a unique parse covering the entire group, including any leading or trailing empty slots.

For a deletion the writer replaces the selected populated slot with `00`. The slot count and sibling handles stay fixed. The type 30 size drops by 8 plus the total record length. The shared type 116 definition stays in the plan. Only a direct type 123 with a unique placement and a nonzero identifier at +8 through +23 is eligible. If that identifier appears elsewhere in the file, export stops. This check cannot rule out links by other means.

The [directory](document.md) uses six words starting at file offset 6, four bytes each in X17 and eight in X18. Add the stream byte change to words 1, 2 and 4 (zero based), respectively the stream length, reference start and tail start. Appending image references also increases words 3 and 4 by the number of new reference bytes. Preserve all gaps, pre-existing reference rows and the trailing section verbatim. The reader numbers objects in traversal order. Export checks surviving instances by relocated placement offsets, as well as material and light fields. These are experimental copy operations and have not been verified by resaving in Chief.

### Native furniture additions

The [insertion writer](../../src/plan/furniture/insert.rs) produces an additional type 116 definition, a type 97 CAD drawing and a direct type 123 instance with a nested type 114 descriptor. It appends each to its own table, allocates [type 57 materials](#writing-new-materials), updates the counts and enclosing floor size and applies the directory adjustments above. In an empty furniture group the writer requires a wall record immediately before the count and a separately delimited room list after the empty slots. It never treats a gap between arbitrary records as an empty group.

**Drawing link.** Let K be the position of the u32 mesh key in an ordinary descriptor, D−119 in X17 and D−191 in X18. The 16 bytes at K−20 match the block identifier after the category table in a [type 97 definition](drawings.md#identifiers-and-sequence-numbers). All 3,748 direct ordinary placements checked across the 19 modern sample plans have this link. K−4 is a separate field. Do not substitute the numeric mesh key for the CAD identifier.

The plan-level drawing list has a u32 count followed by rows of byte 1, u64 handle and type 97 envelope. The first count is at the first envelope minus 13. The [drawing writer](../../src/plan/furniture/cad.rs) uses a style from the same file and a new block identifier. The line group starts with a u32 count. Each 96-byte type 31 line has its own identifier at +8 and a zero-based u32 index at +30. Five f64 values at +50 encode start X, start Y, direction X, direction Y and positive length. The final two f64 values of the block give depth and width.

**CAD projection.** Use unscaled definition inches. Subtract the midpoint of mesh X and the minimum mesh Y as in the [top surface comparison](drawings.md). The [projector](../../src/plan/furniture/footprint.rs) closes each triangle in the XY plane, makes its winding positive and unions the projected areas per part. It draws outer rings, holes and separate islands, including concave edges. It visits parts in descending order of maximum Z. Each closed chain of segments is clipped against the union of higher parts, excluding coincident edges. This hides legs under a tabletop while retaining visible seams. This approximates visibility where sloped parts intersect. Edges with endpoints equal to five decimal places are deduplicated. For a part made only of vertical sheets, each collapsed triangle contributes the line between its two extreme projected points. These lines do not cover lower parts. The drawing does not include drafting annotations or inferred arcs.

![CAD blocks decoded from the exported files, showing furniture seams and the open frame](furniture-cad.svg)

These examples use the type 31 starts, unit directions and lengths read back from two exported projects. Each drawing has its own scale. The last item was a single OBJ containing a square frame and an L-shaped solid. The recovered endpoints, converted back to metres and rounded to 0.1 mm, matched all 14 expected segments. This checks the stored drawing independently of the viewer's 2D mode.

**Geometry.** The [mesh writer](../../src/plan/furniture/mesh.rs) allocates keys above the largest validated key. Each part is a class 0 triangle mesh with an independent material slot. After applying the import unit scale, convert local viewer (X, Y, Z) metres to native inches as (−Z, −X − depth/2, Y) divided by 0.0254, with depth in metres. Reverse the triangle winding and write reciprocal neighbours by unordered vertex pairs. Omit explicit edges and leave vertex direction fields and the last eight face bytes zero. A solid finish has zeroed UV fields. For a mapped finish, emit the three (U,V) pairs at face +24, +40 and +56, each pair as two f64 values in inches. Apply the same (a,c,b) permutation to the UVs as to the vertex indices. Multiply normalized coordinates by the corresponding tile extent. Negative and repeating values are preserved.

If a swatch is applied to geometry with no UVs, use the editor's metre-scale projection on the scaled mesh before placement edits. Choose the dominant component of the absolute normal, taking Y first on ties, then X. Use (X,Z) for Y, (Z,−Y) for X and (X,−Y) for Z. Fall back to the triangle normal if vertex normals are absent. Reject an image mapped only to degenerate UV triangles.

**Placement.** The [placement writer](../../src/plan/furniture/placement.rs) constructs the short unlinked form directly. It requires the plan's validated mesh, drawing and destination floor tables. A floor-standing item need not already exist. The nested type 109 is followed by a type 114. The optional property group at +70 is empty. The first style begins at +137 in X17 or +89 in X18. The placement P starts at +284 or +826 for the generated form. Read existing placements by their marker because earlier variable-length fields change P. The display settings include revision-dependent default values whose individual meanings remain uncertain.

**Sparse index.** The u32 at P+115 in X17 or P+116 in X18 is the zero-based index in the entire mixed furniture list. This matched all 3,985 placements with a standard marker and type 109 in the sample corpus. Count empty slots, cabinets and blocks. Append at the old slot count and increment for each insertion on that floor. The 16 bytes starting 50 bytes before type 109 can identify a type 23 room on that floor. The new placement leaves this optional link empty, as observed on unassigned items. A copied room ID can refer to a different floor.

New instances and descriptors receive new 16-byte identifiers. Handles start above the observed handle range. The writer replaces the name, drawing identifier, mesh key, measured extents at D, XYZ scale factors at D+24, selectors and material/name tables. It uses the selected floor's source datum at P+68, 3 at P+64 and a relative top at P+56. This preserves elevation when adding several pieces with different heights above the floor. The placement contains the requested dimensions, centre and facing. The copy is reopened before publication to check the added locations, names, triangle counts and material IDs, along with all surviving fields.

### Checking an inserted plan symbol

The importer builds 3D geometry from the mesh key. A correct 3D scene alone cannot verify the separate type 97 drawing. Before publishing a copy, the [CAD check](../../src/plan/furniture/cad.rs) reparses the output table and requires exactly one block with the intended identifier. For each addition it locates D at the first material offset minus 127, checks the 16 bytes from K−20 through K−5 and checks K separately. The intervening four bytes are outside the identifier. It also checks the sparse floor index against the slot reserved before insertion.

For a newly written category-free block let G be the start of its identifier. The line count starts at G+214 in X17 or G+290 in X18. Read that many consecutive 96-byte type 31 envelopes. Check their sequence numbers, positive lengths and unit directions. The start plus the direction times the length must recover the intended projected endpoint within 0.000001 inch per axis. In this generated form exactly 49 bytes follow the edges. The final depth and width must agree with D+8 and D respectively, before any placement scale. Other CAD block forms can contain additional child types.

The [loose X18 comparison](../samples.md#loose-x18-furniture-export) confirmed the current writer’s rectangular bench footprint and contrasting finishes visually in Premier. An independent check also matched the five exported parts to the original OBJ. The trial did not test saving the result from Premier.

To inspect an individual export, install NumPy and run the [furniture audit](../../tools/furniture_audit.py) locally. The report contains plan coordinates.

```sh
python3 -B tools/furniture_audit.py copy.plan --item "Example bench"
```

The command matches the second counted string at type 114 +24 exactly and reports every match by floor key and sparse slot. For each match, use the following checks.

* In native inches, the bottom centre is `(x + u × depth/2, y + v × depth/2, datum + top − height)` for back centre (x,y) and facing (u,v). The facing angle is `atan2(v,u)` in degrees. Read width, depth and height from P+40, P+32 and P+48. Keep the absolute top from P+68 plus P+56 separate from the type 109 top at E+458 because some source objects have an offset.
* Resolve the keyed type 116 mesh and compare its unscaled bounds with the triple at D. For each part take the slot index i from its footer at +7. Require i below the descriptor count and read the u32 at D+127+4i. Look up that reference in the plan’s sparse type 57 table. A repeated reference can color several parts, and the order of parts can differ from the order of slots.
* The report gives stored RGBA and the color map flag. Unresolved references keep the raw number and a null material. A mapped surface also depends on its image and mapping. Pixel values in a lit view cannot establish the stored color.

### World-space outline in type 109

The placement and its drawing are accompanied by an additional world-space rectangular volume. For the ordinary type 123 forms checked, P is the start of the 76-byte placement. Measure E from the beginning of the type 109 envelope, including its tag.

| Revision | Placements | Type 109 | Total bytes | First inline edge E | Height, top relative to P |
| --- | ---: | ---: | ---: | ---: | ---: |
| X17 | 2,924 | P+393 | 802 | +272 | +1115, +1123 |
| X18 | 824 | P+538 | 1,158 | +627 | +1615, +1623 |

Read a u32 value 4 at E−4 followed by four 90-byte inline type 31 lines. Each begins with its u16 tag, a zero identifier at +2 and a zero-based u32 index at +24. The five f64s at +44 give the start, unit direction and length. The extension byte at +89 is zero. With back centre O, facing U, left vector V = (−U.y, U.x), depth d and width w, transform local (s,t) to O+sU+tV. The successive starts are (d,−w/2), (0,−w/2), (0,w/2) and (d,w/2). Directions are −U, V, U and −V. Lengths alternate d and w. All 14,992 lines agreed with the placement coordinates.

The f64 at E+450 repeats the placed height. E+458 agrees with P+56 plus P+68 to within 0.000001 inch for 3,697 of the 3,748 examples. The meaning of the remaining 51 offsets is unknown. For edits the writer checks the source shape and preserves any difference in top elevation. For new floor-referenced symbols it writes the absolute top.

Run `python3 -B tools/furniture_audit.py samples` for the source baseline, or pass a folder containing exported copies. This [independent audit](../../tools/furniture_audit.py) checks the counted tables, descriptor links, world-space edge endpoints, heights and offset count. The [mesh](../../tools/mesh_audit.py) and [CAD](../../tools/cad_audit.py) checks verify the definitions themselves.

## Placement

Within **123** or **15**, locate the byte sequence `01 00 06` followed by f64 values 16 and 6. Skip 16 further bytes. The following tuple begins at P. The botanical fallback accepts just the two doubles and the same skip.

| Offset from P | Type | Meaning |
| ---: | --- | --- |
| 0 | line | Back center, facing direction and depth |
| 40 | f64 | Width |
| 48 | f64 | Height |
| 56 | f64 | Top relative to reference |
| 68 | f64 | Base elevation |

For an ordinary symbol normalize each local mesh vertex against the entire symbol's bounding box, giving fractions (u,v,w). Evaluate the line at s = (1−v) × depth, t = (u−0.5) × width. Z = base + relative top + (w−1) × height. Convert to viewer coordinates last. This is the initial proportional mapping. The Bevy viewer applies stretch settings after moving each part into the common local frame. Mirrored variants remain unresolved.

### Furniture stretch settings

In matched modern type 114 descriptors, use the same D as for the original dimensions. The three 24-byte fields at D+48, D+72 and D+96 hold width, depth and height adjustments respectively. The corresponding bytes at D+120 through D+122 select the active settings. Read the first one to three signed little-endian i32 values in each active field, in sixteenths of an inch. Ignore unused entries even when nonzero. Zero as a coordinate is valid. Zero as a selector disables that axis.

Premier X18 showed a chair with width 0″, depth −12 7/16″ and height 9½″, matching selectors (1,1,1) and integers (0,−199,152). A table with selectors (1,0,1) had width 0″ and height 15″. A wall-mounted bar had only a centered width plane. A post and a coffee table had none. In a separate scan of 2,924 X17 and 824 X18 ordinary placements with a single candidate descriptor in the gallery, 216 and 76 respectively had a nonzero selector. The observed nonzero values were 1, 2, 3 and 10. The following rendering rules are estimates.

Use the original mesh bounds with width centered at zero, depth from negative depth to zero at the back, and height measured from the bottom. Treat selectors 1 through 3 as counts of ordered interior planes and 10 as a uniform stretch zone between two offsets. Split the size change equally across planes and interpolate within a zone. The viewer starts from the original local mesh for every resize. Invalid or unordered coordinates and sizes that would collapse a zone or move a cut past an end use proportional scaling on that axis. These estimates do not establish the meaning of the remaining bytes or the exact treatment of coincident vertices and box spacing in Chief.

The bottom relative to the placement reference is the value at P+56 minus the height at P+48. A vertical translation changes P+56 and preserves P+68. Premier X18 showed a zero bottom for three floor-standing furniture symbols and 39 inches for a wall accessory using From Finished Floor. Both cases agreed with this calculation. The editor uses the stored reference and does not infer a floor or ceiling mode for other placements. Display rounding can differ between fields.

### Electrical placements in floor plans

For a direct floor child **21**, look for a unique placement P after the eight-byte record header. Check the prefix, XY and heading as in the table below. Read the source count N at P+40 as a little-endian u32, **including zero**. The reader accepts up to 128. In the gallery files the repeating block length is 261 bytes for X17 and 545 bytes for X18. At P+44+N×length require byte 1, followed by a 16-byte identifier. Two u32-length text fields with trailing NULs follow at P+61+N×length. The second supplies the display name. The prior X18 single-source offset of 606 is one instance of this rule.

An independent scan of the cached projects found this structure once in each of 2,242 X17 and 477 X18 records. Of those, 619 and 193 respectively had no sources, including switches, receptacles and detectors. The floor plan draws one marker at the mount XY for the entire table. A nonzero count places a fixture on the lighting layer even when a bulb is off. The switch and receptacle icons within the zero-source layer use name hints. Other devices use a generic symbol. The X17 stride does not establish individual source parameters, mounting height or circuit connections.

To link a marker to editable X18 bulbs, count the direct type **21** children in file order on each floor, starting at zero. Advance the count for every record, including devices with zero sources and placements the reader cannot resolve. The floor number and this ordinal identify the fixture within the open plan. The source index within its table identifies a bulb. Both the wall and ceiling readers use that same ordering. A bulb's local offset can place it away from the marker, so matching by nearest XY can select the wrong source.

These ordinals are derived by the importer. Reordering or inserting records can change them. Saved light overrides still refer to validated byte offsets in the original project. The plan draws a single read-only marker when there are no resolved bulbs.

### Ceiling-mounted electrical objects

The X18 reader checks type **21** directly under a plan floor (**30**). P in this section refers to the electrical placement, independent of the type 123 tuple. For a candidate D with the same original dimensions, material table and D−191 key as a symbol, require the matched mesh slot table. Multipliers at D+24, +32 and +40 scale its width, depth and height. In the observed ceiling subset the byte at D−240 masked with 0x18 gives 8. Treat this as a rendering filter, not a decoded enumeration.

Search before D−191 for the little-endian f64 1 at P+552. Require either `01 00` at P−2 or `01 01` at P−6. Both checks must stay inside the payload. Accept a single P meeting the following tests. These limits are defensive reader choices.

| Relative to electrical P | Encoding | Interpretation or check |
| --- | --- | --- |
| +0, +8 | f64 pair | Plan XY in inches, vector length below 1,000,000 |
| +16 | f64 | Candidate transverse offset in inches for some wall anchors |
| +24 | u32 | Mount offset in sixteenths of an inch, down from a finished ceiling or up from a structural deck for observed wall mounts |
| +28 | f64 | Heading in radians, absolute value below 1,000 |
| +40 | u32 | Number of sources, 1 through 128 |
| +446, +454 | f64 pair | Vector length within 0.001 of 1 |
| +462 | f64 | Within 0.001 of 1 |

Checks at +446 and +462 repeat for each source. In five X18 gallery plans, 230 of 250 candidates passed an initial check with an exact 1.0 at P+462. The reader allows small floating-point differences there. Copied lamps can have different XY in the source block at P+430. Placing geometry there can leave the copied location bare.

The viewer projects the fixture centre onto the ceiling on that level or one storey above an opening. Where neither is present it checks for an overlying soffit and estimates its pitch for shallow trims. For a flat ceiling subtract the [room finish depth](surfaces.md#decks-and-flat-ceilings) when resolved, then subtract P+24 divided by 16. In the paired X18 export, 3 gives a 3/16 inch drop and 688 gives 43 inches. A zero drop remains valid. The reader ignores drops over 240 inches. A pitched roof retains its projected mount by default. The split-level exception below uses the measured roof assembly. A horizontal type 15 soffit can override the projection. Move the fixture mesh and all its sources together. Unsupported placements are skipped.

#### X18 soffits and supported fixtures

A type 15 record with a unique placement and the expression prefix `=soffit_material_` can provide an overhead surface. Project the fixture centre into its oriented rectangle from the back centre, depth and half-width. Use the placement top minus its height as the underside. For example, a 0.5 inch soffit with a top at 89.625, a 0.125 inch fixture drop and a −0.5 inch bulb offset gives 88.5 inches. The reader requires matching contact heights and rejects soffits more than 48 inches from the projected surface. Level the trim when this support replaces a pitched roof.

**Split-level estimates.** The following two cases require a unique positive structural deck step with agreeing inherited room offsets. Compare the type 52 deck elevations against the room fields described under [split ceilings](surfaces.md#split-level-x18-ceilings) within 0.001 inch. Both rules use [three-layer X18 roofs](architecture.md#roof-planes) and leave the placement bytes unchanged. The tolerances are importer choices based on one paired export.

* **Exterior soffits.** On the storey above the fixture, look for two exposed outer roof edges at least three inches long with reversed endpoints within 0.02 inch, perpendicular baseline directions, the same positive pitch and the same covering. At both ends the projected height gap must equal the deck step within 0.01 inch. Test the uphill endpoint against the type 15 footprints below. Require a unique soffit whose placement reference at +68 is below its storey datum and whose top lies within 12 inches below the low plane at the downhill end. Raise this support by the measured step. Include directly abutting parallel returns facing the same way, contained across the width, with end gap under 0.1 inch, reference difference at most 0.25 inch and top difference under 2 inches. Apply once per support. This moves the soffit geometry, fixtures and bulbs together. In the paired export a six-inch step raises the undersides from 97.75 and 90 to 103.75 and 96 inches.
* **Suspended light below a pitched roof.** When no ceiling or horizontal soffit resolves the mount, use the framing of the actual intersected roof triangle. Require a valid positive drop, an agreed ceiling finish and a single raised deck under the centre, excluding holes. Estimate mount height as projected baseline + step − (framing + finish) / cos(θ) − drop. At the sample ridge this gives 303.1211 + 6 − (7.5 + 0.625) / cos(atan(7/6)) − 2 ≈ 294.6363 inches. The three bulbs each have a local Z of −19 inches.

The paired plan also has these additional signatures at D−240. Bytes are hexadecimal. They are observed combinations, without a general interpretation of individual bits. Require zero at P+24, the existing mesh and slot checks and a unique local deck.

| Four bytes | Contact for mesh and local source offsets |
| --- | --- |
| `80 80 02 02` or `81 80 02 02` | Bottom of a suspended type 15 cabinet containing the anchor in plan |
| `85 00 02 00` | Finished floor under a standing lamp |
| `82 90 02 00` or `83 90 02 00` | Top of a floor-standing type 123 placement containing the anchor |

For [support selection](../../src/plan/symbols/support.rs), the viewer accepts cabinet undersides 30–100 inches above the floor and furniture tops 4–60 inches above it with a base within one inch of the floor. Conflicting heights leave the placement unresolved. New fixtures are appended after established batches. Their file ordinals and bulb indices still refer to the original type 21 records.

#### X18 under-cabinet strip geometry

The paired plan has six tube placements using the same type 116 definition. The body is centred on the definition origin. The part named `Accent` projects to one side. Centring the complete bounding box therefore displaces the body. The reference is checked against the cabinet underside independently of the mesh.

For the observed [strip variant](../../src/plan/symbols/lights/strip.rs), the three bytes at D+120 are `01 00 00` and the signed width plane at D+48 is zero. Use the existing descriptor and slot checks. Require a top at local Z = 0, symmetric X bounds, Y bounds spanning zero and an unshortened width. The reader checks the definition extents and the origin constraints within 0.001 inch. Other configurations retain proportional placement.

* Let W be the original width at D and (sx, sy, sz) the scale factors at D+24 through +40. For each type 116 vertex (x, y, z) in inches, add sign(x) × W × (sx − 1) / 2 to x. Treat vertices within 0.002 inch of the width plane as fixed. This extends the middle while retaining the end details. The observed 18-inch definition grows to 24 inches, moving each end three inches.
* The D−240 signature `81 80 02 02` reflects the resulting width coordinate relative to `80 80 02 02`. Reverse triangle winding when reflecting the mesh. This interpretation is limited to the observed under-cabinet variant.
* In the fixture frame use −y × sy along the heading, the adjusted width coordinate perpendicular to it and z × sz relative to the mounting height. Keep the local emitter offsets separate. The six sample bulbs have local offsets (0, 0, −2) inches.

The [paired regression](../../tests/chief_collada/fixtures.rs) checks all six housings, covers, bulbs and end details against the exported material meshes. It compares vertices relative to each file’s emitter, so a cabinet height difference cannot hide a shape error. The original mesh bounds remain part of saved design fingerprints.

#### X18 source table

For source number *i* starting at zero, use S = P + 545 × *i*. A scan of four independent X18 gallery documents found 246 sources in 230 ceiling records, including six three-source and four two-source fixtures. Every source had a trailing f64 1 at S+552, positive finite output and a type byte of 1 or 2. The 545-byte increment is between corresponding fields, so the final check needs bytes through S+559.

| Relative to S | Encoding | Interpretation used for rendering |
| --- | --- | --- |
| +470 | u8 | 1 for point, 2 for spot |
| +483 | f32 | Half the displayed cut off angle in degrees on the checked spot |
| +487 | f32 | Drop off rate on the checked spot |
| +491 | f32 | Only stored zero is supported for spots. Premier displayed a tilt of −90° on the checked downlight. |
| +495 | f32 | Output in lumens per source |
| +528, +536, +544 | three f64 | Local offsets in inches |

Premier Light Data for a pendant showed Point, 1,970.37 lumens and a Z offset of −32 inches, matching the bytes. A recessed downlight showed Spot, 1,200 lumens, tilt −90°, direction 0°, cut off 175°, drop off 1.5 and offsets (0, 0, −½) inches. Its stored values at +483, +487 and +491 were 87.5, 1.5 and 0. Changing the stored half angle to 40 and the rate to 4 produced 80° and 4.0 in Premier after [copy export](README.md). The conversion for other tilts is unknown. In Bevy the viewer estimates the inner cone as the outer angle multiplied by 0.85 divided by one plus the drop off rate. This approximates beam softness and does not define a file field. The reader rotates (−Y, X) by the fixture heading and adds the result to P's XY. This reproduces the separated source positions of three- and five-bulb fixtures where the absolute coordinates agree with the mount. Add the local Z offset to the corrected mount elevation. P+430 is never a substitute for a copied fixture's position.

The final source has a pair of counted, zero-terminated strings starting at S+606. The viewer uses the second as a display name, subject to the same checks as a symbol name. This resolved 230 ceiling records in four gallery plans. Premier showed matching pendant and downlight names. A name does not identify a particular instance.

Incomplete or unsupported source tables leave the mesh intact. The Bevy renderer estimates the falloff within the cone and compensates for its fixed daylight exposure. Light set activation, the flag byte at +471, colour mode, exact shadow settings and area emission remain unresolved.

#### Independent validation

The [source audit](../../tools/light_audit.py) requires one D following f64 0.5, a mask of 8 or 16, scale factors in (0, 100], scaled dimensions in [0.001, 2000) inches and matching counts at D+123 and D+127+4N with 1 ≤ N ≤ 500. It checks each S before D−191, including the final string pair, a printable name of at most 256 bytes, finite output in [0, 1,000,000] lumens and a local offset shorter than 2,000 inches. Spots also require a half angle in [0.1, 90) degrees, drop off in [0, 100] and zero at +491. A failed check leaves the entire table unassigned.

This [byte count](coverage.md#electrical-source-coverage) is independent of the [Rust placement checks](../../src/plan/symbols/lights.rs). The audit checks paired counts without resolving slot names or locating a host. Rendering additionally requires a matching mesh, ordered slots and a support surface. Rendering can retain an unnamed fixture or skip a bad drop off value. Never substitute a source count for a count of visible objects.

#### Wall-mounted X18 fixtures

The same dimension and slot checks also find records with D−240 masked by 0x18 equal to 16. In three X18 gallery plans the 48 initial candidates include lanterns, integrated mirror lights and sconces. Of these, 38 pass the complete source checks. P is frequently on a straight wall and its direction is perpendicular to that wall. The primary placement requires one such match within the wall span. A wall drawn at the viewer’s 12 inch thickness limit can have a larger half-width in the negative first profile start. The reader accepts 6–12 inches here. If the first projection exceeds 12 inches it checks for two agreeing subsequent starts. A short [end return](architecture.md#wall-profiles-and-layer-table) can also overstate the thickness of a partition.

**Reciprocal attachment.** In the revised X18 proposal all 24 wall light fixtures have a type 21 link to a type 6 wall and a corresponding entry on that wall. The nonzero 16-byte keys at +8 are relative to each envelope start. E is the first byte past the type 21 record. W is the last repetition of the wall’s own key after its header and before the final 51 bytes of the wall. The following offsets apply to this observed layout. All integers are little-endian.

| Origin | Encoding | Check |
| --- | --- | --- |
| E−79 | i32, u32 | −55, 1 |
| E−71 | 16 bytes | Key of the geometrically matched wall on this floor |
| E−55, E−53 | u16 pair | Side 0 or 1, then 2 |
| W+36 | u32 N | 1 through 4096 entries, ending exactly 51 bytes before the wall ends |
| W+40 + 20 × i | 16 bytes, u16, u16 | Child key, 2, side. Require exactly one entry for this fixture and agreement with E−55 |

For a unit wall direction (dx, dy), side 0 faces (−dy, dx) and side 1 faces (dy, −dx) in plan coordinates. Of the 24 fixtures, 19 headings agree with the indicated normal, three point opposite it and two run along the wall. The [link reader](../../src/plan/symbols/lights/links.rs) applies the side only to a unique perpendicular centreline match. Rotate the fixture and all its local source offsets together about the anchor if the heading is reversed. Probe the structural deck on the resulting side before adding the mount height. If the links are missing or invalid, keep the geometric fallback that switches sides only when the mount would exceed every host profile and the opposite deck supports its height. Other link codes occur on room attachments.

The paired plan also shows anchors shifted off the centreline by the value at P+16, and centred anchors pointing opposite the wall tangent. The reader requires a unique wide host with two agreeing profile starts. For the former, check the perpendicular distance against P+16 within 0.025 inch. For the latter, use the right normal of the host. These are provisional placement rules.

Premier Light Data for a front sconce showed Point, 850 lumens and local offsets (0, −6, 2) inches, agreeing with the source tuple. The viewer estimates the vertical centre above the structural deck using the u32 at P+24 divided by 16. It samples one inch beyond the wall face in the mounting direction. When all containing deck triangles on that floor agree, their elevation supplies the datum. Otherwise the reader retains the inferred storey datum. This distinction matters on split levels. A pair of front entry sconces produced 70 inches and matched the approximate height and positions in the Chief front view. The elevation rule remains provisional. Unknown and ambiguous placements are skipped. No attachment coordinates are written during export.

### Symbol names

The ordinary type **114** envelope has 16 identifier bytes at +8, followed at +24 by a pair of strings. Each string has a u32 byte length, that many bytes and a zero terminator. The second field matches the name shown on the Furniture Specification 3D panel in the X18 trial for an armchair and a coffee table. These lengths and terminators were independently checked on 9,327 X17 and 1,590 X18 descriptors in 19 gallery plans. The importer uses a nonempty printable UTF-8 name up to 256 bytes from a unique descriptor. The name need not be unique and is never used as the placement identity or interpreted as a schedule label.

## Mesh definition and instance matching

Type **116** starts with a u16 at record +8 matching the low word of the document revision in all 2,352 plan-scope records (X17 and X18). The u32 part count is at +10. The viewer accepts 1 through 4,096. Begin parts at +14. Each part contains three consecutive arrays, each prefixed by a u32 element count. Check count times stride against remaining bytes before advancing. Every offset in the table is relative to one array element. Indices are zero based and local to this part.

| Array | Stride | Fields |
| --- | ---: | --- |
| Vertices | 48 | XYZ as three f64 inch values at +0. Three further f64 values at +24 are normal candidates, with class restrictions below. |
| Triangles | 80 | Three u32 vertex indices at +0. Three i32 neighbors at +12. Three f64 UV pairs at +24, +40, +56. One f64 at +72, observed zero or π/2. |
| Explicit edges | 16 | u32 start and end vertex indices at +0 and +4, kind at +8 and argument at +12. |

**Adjacency.** With indices (a,b,c), the neighbor slots refer to (a,b), (b,c), (c,a), in order. Value −1 marks an open side. Every nonnegative entry has a reciprocal entry on the same unordered endpoint pair in the named triangle. Compare vertex indices, not rounded positions. Neighbor order is independent of UV seams. For rendering divide UVs by tile dimensions in the same units and retain separate corners at seams.

**Explicit edges.** Kind 1 names a boundary edge. The argument is the incident triangle index. Either endpoint order is possible. Both vertices belong to that triangle and the corresponding neighbor is −1. The list is selective, so omitting an edge here does not imply a closed surface. Kind 3 connects two vertices unused by any triangle in that part. Its argument was 0 or 1. Its precise meaning and the visibility of these standalone segments are unknown. The viewer currently draws triangles only.

**Part footer.** After the third array read one class byte, six observed zero bytes and a u32 slot at +7. Nonzero classes 1, 2, 3, 4, 6 and 7 have unit direction vectors at vertex +24 on all face corners. Their dot product with `(b−a) × (c−a)` in native coordinates is strictly negative. These are consistent with shading normals for the opposite winding. A zero vector can occur on an unused vertex. Class 0 needs a separate check as described below. The viewer computes normals after transforming the geometry. The class enumeration and the role of the triangle's final scalar remain unresolved.

### Class zero and triangle mapping

The second vertex triple is consistent with an optional normal channel in class 0, but its sign is unreliable. Test for three exact zeros before normalizing. The corpus contains 5,232,140 such triples. All 94,396 other triples have lengths within 0.0001 of one, though only 41,387 are within 0.00001. Treating the other 53,009 as arbitrary scalars would discard evidence for directions at lower precision.

Compare each populated part to the native winding before any coordinate transform. The dot product at a corner is the stored triple dotted with the unnormalized geometric normal computed from the ordered vertices. Class 0 breaks down as follows.

| Test | Parts |
| --- | ---: |
| All triples exactly zero | 6,156 |
| All corner dots strictly negative | 112 |
| All corner dots strictly positive | 27 |
| Mixed signs or at least one zero dot, with populated triples | 3 |

Five triangles have both empty and populated corners. A global sign flip or blindly trusting all nonzero directions fails these checks. The audit retains the direction bytes in the review category pending controlled exports with known authored normals and smoothing settings.

The 7,182 nonzero triangle tails at face +72 occur in 147 parts. In all 147, the class is zero, every vertex direction is exactly zero and every UV component of **every** face is zero. In 33 of these parts all triangles carry the nonzero value. The other 114 mix zero and π/2 within one part. This rules out a universal per-part constant. There is no direct evidence for a rotation axis, so applying it as a UV rotation is unverified.

### Trailer and checks

**Mesh trailer.** The last part is followed by a u32 slot count and entries of u32 byte length N, N bytes and a terminator. The reader retains the table including the count for exact comparison. In 2,305 records with names, every part slot indexes this table. Another 47 records have zero names, so no name lookup is justified. Exactly 11 bytes remain after the entries in each sampled mesh. At +0 the observed byte is 1, +1 through +8 are an uninterpreted scalar candidate, +9 is 0, 1, 4 or 5 and +10 is 0 or 1. No semantics are assigned to these flags.

**Verification.** Run `python3 -B tools/mesh_audit.py samples` with NumPy installed. The [independent check](../../tools/mesh_audit.py) walked 1,052,877,890 envelope bytes in 20 plans. It consumed all 7,810 parts, 5,452,241 vertices and 9,879,848 triangles. It validated 28,177,666 neighbor links and 1,461,878 open sides, accounting for exactly three slots per triangle. All 27,821 kind 1 edges and 730 kind 3 segments passed their respective tests. Nonzero classes supplied 600,405 normal-bearing corners using 114,517 distinct part-local vertices. Only 7,182 triangles had a nonzero final scalar. The audit checks the numerical constraints above. It cannot establish the meaning of unused or constant fields.

### Definition keys and descriptors

In each of the 19 modern plans the type **116** collection begins with a u32 count, nine bytes before the first envelope. Repeat exactly that many rows of u32 key, byte 1 and one complete envelope. Each next key starts at the end of the preceding envelope. Keys increase strictly within a document and can skip numbers. The largest key in every sampled table is at least the count, so using a vector position would fail. Validate count, markers, order and boundaries before using any keys.

Ordinary symbols contain **114**. Botanical specifications use **121**. Within the envelope find the f64 value 0.5 followed by the three original f64 XYZ dimensions at D. Confirm the u32 count N at D+123, N u32 material references and a table of N names in the mesh trailer encoding. Both counts must agree and be nonzero. The u32 definition key is at **D−119 on X17** and **D−191 on X18**. Check all offsets against this descriptor. The key selects a type 116 in this document even when two definitions have identical dimensions and slot names.

The independent audit located 10,917 type 114 and 344 type 121 descriptors, including stored defaults. All their keys resolve to 1,735 distinct document-local definitions. Dimensions computed from the extrema of all vertices agree with every linked triple to within 0.000001 inch in Euclidean distance. The ordered name table differs in 684 cases. Matching names and bounds within 0.06 inch alone yields multiple candidates in 2,147 cases. For 1,153 of those, the first candidate has a different key. These numbers describe stored references, including descriptors outside the displayed scene.

The 114 slot names start with the repeated count at D+127+4N. In 14 X17 and five X18 gallery plans, 808 and 221 descriptors respectively had repeated references within one list. In Premier X18, separate furniture regions can show the same finish. Match by slot index, preserving the instance order even if the properties window sorts the labels. Neither a repeated material ID nor a shared image identifies a single region. Missing or malformed labels leave the surface number available.

The viewer checks keyed dimensions within 0.06 inch to accommodate single precision, and also requires matching slots for plants and blinds. Missing keys in a validated table fail the lookup. The earlier dimensions and slot heuristic remains available for legacy data and unrecognized table layouts.

For library door panels, see [signed material references](doors.md#project-palette-and-signed-material-references). Some slots refer to the project palette.

For a placement with **121** and no **114**, read a botanical descriptor. Relative to the size field of 121, try the text at +4 or +118. Apply the descriptor checks above, requiring slot agreement. Otherwise approximate foliage from the name and dimensions. Additional plants can be ordinary symbols.

## Materials and embedded files

[Material reader](../../src/plan/material.rs) · [Independent field audit](../../tools/material_audit.py)

Type **57** describes a material. In the modern revisions, parse the following fields in order beginning at record +8. Each string is a u32 byte length, that many bytes, then one extra zero. Count bytes even when a string is empty. No color signature search is needed.

1. Two strings holding attribution and a second label or description. Skip 18 bytes, all zero here.
2. A u32 count of category strings followed by those strings. Next is a u32 count of four-byte codes followed by the codes. The code meanings remain open.
3. A 16-byte identifier candidate, byte 1, and the material name string. The next four bytes are the material number and blend flag. Call the following offset C.
4. Read the following fields relative to C. The extra five bytes in X18 move the abbreviation. The abbreviation itself has variable length. Let G be the byte after the map flag that follows its terminator.

| Field | Location |
| --- | --- |
| Material ID | u16 at C−4 |
| Blend flag, inferred | u16 at C−2, value 1 selects paint blending on opaque maps |
| Paint color | Three u8 values at C, followed by byte 255 |
| Temperature candidate and flag | X18 only, u32 at C+4 (5000 throughout), u8 at C+8 |
| Six other bytes | C+4 in X17, C+9 in X18. Meanings unverified |
| Abbreviation | Length at C+10 in X17 or C+15 in X18 |
| Map flag | One byte immediately after the string. 1 for identifier, 0 for empty |
| Map flag 1 | 16-byte asset identifier at G, zero at G+16. Tile extents at G+17 |
| Map flag 0 | Six zero bytes at G. Extents at G+6 |
| Extents | Two f64 inch values, width then height |

Run `python3 tools/material_audit.py samples` to verify 12,496 top-level materials in X17 and X18 plans and layouts. 1,499 abbreviations are nonempty. The old constant offsets moved 100 mapped plan entries away from their actual identifiers. The previous X17 paint scan also selected the wrong offset on 783 plan entries. Legacy materials occur in nested records and still use a heuristic based on the zero before the ID, a bounded ID and flags, opaque alpha and an apparent map flag.

All 2,462 primary identifiers resolve in the same document. The viewer uses tile extents in [0.1,4096] inches. This excludes 224 pairs of zeroes and ten pairs of 0.0625. The unit or special meaning of those cases needs confirmation.

Multiple materials can share the same texture identifier and use different RGB values. The viewer interprets a flag of 1 as a request to blend the material color with the texture. The display approximation adds each texel’s brightness deviation from the average to the saved RGB, clamping channels to the byte range. This preserves light and dark grain even when a paint channel is lighter than the original texture. The opaque bitmap cache key includes paint when the flag is set. Untinted bitmaps retain their original pixels. Separate masks and embedded transparency bypass this treatment. This interpretation is based on repeated wood and cladding assets. The exact authoring shader is unknown.

For horizontal floors with an opaque, unblended image, the renderer compares the stored color with the mean RGB of the decoded bitmap. If every channel in linear space is between 25% and 90% of the corresponding mean channel, it uses the ratio as a vertex tint. This approximates a darker finish while preserving the grain. The material preview, vertical trim, shared texture pixels and other uses of the map are unchanged. This display estimate does not change the interpretation of the blend flag.

Walk the counted [reference table](document.md#reference-table) in the second directory section. In a variant 1 entry, the material identifier G matches the 16 bytes beginning 44 bytes before the path. Compare identifiers byte for byte. Load only the corresponding ZIP member `Assets/<filename>`. Ignore absolute authoring paths. The reader rejects slashes and backslashes in the final filename.

Role 3 occurs for 2,456 primary map references. Five primary maps use role 4, and one uses role 15. These exceptions matter when an image is reused. Choose a map by its position and identifier. The directory role alone cannot dictate the shader input.

### Writing new materials

In all 19 modern sample plans the first type 57 envelope starts five bytes after a u32 slot count. Each slot begins with a presence byte. A zero consumes only itself. A one is followed immediately by a type 57 envelope, without an object handle. Its u16 material ID equals the zero-based slot index, counting gaps. Across the source plans the [independent audit](../../tools/material_audit.py) found 10,831 occupied slots and 562 empty slots. The next byte after the last slot is 1, followed by the u32 CAD drawing count. These findings apply to plan-level tables. Layouts and nested defaults need separate checks.

The [writer](../../src/plan/furniture/paint.rs) appends after the last slot and increments the count. Existing IDs and holes stay fixed. The writer limits IDs to 1 through 32767, the range the symbol reader can use. For each distinct finish in a batch it writes a new identifier and a name, empty attribution, description, categories, codes and abbreviation, blend 0 and the part's RGB after tint. X18 uses 5000 and flag 1 at C+4. The six subsequent bytes are zero. Identical RGB and color-map ID pairs share a slot.

Let S be the first byte after the two f64 tile extents. One common finish has a 327-byte suffix in X17 and a 404-byte suffix in X18. The same bytes from S to the end occur on both solid and mapped examples. The writer uses this form. S+98 is 1 and S+99 starts a type 312 envelope whose size word is 40. At S+107 a u32 count of two precedes two 16-byte entries. Each entry has a u32 key and three f32 values. Key 0 carries (1,1,1) and key 4 carries (0.4,0.4,0.4) in this form. No opacity or secondary image ID is supplied. The physical meanings of the keys and several other suffix fields remain unconfirmed.

A solid uses map flag 0 and two extents of 20 inches. A mapped part uses flag 1 and a [variant 1 reference with role 3](document.md#new-furniture-images). The exported tile is a square of side 1/0.0254 inches. This represents one UV repeat on each axis, independent of bitmap resolution. The face coordinates and both tile extents must use the same conversion.

The [image encoder](../../src/plan/furniture/bitmap.rs) stores RGBA PNG. GLB base-color maps use the material color multiplied by the editor tint in sRGB, rounded to byte channels. A user swatch replaces the original map and starts with a white multiplier. Apply that multiplier to the image in linear light, then encode back to sRGB. This keeps the map independent of Chief's stain shader. Alpha bytes survive in the PNG. The writer does not emit a separate opacity mask, sampler settings, vertex colors, normal maps, metallic or roughness channels. These limitations can affect the rendered result.

### Additional maps and parameters

An optional opacity identifier A starts **68 or 79 bytes before the X17 record end**, or **69 or 80 before the X18 end**. Validate these positions against the following observations before accepting a candidate.

* X17 has `00 ff ff ff ff 02` at A−22. X18 has `ff` at A−25 and f64 1 at A−24.
* Both have f64 0.5 at A−16, byte 1 at A−1, the identifier at A and zero at A+16. A+17 is 0 in the shorter case. The longer case has 1 at A+17 and a second 16-byte identifier at A+18. The difference in total suffix length is only 11 because the alternate representation occupies some bytes too.
* All 21 opacity slots resolve to role 15, 13 in X17 and eight in X18. The 12 paired slots all resolve to role 14. Asset labels suggest subsurface color for the second image. The viewer does not implement that effect. The constants above constrain this reader. Other mask thresholds or modes could need different tests.

Other identifiers in these records suggest bump or height maps (role 4), normals (5), roughness or gloss (6), and ambient occlusion (8). Evidence includes 531 normal labels in 539 role 5 occurrences, 109 roughness and 21 gloss labels for role 6, and 136 AO or ambient labels for role 8. These correlations do not establish channel conventions, gloss inversion, blending or strength.

Nested **306** has a u32 row count at +8, then 16 bytes per row at +12 through the exact end. Each row is a u32 key followed by three identical finite f32 values. In 6,147 tables the keys in order are 0, 1, 3, 4, 7, 10, 11, 12, 13, 14, 20, 21. Another 3,455 also have 2 after 1. Some values exceed one. Shader parameter assignments are unknown. See [hatch patterns](patterns.md) for the line arrays following these tables. Other payload fields remain unresolved.

Embedded alpha is also supported. Current bitmap limits include 32 MiB input, dimensions up to 8192 and a 128 MiB decoder allocation limit.

A material slot of 0x8000 often means inherited. When unresolved, surfaces can retain paint or a fallback. Architectural surfaces use projected UVs. Their exact authored mapping transforms remain unknown.
