# Window defaults, styles and profiles

[Format index](README.md) · [Opening dimensions](architecture.md#wall-openings) · [Style reader](../../src/plan/windows.rs) · [Profile reader](../../src/plan/windows/head.rs)

Read each **10** inside a wall using the opening tuple O. Width W, height H and absolute head Z describe the bounding rectangle. Custom heads can occupy only part of this rectangle. Keep the style and shape decoders independent so that an unknown grille still permits a shaped opening. All lengths are in inches unless a different scale is specified.

## Defaults and placement

Before the first floor (**30**), look for a top-level **10** for the modern window default. Do not instantiate it. The legacy sample nests the default in **210**, whose child scan starts at record +8. A placed operation of 0 inherits the default operation. A zero grille count can be intentional and stays zero. Dimension fields can use 0x7ffe and paint fields can use 0x8000 to request the corresponding default field.

The distinction matters even between plans of the same revision. The default may be a fixed light, a hung sash or a single or double casement. Without a usable default the reader leaves the pane undivided unless an explicit style or grille supplies more information.

## Modern style footer

Locate the first estimating component (**376**) after O. Let E be four bytes before that tag, at the component count. In a record without components use the exclusive end of the window record. Normally the style footer F is the 80 bytes at [E−80,E).

A window treatment can interrupt this layout. Look before the component list for `05 00 00 01` immediately followed by **114**. Take the 40 bytes ending immediately before the tag. Skip the bounded descriptor using tag + 4 + its u32 size, then append the next 40 bytes. Reject sizes below 8 or either half running outside the record. Use the resulting logical F for offsets below. This preserves the style surrounding a blind or shade. The viewer can place a [matched blind](#blind-and-shade-meshes) from this descriptor.

| Offset from F | Type | Interpretation |
| ---: | --- | --- |
| 0 | u32 | Operation, accepted range 0 through 32 |
| 4 | u16 | Candidate sash dimension in sixteenths. Accept 8 through 96 after inheritance. Cap rendered width at one fifth of the smaller opening dimension. |
| 12 | u16 | Interior frame paint candidate |
| 14 | u16 | Vertical grille divisions, at most 16 |
| 16 | u32 | Horizontal grille divisions, at most 16 |
| 20 | u8 | Pattern options. Value 4 with +30 equal to 2 suggests prairie lights. |
| 30 | u8 | Pattern selector. Value 3 with a horizontal count suggests a single upper row. |
| 36 | 3 bytes | Required `05 00 00` |
| 39 | u8 | 0 for a contiguous footer, 1 before the treatment record |
| 69 | u16 | Exterior frame paint candidate |

On each side of the wall the renderer uses the corresponding frame color for the casing, bars and rails. Positive transverse distance faces outside. A missing finish falls back to the inside paint or a neutral dark frame. These paint roles and the interpretation of +4 are inferred. The other dimension fields, including +6, +8 and +10, are not fully understood.

### Glazing material and decorative panes

A modern type 10 can assign a glass finish separately from the two frame paints. In the opening options before the first type 376 component, locate the sequence `c9 ff ff ff ff ff ff ff` (signed 64-bit −55 if read as a single value). Its precise meaning is unknown. The candidate glass material is the **little-endian u16 immediately before** the sequence. The preceding eight bytes are seven zeros and either 00 or 80. The reader limits its search to 16 KiB and rejects ambiguous matches. It uses IDs 1 through 0x7fff. An inherited 0x8000 uses the window default, then the [plan glazing slot](doors.md#project-palette-and-signed-material-references) at P+44.

Examples from the cached projects support this interpretation. The Modern Bungalow window annotated “Privacy Glass both Sashes” refers to material 141, Privacy Glass - Level 3. Two Bachelor View Deck As-Built windows refer to 67, Frosted Glass. Grandview has 25 explicit references to 60, Glass Standard. Some records lack this sequence. A name in an estimating component by itself does not assign a material to a pane.

The viewer preserves the existing blue-grey appearance for standard clear glass. For coloured, privacy and image-based glazing it assigns colour and estimated opacity to that opening's vertices. The estimates are display choices, not measured optical transmission. A linked type 57 colour image and optional opacity mask use the existing local asset resolver. Missing or unreadable images retain the fallback paint.

The renderer fits one image over the full glazed extent, including shaped openings. It projects along the wall and up, so the design is continuous across sash bars and reads in reverse from the other side. This is an approximation of decorative glazing. Independent sash maps, authored image transforms, physical refraction, light projection and raised leadwork are unresolved. The renderer packs at most 16 image materials per wall and eight million RGBA pixels per project. Clear and unmapped panes sample a white margin. This keeps mixed glass and moving door ranges in the original batch. Derived images do not change saved-design fingerprints.

### Operation and grille interpretation

| Resolved value | Observed association | Viewer behavior |
| ---: | --- | --- |
| 2 | Pass-through | Trim and frame, no glazing |
| 3 | Vent or louver | Estimated parallel slats, no glass |
| 4 | Fixed glass | Single light without a meeting rail |
| 7 | Hung sash | Two sashes separated at half height |
| 10, 11, 12 | Single, double and triple casements | One, two or three equal panels, each with its own grille |
| 28 | Hopper | Single closed light |
| 31 | Library window | Estimate slats when the record contains the category `ventilation`. Other library profiles are unresolved. |

For an ordinary grille put N bars at fractions k/(N+1) for k from 1 to N. Apply counts within each sash, excluding its meeting rail. With selector 3 keep only the highest horizontal bar, at N/(N+1) from the bottom. A count of four yields one bar four fifths of the way up. With the prairie option, place a pair of perimeter bars instead of three or more evenly spaced divisions. A hung prairie grille occupies the upper sash. Insets and bar thicknesses are estimates. A complete [custom block](#custom-grille-paths) takes precedence over the regular bars. Meeting rails and sash boundaries remain in place.

### Custom grille paths

Within a window, the [grille reader](../../src/plan/windows/grille.rs) looks for **236** with a **41** drawing block after its eight-byte header. The u32 immediately before the first child tag in **41** counts 1 to 128 consecutive records. Reject the custom drawing if a child is unsupported, truncated or invalid, or the count disagrees with the children. This permits the regular grille to take over. With E the exclusive end of the last child, read drawing height at E+33 and width at E+41, both f64.

| Child | Total bytes including tag | Geometry |
| --- | ---: | --- |
| **31** | 96, 388 or 394 | Straight chord at +50 |
| **40** | 148, 440 or 446 | Chord at +50 followed by circular arc data |
| **35** | 218 or 294 | Six f64 values in the last 48 bytes. First axis endpoint X and Y, unit direction X and Y, then two diameters. |

The [shared CAD reader](../../src/plan/windows/drawing.rs) uses these offsets relative to the chord, including in [inline molding edges](#molding-sections).

| Offset | Encoding | Meaning |
| ---: | --- | --- |
| 0, 8 | f64 pair | Start X and Y |
| 16, 24 | f64 pair | Unit direction |
| 32 | f64 | Distance to the other endpoint |
| 45 | u8 | [Extension flag](drawings.md#line-arc-and-ellipse-records). When set, add 292 bytes in X17 or 298 in X18 to all remaining offsets in this table. |
| 46, 54 | f64 pair | Arc center X and Y, **40** only |
| 62 | f64 | Radius |
| 70, 78 | f64 pair | Start and end angles in radians |
| 86 | u8 | 0 clockwise, 1 counterclockwise |

Unwrap the angular difference in the indicated direction, up to one turn. Check that both points on the circle lie within 0.02 drawing units of the chord endpoints. Retain the chord endpoints to preserve joins. For **35**, advance half the first diameter along the direction to get the center. Use the perpendicular for the second axis. Subdivide arcs and ellipses by radius and sweep, with at most 192 segments per curve.

For drawing width W and height H, map each point to `(-2x/W, 2y/H - 1)`. This puts the origin at bottom center, with X increasing opposite wall distance. Clip each finite segment to the unit disc for round windows or the square from −1 to +1 for flat heads. Scale by the clear half-extents after sash inset and add the opening center. Join consecutive visible segments with mitered edges. Bar thickness is estimated.

The observed round window design is 53 by 49 drawing units with its transverse line at y=25. All eight sampled custom grilles contain two straight lines. The arc layout also occurs in real molding sections. The ellipse interpretation comes from related CAD records. Mixed curved grilles have synthetic test coverage only. Arbitrary block transforms and custom patterns on raked, peaked and arched heads remain unresolved.

### Blind and shade meshes

A split footer can point to a library placement. The viewer checks the first 512 bytes of the bounded **114** for the category text `window treatments` and a case-insensitive `blind` or `shade` fragment. A shutter or lintel can also be a **114**. Treating every such record as fabric would introduce spurious blinds.

Use the [library dimensions and slot table](library.md) to match **116** within 0.06 inches, requiring exact ordered slots even for a single candidate. For example, one observed definition has slots Hardware, Pull and Main. The main fabric covers only part of its height. Normalize the mesh as a whole so the pull can extend beyond the fabric. Use the descriptor's material IDs.

For a flat glazed opening let D be the first dimension after the f64 0.5 marker in the matched **114**. Multiply the f64 dimensions at D+0, +8, +16 by the corresponding candidate scale factors at D+24, +32, +40. X spans the opening, Y gives fold depth and Z gives assembly height. Accept width and height from half the corresponding opening span to that span plus 24 inches, with depth from 0.05 to 12 inches. Otherwise inset by the rail width on all edges and use the native depth if valid.

Center the fitted assembly horizontally and vertically. The inset on each side is half the opening span minus half the fitted span. Both observed blinds fit 28.3 × 70.3 inches in 30 × 72 inch openings, giving 0.85 inch insets.

#### Mounting depth

For an inside fit, use the **116** mesh to locate the front of the headrail. Find the case-insensitive `Hardware` slot in the ordered table. Across all vertices of the parts using that slot, take the minimum local Y. Subtract it from the entire symbol's maximum Y and divide by the native Y span. Multiply the resulting fraction by the fitted depth. Use the entire fitted depth if the slot is absent or the fraction is invalid. The two sampled meshes share one definition. The hardware extends 0.75 inches from the back while the pleats extend approximately 1.299 inches. The folds can thus project about 0.549 inches beyond a flush headrail.

The following is a **placement estimate**. Zero depth is the interior wall face. Positive depth points toward the room. In a flat glazed opening with a recognized treatment, recess the interior edge of the frame by `R = max(0, wall thickness / 2 − max(rail width, 1.1))`. The 1.1 inch minimum clears half the modeled meeting rail. Preserve the exterior frame face. Place the back of the blind at the greater of −hardware depth and 1/16 inch minus R. This keeps the hardware flush when possible and prevents the back crossing the sash in a shallow reveal. If either fitted span meets or exceeds the opening span, mount outside at interior casing projection plus 1/16 inch. There is no verified independent mounting, drop or animation field. Unmatched assets and other treatment types are omitted.

## Modern shape block

Let S be O+57 in X17 and O+58 in X18. Positions along a wall increase from the low end of the opening interval L to the high end R. The exterior-view offsets in this block arrive in reverse order.

| Offset from S | Type | Interpretation |
| ---: | --- | --- |
| 0 | u32 | 0 for planar heads, 1 for a circular candidate, 2 for a segmental arch candidate |
| 4 | f64 | Circle radius or candidate arch rise |
| 17 | u8 | Number of head points for planar forms, 2 for raked, 3 for peaked |
| 18, 26, 34 | f64 each | Head offsets from Z. With two points, +18 is at R and +26 at L. With three, +18 is at R, +26 at the peak and +34 at L. |
| 50 | f64 | Distance from R to the interior point for a peak |
| 66, 68 | u16 each | Candidate interior and exterior casing widths in sixteenths |
| 70, 72 | u16 each | Candidate interior and exterior header heights in sixteenths |
| 78, 80 | u16 each | Candidate interior and exterior trim projections in sixteenths |
| 82, 83 | u8 each | 1 indicates a possible join toward smaller or larger wall distance respectively |

* **Trim.** Read the same S fields from the default **10** opening tuple. Resolve each placed 0x7ffe from its corresponding side and field. Accept positive casing widths up to 12 inches, header heights up to 16 and projections up to 4. Other values use the display fallback, 8% of the smaller dimension capped at 2.5 inches for casing, the casing width for the header and 0.75 inches for projection. Reciprocal side joins still limit jambs and sills. Circular surrounds use casing widths radially. These roles are inferred from recurring dimension pairs and drawing notes. The fields at +74 and +76 and sill overhang remain unresolved. See the section slots below for alternate trim.
* **Rake and peak.** Interpolate the head offsets linearly between successive points. The peak lies at R minus the value at +50. Require the top offset within 0.05 inches of zero, all ends at least one inch above the sill, and an interior vertex more than 0.25 inches from both jambs. For a rake the highest end defines the top. Invalid shapes fall back to a rectangle.
* **Circle.** Require both twice the radius and H to match W within 0.05 inches. Use the two semicircles for the lower and upper wall cuts. Render a 48-segment annulus and a glass fan or vent.
* **Segmental arch.** Interpret rise r in [0.25,W/2] and below H−1 as a circular segment. The radius is W²/(8r) + r/2. At horizontal displacement x from center, the head is Z + sqrt(radius²−x²) − radius. The sill stays at Z−H. This approximation does not identify other arch families.
* **Cuts.** Split the wall at the peak, or at the projected vertices of a half-circle for curved heads. Apply the same profile to the frame, head casing and recessed glazing. Inside and outside trim overhangs use the nearest endpoint elevation.
* **Joined windows.** Require a reciprocal flag on a neighboring window in the same wall, with heads and sills matching within 0.1 inches. Accept a gap from −0.01 through 8 inches. Assign half the nonnegative gap to each adjoining casing and stop both sills at the joint. A single flag is insufficient. Vertical joins and built-up decorative headers remain unresolved.

### Molding sections

The [molding reader](../../src/plan/windows/molding.rs) checks the u32 at S+144. A value of six introduces a local list at S+148. Otherwise the reader uses the plan default list. For each slot, consume a u8. Zero leaves the local slot empty. One precedes eight opaque bytes and a bounded **93** with a **122** child. Stop at an unexpected flag or invalid envelope. The inferred pairs are 0/1 casing, 2/3 separate header and 4/5 sill, with the interior first in each pair.

Inside **122**, look for a u32 edge count from 3 to 64 followed by inline CAD edges. Each starts with a u16 type, **31** for 90 bytes or **40** for 142 bytes before optional extensions. Check the flag at edge +89 and include the revision-dependent extension before advancing. The reader checks the first marker at edge +40 for `ff ff 04 00` or `ff ff 04 20`. The [chord](#custom-grille-paths) starts at +44. Require all joins including closure within 0.01 inches, at most 256 distinct stations, X span 0.01 to 24 inches and Y span 0.01 to 36 inches.

Normalize the section to its bounding rectangle, keeping the original dimensions. X projects from the wall face and Y spans the trim. Sweep casing along each jamb and across head stations, fitting it to the resolved projection and width or header height. A separate header or sill uses its native dimensions. Cap each sweep with a triangulation of the section. Missing sections use rectangular trim. Circular surrounds remain annular. The flat back normally lies at minimum X. Mirror X if the maximum X edge alone covers the whole height (within 0.1%). This geometric convention leaves ambiguous sections in their drawn orientation. The flat edge test is a heuristic. There is no verified mirror flag.

For flat heads with two nonzero jambs and no separate lintel, carry each casing vertex continuously from the left sill through both top corners to the right sill. With normalized distance v across the profile, each corner extends horizontally by v times the local jamb width and vertically by v times the header height. The inner edge meets the opening and the outer edge follows the casing outline. This creates two miters with no internal end caps. Separate headers, shaped heads and zero-width joints use individual sweeps. Orient side triangles by the signed area of the mapped section relative to its direction of travel. Orient the end caps away from the path. The slot roles and join treatment remain provisional.

## Legacy footer

Locate a 71-byte tail at the end of the record. For ordinary windows this starts at O+360. An earlier **93** block can change the distance from O. A bounded **114** treatment can also interrupt the tail after 42 bytes, with byte 1 immediately before the tag and 29 bytes after its exclusive end. Let B be the start of the tail before any treatment. The reader requires at least 360 bytes before B in the placed tuple.

| Offset from B | Type | Interpretation |
| ---: | --- | --- |
| 0 | u8 | Operation, at most 32. Zero inherits the nested default. |
| 11, 13 | u16 each | Vertical and horizontal counts, each at most 16 |
| 15 | 2 bytes | Required `01 01` |
| 36 | u32 | Required 5 |

The f64 value 1 at O+156 occurs on multiple operations and is insufficient evidence for a meeting rail. Use the resolved operation instead. Legacy shape and finish inheritance remain incomplete. See [sample checks](../samples.md) for the drawing references and [the tests](../../src/plan/windows.rs) for synthetic examples.

### Viewer fallback for inherited frames

After applying the modern window default, the viewer estimates off-white interior paint if the frame still inherits and the exterior trim resolves to a paint. A missing palette entry alone does not trigger this rule. The color is a display estimate and does not assign a color to the inheritance sentinel in the format.
