# Walls, openings, trim and roof planes

[Format index](README.md) · [Wall reader](../../src/plan/mod.rs) · [Window decoder](../../src/plan/windows.rs) · [Roof decoder](../../src/plan/roof.rs)

## Wall profiles and layer table

Scan a wall (**6**) for a nested **31** header with the indicated size field. Offsets in the table are relative to that header's first byte, except for the profile start, which is relative to the line origin R.

| Revision | Size field of 31 | R | Profile start A | Profile stride B | Layer stride L |
| --- | ---: | ---: | ---: | ---: | ---: |
| Legacy | 88 | +46 | 99 | 57 | Unknown |
| X17 | 92 | +50 | 111 | 89 | 324 |
| X18 | 92 | +50 | 113 | 89 | 434 |

All reads after finding R stay within the parent wall. R starts with the standard 40-byte line. The u32 at R+46 is an initial profile count. At R+A+jB read two f64 elevations and then two f64 distances along the line. Interpolate the two heights over that interval. Multiple overlapping profiles give the lower and upper envelope of the wall. Thickness is estimated from twice the negative first start distance, limited to 4 through 12 inches.

**X18 end returns.** A first profile spanning only a short segment from a negative distance to zero can end at the axis origin. For example, the wall behind a two-bulb sconce in the revised proposal starts with [−4, 0] inches. The next two profiles each extend 2.25 inches beyond both ends of the axis, consistent with the 4.5-inch partition and fixture face in the export.

