# Rooms, surfaces, site and solids

[Format index](README.md) · [Floor dispatch](../../src/plan/mod.rs) · [Floor finishes](../../src/plan/flooring.rs)

## Layer lists

One recognizable assembly starts at a u32 count between 1 and 32. The first layer includes a 16-byte identifier at +4, a zero u32 at +20, f64 thickness at +24 in inches and a u16 material ID at +32. Check thickness in [0.001,96] and byte 1 at +51. This describes the part the reader consumes. Additional flags and the remaining layers are not fully decoded. The [wall profile table](architecture.md#wall-profiles-and-layer-table) is a different layout.

## Rooms and finish assignment

Use the [counted type 23 layout](properties.md#type-23) to locate the room statistics at R in modern plans. For legacy records the viewer still tries a pair of consecutive f64 values both equal to 8, falling back to a pair of 128, with R 67 bytes before the pair. Reject dimensions at or below ten inches, a diagonal of 3000 inches or more or implausible coordinates. The camera uses the stored center 60 inches above the estimated floor. This point can be outside an irregular room.

Candidate label locations, in precedence order, are a counted string 36 bytes after the start of `fd ff 01`, a string at R+321, the parsed room name and the linked room type. The first two searches are heuristics for overrides. The reader ignores the generic Living Area summary label.

In modern records, look for a u32 value 2 followed by a validated layer list. Use the first explicit ID with a recognized paint. For a slab containing several room centers, sum estimated rectangular areas by finish and take the unique largest total. This supplies a fallback for the top surface. For up to 64 linked room keys the viewer clips estimated room rectangles to the existing slab triangles, preferring smaller rooms at overlaps. If two linked rooms have matching side edges and finish, the viewer estimates continuity across a gap up to half their width and at most five feet. This applies only to the area remaining after all linked room finishes, within the same deck triangles. The estimate preserves cutouts and may still differ from an irregular room boundary.

## Slabs, stairs and extrusions

In X17 and X18 these records use a common edge marker `c9 ff ff ff ff ff 04 20` followed by a 40-byte line. The [roof decoder](architecture.md#roof-planes) accepts a broader family of prefixes.

| Type | Extraction |
| --- | --- |
| 52, slab | Read ordered line origins. After the last marker find the text `%automatic_description%`, skip five bytes beyond the text and read an f64 surface height followed by a layer list. See the deck and ceiling reconstruction below. |
| 46, stairs | Read the first line after record +100 as the run axis. For a candidate f64 tread run at T, read u16 step count at T+8, f64 rise at T+10, width at T−145, top at T−137 and start elevation at T−129. The tread material is u16 at T+36. |
| 47, landing | Collect lines whose +40 bytes are 01 05. Read f64 landing height and preceding tread height at 30 and 22 bytes before record end. Triangulate the outline and extend the sides by the difference. Estimate the finish from an incoming run ending on the perimeter one matching rise below, provided all such runs agree. |
| 263, prism | Collect edges after record +100. Relative to the last line read u32 paint at +389, f64 thickness at +399 and f64 top at +407. Extrude the outline down from the top. |

Stair runs must have 1 through 128 steps. Check run × count against line length and start + rise × count against top, each within 0.1 inch. For straight runs with a specified finish and at least two steps, the viewer extrudes a continuous side profile. It estimates a beveled nose projecting ten percent of the run up to ⅞ inch and slopes the underside between the first and last step bottoms. The stored rises, run length and width are unchanged. Simpler runs and failed triangulations use rectangular treads. When a flight starts about one rise above the estimated floor and matches a narrow candidate pattern, the viewer estimates one extra starter tread with a rounded left end before the run. The [rendering hint](../../src/plan/stairs.rs) needs independent examples before assigning meanings to the fields. It does not change the stored run count. At a transverse intersection with a straight flight the viewer clips inferred full-span guard rails to the sides of the flight. Nearby guards use estimated vertical balusters. Level and sloping handrails share an estimated rounded crown with a flat underside within a 2½ by 2 inch section. On a short return extended to the next level rail, the balusters meet the interpolated underside along the full span. The exact molding is unknown. On a return landing, the viewer also guards a short straight edge between two separate collinear edges matched to an incoming and an outgoing flight. Both widths, endpoint positions and elevations must agree. The same crossing test leaves any additional flight open. These are rendering heuristics. Adjoining tall railing voids at one sill can represent a single guard under different ceiling heights. For a continuous split opening along a complete straight run, the viewer estimates the rail slope from the rise and run. A level guard continuing uphill from the upper corner of a short return can also supply the sloped section. The viewer checks the finished elevation, the corner position, parallel alignment, a clear railing span and a unique matching run. For a finished modern run of at least four treads the viewer estimates a narrow skirt board on sides with a continuous wall face at the ends of the treads. The renderer checks alignment, height and openings along the full length. It uses the tread finish and leaves the open side clear. Winding stairs, other sloping rails and structural stringers need further work.

### Legacy walking surfaces

The legacy sample uses a different line prefix. The following observations are limited to the checked revision. The walkthrough emits these surfaces separately so previously saved designs keep their editable mesh indices.

* For a framed **52**, validate the [344-byte tail](architecture.md#wall-openings) and use its first f64 as the slab elevation in inches. Before the tail, look for `c9 ff ff ff ?? ?? 20 20 00` followed by a 40-byte line. The two unknown bytes vary. The contour header can share this prefix and carry a reference instead of a valid line. Within an outline require unit direction, positive length and consecutive endpoints within 0.02 inches. A ring must have at least three edges and close back to its first point. Triangulate the first ring with subsequent rings as holes. Reject broken or unclosed contours.
* For **46**, look for `c9 ff ff ff 01 00 21 20 00` after record +100, followed by a run axis. Verify the same dimensions, step count, total run and elevation equations as for a modern stair. Legacy tread paint and the starter hint remain unverified. The walkthrough uses rectangular treads.
* Chic Cottage supplies three validated framed outlines at 0 and 109.75 inches. Two contain inner rings. The three flights have 13, 14 and 4 treads. The 14-tread run starts at 0.875 inches, rises about 7.3167 inches per step and ends at 103.3083 inches. Its length of about 146.447 inches agrees with the line axis. The final rise to the upper deck is separate.

### Decks and flat ceilings

For an exposed deck edge under a stair guard, the renderer estimates the trim finish from a nearby flight ending one rise below the guard. It checks both endpoints of the edge, parallel alignment, the small vertical offset between deck and finished floor and agreement among candidate finishes. The deck rule affects only vertical rim triangles. On a railing wall with a single resolved guard and matching wall faces, the viewer also carries that finish across a thin level base directly below the tall railing opening. This requires the base to end at the guard sill and be at most two inches high. The walking surface and ceiling remain unchanged.

For a lower straight run with a finish and at least four steps, the renderer also checks for a single newel beside the first tread. It requires a parallel wall at that edge with a sloping profile under at least 65% of the run, within two rises of the tread line and following its pitch. The viewer estimates a handrail, balusters and an end post on that side. The newel comes from a named library placement. Railing style and spacing remain estimates.

For stacked straight flights, a sloped guard on the upper run can share the edge of the lower stair opening. The viewer estimates wood trim along that rim only when the lower flight follows the same side from end to end, its final rise reaches the sill, and both flights agree on the finish. Conflicting finish candidates keep the regular fallback. The guard still follows the upper flight.

Where there is no resolved guard finish, a vertical framed edge can also line up with a shallow type 54 recess in a wall. The renderer estimates wall paint only when both wall faces share a known finish, the edge runs parallel inside the recess, and both elevations match a measured deck assembly. Different candidate colors, lower assemblies and railing walls are excluded. The recess remains open. This is a visual estimate for exposed edges along stairwells.

For a two-layer type 52 assembly, measure from the layer count. In Austin and Timber Frame (X17) a second thickness occurs at +293. In Grandview and Modern Bungalow (X18) it occurs at +425. This places the second layer 269 or 401 bytes after the first. Check the u32 immediately before the second thickness for 1, the thickness for [0.001,96] inches and the byte 27 bytes after it for 1. These strides describe the observed slab variant only. Room finish lists can have different strides.

The viewer subtracts the sum of both thicknesses from the top for an elevated framed deck. Unrecognized two-layer decks retain the ten-inch estimate. Validated single-layer upper slabs also occur on unfurnished attic levels in Austin and Grandview. Above level one the viewer uses their lower faces as candidate flat ceilings. Zero-layer outlines do not by themselves establish a ceiling. Closed inner contours are treated as holes in both faces, with separate perimeter strips for framed decks.

**X18 room finish depth.** In the [paired revision](README.md#paired-x18-project-and-collada-export), a placed type 23 room can contain two consecutive assemblies. Start at the floor layer count P, preceded by u32 2. For a count N, the next tag at P + 400N + 1 is u32 1. The ceiling count follows at P + 400N + 5. The second thickness in either list is at +424, one byte earlier than in an X18 type 52 slab. For layer i starting at zero, add 400i to each field offset.

| Offset from count | Observed value |
| --- | --- |
| +20 | u32 layer index i |
| +24 | f64 thickness in inches |
| +32 | u16 material reference |
| +51 | Byte 1 |

The [reader](../../src/plan/finishes.rs) requires one complete pair, 1–32 layers per list, positive first thickness, nonnegative later thicknesses and at most 12 inches total per list. These are recognition limits. A zero-thickness paint layer is possible. In the export, the main floor has underlay from 0 to 0.125 and a covering from 0.125 to 0.875 inches. A 0.625-inch ceiling finish extends down from −10.75 to −11.375. The same thickness accounts for the faces at 102.875 and 108.875 beneath separate structural levels.

The reader raises the horizontal floor faces and placement height together when the slab links resolve and agree across the elevation. A room too narrow for a label can still supply a link. For flat ceilings, it lowers the underside when all decoded room pairs on the storey below agree on depth. Missing consensus leaves the structural elevation unchanged. These are surface adjustments after batching. They preserve the original bounds for saved designs and leave rims, holes and thresholds alone. They do not reconstruct individual layer solids or resolve every split ceiling.

#### Split-level X18 ceilings

In the [paired export](README.md#paired-x18-project-and-collada-export), the structural upper decks are at 114.25 and 120.25 inches. A single type 52 attic lid covers both. Its top is 223.25, with 5.5 inches of framing and a 0.625 inch room finish below. That gives 217.125 inches over the lower deck and 223.125 over the raised deck.

The [reader](../../src/plan/split.rs) measures from R, the first f64 room extent in a placed type 23 record. The following interpretations are provisional.

| Flag and f64 value | Observed use |
| --- | --- |
| R+267 and R+268 | Byte 1 with zero value on the reference deck, byte 0 with a signed local offset in inches on the raised deck |
| R+276 and R+277 | Byte 1 and zero for an inherited ceiling, byte 0 with a candidate explicit elevation in inches |

For the single-layer lid, the tail after the structural list has byte 1 at +2, a u32 count at +15 and 16-byte room keys beginning at +19. Its length is 87 plus 16 times the count. Keys refer to the storey below. Resolve them against the rooms linked by each deck. Require agreement within each deck and one nonzero offset confirmed by the difference in measured deck heights. Clip the lid against the raised deck outline and triangulate the intersection and remainder independently, including holes. Keep the unsplit count and bounds for existing saved designs.

A shallow landing centred against a narrower Open Below room on the same step retained the lower ceiling in the export. The reader estimates that exception using the touching room extents. Over a stair void, an explicit room elevation can supply a fixture mount before projecting to the next storey if a ceiling elsewhere on the same storey confirms the height. These two rules are reconstruction heuristics from one pair.

#### Storey visibility and transitions

For modern plans, the viewer uses fixed cabinetry, electrical records and rooms to decide whether to display an occupied storey. Attic, mechanical chase and open-below labels alone do not establish a floor. A base level with walls remains eligible. This is a display heuristic. A movable type 123 placement is excluded from that decision because inserting furniture on an empty attic level could otherwise change the inferred ceiling and light sources below.

For an X18 porch with baluster data, the viewer omits a level strip up to one inch thick directly over a short door between two type 54 voids. The lower void must reach the foot of the door and the upper void must span the wall. Premier showed a clear passage in one comparison where the computed strip was ¾ inch high. The gallery scan found no independent match for this arrangement. This is a rendering heuristic only. The stored opening heights stay intact.

At that passage the slab can end at the inside wall face. If a horizontal solid nosing spans the outside face at the same level or up to 1¼ inches higher, the viewer checks for one continuous deck finish along the inside edge. With no matching floor across the centre and a recess ½ to 8 inches deep, it extends the landing colour across the gap and down the front to the lower void boundary. This is a display estimate from one porch. The source deck, solid and wall profiles remain unchanged.

At an open level change, the viewer can apply the upper floor finish to a thin sill between two full-width voids. The strip must be level, ¼ to 1¼ inches high, with a tall opening above it and no railing or lower wall layer. Horizontal deck triangles at its base must cover the centerline continuously and agree on a finish. This is a rendering estimate. The elevation and step remain unchanged.

In a low oblique room view on macOS, a long floor triangle crossing the camera plane could disappear even with the other objects hidden. The viewer bisects the longest edge of top faces over 72 inches, up to five levels deep, after splitting by room finish. Each piece inherits the finish and world-space texture projection. This is a rendering workaround. It preserves the original slab footprint and openings.

Assigning the underside to the preceding floor and using a neutral finish are rendering approximations. The room view includes that surface while a floor cutaway hides it. This does not resolve dropped ceilings, sloping finishes or exact room boundaries.

### Open Below contours

An inner ring can also have a separate type 52 record covering the same area. Drawing both slabs seals the opening. For the observed one- and two-layer variant, let A be the count at the start of the assembly and T the position 4 + count × stride bytes after A. Use stride 269 for X17 and 401 for X18. In the room-linked variant, T+2 is 2, a u32 at T+15 counts 16-byte keys from T+19, and 68 bytes remain after the keys. Compare each key with the raw bytes at +8 of a placed type 23 on this floor. Follow its type reference to the room definition. Custom room labels can differ from the type.

The [slab reader](../../src/plan/slab.rs) omits both faces and the rim only for a nonempty list with every key resolving to the **Open Below** type and byte 1 at T+3. This combination appears on 12 X17 and 3 X18 gallery contours, including stairwells in Austin and Grandview. Neither condition suffices alone. The byte also occurs with Crawl Space and Patio, and five other gallery contours reference only Open Below rooms with byte 0. Its exact meaning remains unresolved. Unknown types and malformed tails retain the existing slab behavior.

Austin and Timber Frame (X17) and Modern Bungalow (X18) include slabs with repeated `%automatic_description%` markers after the last edge. On matching two-layer examples the room list follows the last assembly. The [finish lookup](../../src/plan/slab.rs) uses that list only when the original table fails validation and the second elevation, layer count, surface ID and depth agree. The counted list and trailer must fit to the end of the record. Other repeated descriptions can have a different elevation or layer count. Geometry still uses the first assembly.

### Floor boundaries for placement

The [editor](../../src/desktop/editor/placement/deck.rs) keeps the triangulated tops of the accepted type 52 floors before material subdivision. Inner rings and perimeter notches remain open. A ceiling underside, rim, tread, terrain triangle or temporary base cannot fill a hole. Within each floor number, the editor groups faces by elevation within 0.02 mm and clips away the portions of each edge covered from the other side. This removes internal diagonals and partial joins between adjacent or overlapping slabs.

The closest such level under the original centre supplies the [placement sweep](architecture.md#furniture-clearance-in-the-editor) with zero-width edge segments. Lifting a piece does not switch levels. Turns and resizes test the requested footprint. This viewer rule depends on decoded geometry and adds no field to the native format. Missing decks, including symbols with no supporting triangle under their original centre, have no edge check.

## Cached terrain

[Site decoder](../../src/plan/terrain.rs)

Type **95** supplies the base terrain. Its last f64 is the survey datum. Types **202**, **205** and **209** can carry similar surface meshes. The variable contour before the mesh prevents a fixed record offset. Locate a candidate u32 vertex count at V by the following relationships.

| Field | Location and validation |
| --- | --- |
| Bounding corners | XY pairs at V−52 and V−28 with increasing X and decreasing Y |
| Padding | Twelve zero bytes immediately before V |
| Vertices | V+4, count N from 3 to 500000, stride 24, f64 XYZ in survey inches |
| Triangle count | u32 at F = V+4+24N, positive and at most 2N |
| Triangles | F+4, stride 46, three distinct u32 vertex indices at +0, +4, +8 |

Require both arrays inside the record and all indices below N. The viewer tolerates XY deviations of one inch, or two inches for type 209 road edges. For display it extends only the rectangular outer boundary down to the soil base, leaving internal holes open. Subtract the base datum from Z. The reader raises overlays by 1/8 inch to avoid coincident surfaces and winds triangles upward.

**X18 soil depth estimate.** In the paired proposal the exported soil base lies 120 inches below the lowest cached ground vertex. The terrain record contains the same depth in a settings block after the triangle array. The following layout is provisional. Offsets are relative to the start of that block inside type 95.

| Offset | Observed encoding |
| --- | --- |
| +0, +8 | f64 1, then candidate depth in inches |
| +16 | i32 minimum value followed by eight zero bytes |
| +63 | Two bytes 01 01 |
| +65, +73 | f64 low and high survey elevations in inches |

Require one matching block and both survey elevations within 0.05 inch of the cached extrema. The reader accepts depths from 1 to 1200 inches, otherwise falling back to the previous three-metre estimate. Subtract depth from the actual minimum after datum conversion. Only the lower edge of the perimeter changes. In the paired project the minimum vertex at −36.0112 inches gives a soil base at −156.0112 inches.

For the surface, look after `description` and its NUL for a counted string. Advance by four plus its byte count. Check 22 zero bytes, u16 material ID at +22 and u32 tag at +24 (23 for ground, 21 for overlays). Inherited ground may use a unique library ground-cover texture.

## Boundary representations and visibility

[Solid reader](../../src/plan/brep.rs) · [Layer sets](../../src/plan/layers.rs)

### Counted solids and shape references

[Independent solid audit](../../tools/solid_audit.py) · [Byte coverage](coverage.md)

All 3,659 direct **281** records across the sample floors contain a counted Open CASCADE V3 text stream. Offsets include the **281** header. The u32 at +42 resolves to a [layer ID](#saved-camera-layers). The following sequence was observed in both X17 and X18.

| Position | Encoding | Evidence |
| --- | --- | --- |
| +70 | u8 | 1 throughout |
| +71 | u32 | Byte length L of topology text, excluding terminator |
| +75 | L bytes | Starts with a newline then `CASCADE Topology V3, `. A total of 14,716,859 bytes |
| +75+L | u8 | Zero. Set E to the byte after this terminator |
| E | u16 | Paint ID. Every value resolves to an occupied material slot in the same document |
| E+2 | u8 | 1 in 3,618 solids and 0 in 41. Unknown function |
| E+3 | f64 | Scalar candidate, often 1. Other values occur. No verified units |
| E+11 | u32 | Count of the [attached-object collection](framing.md#attached-object-collection), 0 or 1 here |
| E+15 when present | u8, 8 bytes | Byte 1 then a possible identifier. The last four bytes were zero |
| E+24 when present | envelope | **376** in all 1,406 positive cases. Total lengths 894, 898 or 913. Additional bytes follow |

The viewer limits the entire text field to 8 MiB, requires its zero terminator and searches for a newline followed by `TShapes ` only within that field. The decimal count N follows on the same line. The next N blocks end in asterisks. Assign them IDs from N down to 1 in stream order. All sample root references after the last block are `+1 0`. The location table is empty in these streams.

Each block starts with a two-letter kind, followed by variable attributes, a line of seven binary digits and zero or more references. Flags and references are on separate lines. A blank line immediately before the flags is absent in 74 face blocks with additional data. It cannot be used as the delimiter. A reference consists of an explicitly signed child number followed by a location number. All 219,303 links have location zero and point to already defined children with larger numeric IDs.

| Kind | Count | Referenced kind |
| --- | ---: | --- |
| Co, compound | 181 | So |
| So, solid | 3,659 | Sh |
| Sh, shell | 3,659 | Fa |
| Fa, face | 21,684 | Wi |
| Wi, wire | 21,747 | Ed |
| Ed, edge | 43,008 | Ve |
| Ve, vertex | 28,669 | None |

The sign encodes traversal orientation. The viewer follows ordered vertex links to close wires. When a face has one wire, combine its orientation with the shell's orientation of the face using exclusive OR. There are 71 single-wire faces with a negative reference. The reader triangulates planar polygons in a local orthonormal basis. It still omits 59 faces with multiple wires and can lose curved edges or faces. Exact surface evaluation, nonzero locations, individual shape flags, **376** payloads and the remaining suffix are unresolved. A valid reference graph alone does not verify the tessellation.

### Saved camera layers

The reader compares the u32 at record +42 of each modern roof plane or X18 solid with the entries in a saved camera layer set. For example, an alternate construction view can contain plywood on exactly the same plane as the finished roof. Drawing both creates a flickering joint. A recognized visibility flag takes precedence over drawing both, even when the materials differ.

[Directory audit](../../tools/layer_audit.py) · [Viewer](../../src/plan/layers.rs)

In modern documents, locate the gap before a top-level **380** or **401** following the **97** records. Two layouts without those definitions have a gap after **57** instead. Within this gap the audit locates an f64 16 followed by `40 06 80 0c`. Count from the first byte of that double. This is a corpus locator, subject to validation, and the meaning of the prefix is unresolved.

* At +430 for X17 or +405 for X18, a u32 counts consecutive named sets. Each set has a counted NUL-terminated title followed by a u32 layer count (viewer accepts 1 through 4096).
* Each layer begins with a u32 ID (compare the bit pattern even for negative-looking values), a u32 name length N, N name bytes and a NUL. Call the offset of this NUL S. The four bytes at S+1 appear to hold RGBA. The fourth is always 255 here. The u32 at S+5 appears to be line weight, commonly 1, 10, 18, 25 or 35.
* At S+9 read byte 0 or 1. With 1 skip an additional 16-byte style identifier. Let E = S+10 for 0 or S+26 for 1.
* In X17 the two final flag bytes start at E. X18 adds a 171-byte extension at E followed by f64 1 and f64 0.5 at E+171 and E+179. Flags begin at E+187. Check the pair at those positions. An earlier pair inside the extension could otherwise select the wrong flags.
* Both flag bytes must be at most 3. The viewer uses bit zero of the first as visibility. The next entry begins immediately after both flags. After the last set a counted NUL-terminated string names one of the preceding sets. It may identify the saved active set. The [per-view name](views.md#saved-layer-set-reference) independently references a set. Its visibility flags differ from the trailing selection in every resolved gallery view.

The [byte audit](coverage.md) found 792 sets and 220,737 entries in all 31 modern documents. The set directory and trailing name occupy 22,671,241 bytes. Every set in a document maps the same layer IDs to the same names. All 310 direct roof records and 3,659 direct solids resolve their +42 layer IDs in the corresponding document. Of 62,241 X18 extensions, only bytes 0 through 15, 46 and 57 through 62 varied. Most of the first 16 bytes are zero across the corpus. No interpretation of these extension bytes is required for the visibility rule.

The viewer still finds camera title candidates by the shortest valid English title containing camera and either view or 3D. Reject an incomplete set, blank or embedded-NUL name, duplicate ID or unsupported style. A short camera reference under the same title can resemble a one-entry set. Unknown IDs and undecodable sets remain visible. Compact sets can hide large site solids such as pools, so X17 solid visibility is left unchanged.