For an unbroken wall without openings, the importer uses the next two profiles if they agree in span and height, their end extensions agree within 0.001 inch, and the half-width is at least 2 inches and less than 6. This estimate only narrows the initial thickness. The plan wall, both mesh faces, trim and [wall fixture](library.md#wall-mounted-x18-fixtures) use the corrected width. The original mesh bounds remain available for saved design fingerprints.

For X17 and X18, try candidate profile counts n from the initial count through 256. Let T = R+A+20+nB. Look for a u32 layer count in [1,32] at T−32 and f64 1 at T−8. Extra sections can push this table beyond the initial count. Read u16 material IDs at T+jL. The first corresponds to the positive transverse wall face, the last to the opposite side. Do not combine adjacent flags into an ID.

### Exterior corners

The [corner join](../../src/plan/wall_corners.rs) is a reconstruction step. A native profile can project farther past a wall endpoint than half the adjoining solid's estimated thickness. This exposes interior paint on the crossing end caps. For an unambiguous convex right angle on one floor, the viewer brings both exterior faces to the same point and tucks the caps inside the adjoining solids. It adjusts only the parts beyond the wall axes' endpoints, before projecting textures. The original bounds remain part of the saved design fingerprint.

The estimate requires modern walls with distinct inside and outside finishes, a single assembly, overlapping end heights and enough extension to meet. It skips ends cut by doors, windows or tall voids. Shallow slab recesses up to 16 inches high remain cut into the joined solid. Railing text alone can occur inside a solid wall's nested records. The source profiles and opening dimensions are unchanged.

### Split exterior walls

[Layer reader](../../src/plan/wall_layers.rs)

A wall can have a second assembly below a horizontal break. In the observed X17 and X18 walls search after the last primary layer ID and its following 18 bytes for `c9 ff ff ff 01 01`. Variable estimating components can intervene. Let Q be 54 bytes after the start of this marker.

| Relative to Q | Field used |
| ---: | --- |
| −40 | f64 transverse adjustment in inches. Negative values bring the lower surface forward |
| −32 | u32 layer count, 1 through 32 |
| −12, −8 | u32 zero and f64 1 for recognition |
| 0 | u16 exterior material ID |
| +19 | Byte 1 in recognized tables |

Check that the final layer fits using the revision stride L. Look in the original profiles for a nearly full-width horizontal span with u16 zero at profile +32 and a nonzero layer index at +34. Its height supplies the change of finish. The reader requires agreement among such spans and a recognized secondary paint. It splits each surviving wall strip at that elevation after subtracting door and window openings. The inside face stays in place. The implementation handles one horizontal change and conservatively skips ambiguous or partial spans. The same logic handles masonry below siding and metal below masonry.

## Wall openings

Search inside the entire wall including groups for **9** (door), **10** (window) and **54** (void). Honor the child's own length. Headers vary by style. For 9 and 10 use the following tuple O.

| Interpretation | Type | X17 and X18 | Legacy |
| --- | --- | ---: | ---: |
| Distance to opening center | f64 | 0 | 0 |
| Width | f64 | 8 | 8 |
| Height | f64 | 26 | 20 |
| Head relative to elevation | f64 | 34 | 28 |
| Reference code | u32 | 42 | 36 |
| Elevation adjustment | f64 | 46 | Derived from slab or profile |

Find O by looking for reference code 1 or 2 within the first 8192 bytes of the modern record, subtracting 42 and validating the tuple. The search bound is a viewer limit. Variable headers can put O beyond 4 KiB in X18 doors. For legacy, find `00 00 0a 00` and subtract 16. Reject centers beyond the line, widths outside [1,500), heights outside [1,400), or absolute relative heads of 1000 inches or more. For modern records add the adjustment to get the head. Subtract height to get the sill. The viewer splits wall strips at opening boundaries and profile breaks.

### Wall limits in the editor

The [placement check](../../src/desktop/editor/placement.rs) reuses the wall profile and opening sections above. On each horizontal move it clips wall strips to the vertical span of the object and fills window sections for collision. Door and void sections remain passages. The object uses the [symbol frame](library.md#placement) with its current scale and rotation. The wall uses its edited dimensions and origin. Plan (X, Y) corresponds to viewer (X, −Z) after conversion to metres. A continuous sweep checks the two axes of each rectangle, including any wall profile that extends past the nominal wall end.

This is editor behaviour. It adds no native collision field, changes no original coordinates and makes no inference about Chief's placement rules. The [sample check](../samples.md#furniture-movement-check) uses a separate design file.

### Furniture clearance in the editor

The same sweep uses one oriented box per editable symbol on the same floor, independent of finish count. The editor uses the last applied placement of each neighbour. A marked part in a mesh export uses its original world bounds as the starting frame. Grouped architecture and unmarked export parts are excluded.

An elevation edit first checks vertical travel against boxes with overlapping footprints. The editor checks the proposed angle and scale at the starting position, then sweeps horizontally against boxes whose height intervals overlap. Contact permits sliding. Existing intersections can separate along the shallowest penetration axis. This approximation can block valid space between table legs. Rotation checks the requested angle only. The rules describe editor behaviour and introduce no native fields.

### Legacy elevation and joinery

[Legacy decoder](../../src/plan/legacy.rs)

Legacy O+40 can contain flags or zero even on upper levels. For a framed slab (52) use a candidate 344 bytes from its end. Read the f64 datum at +0. Require u32 values 2 and 0 at +8 and +12 and plausible finish and structural thicknesses at +16 and +51. Use a shared datum only when all recognized slabs on that level agree within 0.01 inches.

Add the relative head to that datum. Test the whole opening against the interpolated vertical envelope at its center. Where the slab is missing or the opening would extend through the roof, try the highest horizontal profile under the opening that keeps the sill and head within the wall. This is an estimate for split levels and basements.

The [legacy window footer](windows.md#legacy-footer) stores operation and grille counts. The default operation comes from the nested catalog. Legacy garage door descriptions trigger an estimated sectional panel grid with top glazing.

For a legacy type 54 of total size 621, check u32 2 at +326. The f64 center, width, height and relative head are at +290, +298, +310 and +318. The viewer applies voids taller than 24 inches. Shallow cuts can correspond to the as-yet unmodeled slab rim.

### Modern voids and doors

For type 54, start at record +223 in X17 or +502 in X18. Read center, width, height and absolute head at +0, +8, +26 and +34 from there. A full-length void with baluster metadata can indicate a railing. For tall modern voids with both rail and baluster metadata the viewer also accepts an off-wall center when the interval overlaps the axis and extends at most twelve inches past either end, allowing 0.02 inch for rounding. This display tolerance keeps short end segments of split railings. Post spacing and rails are estimates. The viewer approximates continuous cladding when a 3–16 inch high void starts at the base of a wall with distinct face finishes, spans at least 80% of it and reaches within a wall depth of both ends. The span test includes touching segments of equal thickness. Each sill must match the lowest wall profile at its own midpoint, allowing a step where the floor elevation changes. The viewer keeps the wall across this recess if the profile continues at least eight inches higher. This helps the single solid wall model cover floor rims and gable seams. It does not identify a new void type.

For type 9 see [door assemblies](doors.md) for operation codes, inherited styles, the project paint palette, section and leaf counts, type 114 panel matching and the shorter legacy block.

## Window style and shape

The [window specification](windows.md) covers inherited operations, treatment records, paint, sash and grille fields, grouped casing, circular openings, segmental arches, raked heads and peaks. The reader uses the same profile for the opening, frame and glass.

## Roof planes

A roof (**50**) stores an ordered outline followed by a baseline. Modern line tuples follow the suffix `ff ff 00 20` or `ff ff 04 20`. The preceding identifier varies. Matching one specific identifier drops valid slopes. Legacy tuples use `ff ff ff 01 00 20 20 00`. Validate the 40-byte line at each match. All offsets below start at the line tuple.

| Field | Legacy | X17 | X18 |
| --- | --- | --- | --- |
| Outline discriminator | Valid line before baseline | +40 bytes 01 06 | +40 bytes 01 06 |
| Baseline discriminator | Plausible height and pitch | +40 bytes 00 00 00 00 30 00 | Same as X17 |
| Baseline height H, f64 inches | +47 | +55 | +55 |
| Pitch angle θ, f64 radians | +55 | +75 | +76 |
| Exposed edge hint, i32 | Unknown | +45 equals −20 | +45 equals −20 |

Let B be the baseline origin and (dx,dy) its direction. For outline vertex P compute height **H + dot(P−B, (dy,−dx)) × tan(θ)** before converting to viewer space. The decoder bounds absolute pitch below 1.56 radians and absolute height below 3000 inches. Legacy baseline detection also requires absolute height of at least 12 inches.

1. Collect up to 4096 edges before the first baseline. A ring ends when the current end point is within 0.02 inches of its starting point after at least three edges. Use origins as vertices.
2. Triangulate the first loop as the exterior and subsequent loops as holes. Join each ring separately along its edges. This assumes a single connected exterior per plane.
3. Look for a second, lower baseline with the same origin, direction and pitch. Current tolerances are 0.05 inches in origin, 0.001 in direction and 0.0001 radians in slope. A vertical separation of 2 through 18 inches supplies the edge depth. Otherwise estimate 0.14 metres.
4. For a covering, search after the baseline for the first plausible [layer list](surfaces.md#layer-lists) of at least two layers with first thickness at most four inches. Apply its first finish to the top. Free eaves and rakes get a narrow lip and soffit return. Their dimensions are renderer choices.

**X18 pitched assemblies.** In the paired proposal, a type 50 covering list with count 3 has a 457-byte layer stride. Relative to the count word plus 457 × i, +20 is the u32 ordinal i, +24 the f64 normal thickness in inches, +32 the u16 material and +51 a byte equal to 1. Observed thicknesses were 0.125 for covering, 0.5 for sheathing and 6 or 7.5 for framing. Check the first covering list, three complete strides and consecutive ordinals. The reader accepts sheathing from 0.01 to 4 inches and framing from 2 to 24. Other layer lists can have different strides.

For [pitched fixture placement](library.md#x18-soffits-and-supported-fixtures) the observed surface below the projected baseline is consistent with subtracting the framing and room finish along the roof normal. The lower parallel baseline used for fascia depth can give a different result. The viewer retains that baseline for drawing the roof.

An X18 flat plane on an unoccupied attic storey can have a baseline at the underside of the structure. For a plane without holes or a measured lower baseline, the viewer subtracts the agreed room finish from that height when available. The paired export shows the flat soffit at 229.0272 inches beneath a baseline at 229.6522. This estimate applies only to the underside. The fascia retains its separate depth estimate.

Later outlines can describe soffits and framing. The reader does not yet reconstruct them independently. Curved rakes, intersecting valleys, stepped fascias and full soffit geometry remain incomplete.

### Roof lights and tunnels

Read [skylight outlines](../../src/plan/roof/skylight.rs) inside the modern **50**. A **390** envelope can precede the actual roof baseline. Its nested edges have the same discriminator bytes as a baseline. Skip the entire bounded envelope during the line scan, including when searching for a lower baseline. A false match here can drop a whole slope.

At +9 relative to the **390** tag look for a bounded child. A **48** polyline supplies four consecutive valid lines in the inclined plane. Each line has the usual 40-byte tuple. Require successive directions to be perpendicular within 0.001 dot product and neighboring endpoints within 0.05 inches, including closure. The first two lengths give the aperture dimensions. For a **35** circular candidate use f64 dimensions at child +202 and +210. Require both dimensions from 4 to 480 inches.

Match each descriptor at most once to an inner ring on that roof. Use the lengths **after** projecting the ring onto the slope. Rectangles must have four right angles within 0.01 normalized dot product and match both pairs of sorted side lengths within 0.15 inches. For a tunnel require at least eight points and twice each distance from the mean vertex to lie between 92% of the smaller dimension and 108% of the larger. The tolerances are viewer choices. Equal-size candidates are interchangeable. Location comes from the hole, not the descriptor's local coordinate origin.

A matched rectangle gets transparent glazing and a mitered curb. Estimated curb width, vertical lift and glazing lift are 46, 85 and 73 mm respectively.

For a matched **35**, take half the smaller descriptor diameter as the bore radius r. The record supplies the aperture dimensions. The following profile is a rendering approximation based on the proportions of the [published tunnel section](../samples.md#detail-checks).

* Extend each ray from the ring center in the pitched roof plane to a horizontal distance 1.45r. Raise the flashing foot 2 mm above the plane.
* Set the level lip at the greater of the highest ring vertex plus 0.46r and the highest flashing foot plus 0.10r. This keeps the uphill edge clear on steep pitches.
* Transition the liner to radius r, widen the rim to 1.24r and join the outside to the foot. Revolve the [sampled profile](../../src/plan/roof/skylight.rs) through the ring azimuths. The transparent cover rises 0.75r with a short lip, rounded shoulder and crown. These ratios are estimated. No independent dome dimensions have been verified.

No free-edge soffit is emitted inside holes.

#### Matching the lower opening

The viewer infers the shaft from inner rings across the floor's roof planes. There is no verified shaft ID. Collect rings before emitting their reveals. For each glazed opening, consider unused unglazed rings among the first 4096 collected. The following tolerances are reconstruction choices.

1. Require the same vertex count from 4 to 128. The mean vertex must be 1 inch to 3 m lower, with a horizontal shift at most 40% of the longer descriptor dimension.
2. Align the first corner by the nearest radial direction in plan and try both winding orders. Every upper vertex must be more than 5 mm above its mate.
3. Require corresponding plan edge directions to have dot product above 0.98 and lower to upper length ratios from 0.4 to 2.5. Require ratios within 5% of unity for at least two rectangular edges or every circular edge. This allows rectangular wells to flare.
4. Choose the smallest sum of center drop and horizontal shift. Use each lower ring once. Connect corresponding edges with light-colored lining and continue through the lower plane thickness. Omit the duplicate upper reveal. Close round shafts with a translucent diffuser on the underside of the lower plane.

Unpaired openings retain their own depth. Only matched lights get roof glazing. The roof visibility control hides the assemblies in cutaways. Flexible tubing, flashing profiles and manufacturer-specific frames remain unresolved.

### Intersections between slopes

For the modern subset the viewer retains non-exposed edges from the exterior ring for comparison across planes and levels. It excludes inner rings so flashing cannot cover a skylight or dormer opening. The current intersection details are inferred geometry. The following tolerances are reader choices.

1. Project the endpoints of the second edge along the first. Require opposing directions (dot product at most −0.99995) and at least three inches of overlap. This allows one long ridge to meet multiple shorter edges.
2. At both ends of the overlap, find the closest point on each line. Require separation of at most one inch in plan and two inches in height after projection onto each roof plane. Test both ends to exclude roofs that simply cross in projection.
3. On clockwise outlines the inward slope perpendicular to an edge is the dot product of baseline direction and edge direction times tan(θ). Add the two inward slopes. A negative sum denotes a ridge or hip, a positive sum a valley. Skip absolute sums below 0.02 as approximately coplanar.
4. Build two strips sharing a center line over the common span. Project their outer margins back to the respective slopes. Use the covering on each side of a ridge and a neutral flashing color in a valley. Estimated widths per side are at most 3.5 and 2.25 inches respectively.

The intersection pass is limited to 4096 candidate edges and 32 matches per edge. It does not infer joins for widely separated outlines, arbitrary curved transitions, or unmarked secondary roofs passing through a larger surface.
