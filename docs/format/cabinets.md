# Cabinets and built-in fixtures

[Format index](README.md) · [Rust decoder](../../src/plan/symbols/cabinet.rs)

These notes cover placements of type **15** in the X17 and X18 samples. All offsets are decimal, relative to the named base. A cabinet is an assembly. Its envelope, front tree, countertop insert and hardware can all refer to different spaces.

## Envelope and finishes

Locate the [placement tuple](library.md#placement) inside the cabinet. Call its beginning P. Depth runs from the back toward the front along the placement line. Use the perpendicular axis for width, centered on the line. The top is the sum of the elevations at P+56 and P+68. The bottom is the top less the height at P+48. These values are in inches.

| Relative to P | X17 | X18 | Interpretation used by the viewer |
| --- | ---: | ---: | --- |
| u16 | 84 | 85 | Work surface material |
| u16 | 86 | 87 | Cabinet body material |
| u16 | 88 | 89 | Front material, falling back to the body on 0x8000 |

Resolve the material ID before looking up a bitmap. Cabinet finishes may share a single grain texture with distinct [blend flags and paints](library.md#materials-and-embedded-files). These slot roles are inferred. Per-panel overrides and the precise relationship between default and explicit styles are unresolved. Legacy cabinets use fallback colors.

## Custom countertops

A direct floor child **109** can supply a work surface across multiple cabinets or an open knee space. [The X18 reader](../../src/plan/symbols/worktop.rs) supports one rectangular loop with an explicit elevation. Read the u32 layer at record +42. Each observed straight edge repeats that ID followed by `ff ff 04 20` and the standard 40-byte line. In this subset the line origins are 90 bytes apart. Check the four endpoint joins within 0.01 inch, adjacent perpendiculars and opposite directions. The initial line offset varies.

Let T be the start of the **last line**, immediately after its four-byte marker. These offsets apply to the observed fixed property layout with count 20 and first key 1 at T+55 and T+59 and the zero-terminated `%automatic_description%` at T+351. Other layouts require separate validation.

| Relative to T | Encoding | Interpretation |
| --- | --- | --- |
| +396 | u16 | Surface material reference. 0x8000 can occur. |
| +398 | u8 | Observed 1, meaning unresolved |
| +399 | f64 | Thickness in inches |
| +407 | f64 | Top relative to the reference in inches |
| +415 | u32 | Require observed code 3 for this elevation calculation |
| +419 | f64 | Reference elevation in inches |

Add the two elevations and extrude downward by the thickness. The [sample review](../samples.md#custom-countertop-check) distinguishes the evidence for these fields from the reader limits. A complete surface replaces estimated caps for cases fully within its outline at the same height, allowing 0.02 inch for rounding. Skip overlapping tops, partial cabinet intersections and intersecting cases with a direct type 123 insert. This preserves estimated sink cutouts. Curves, inner rings, edge profiles, other reference codes and writing countertop changes are unsupported. This decoder does not change the byte ledger.

## Front layout

Scan bounded records from P. Look for **62** with byte 3 at +42, a nonzero root count at +43 and room for a node. Empty descriptors can precede the populated layout. Offsets here include the eight-byte record header. The first candidate node starts at +47. Children are stored in depth-first order. The root group is interpreted as rows from the top down.

| Relative to node N | Type | Meaning or recognition rule |
| --- | --- | --- |
| 0 | u8 | 1 in recognized nodes |
| 22 | u8 | 0xfe marker |
| 23 | u32 | Section kind, accepted range 1 through 32 |
| 27 | u32 | Dimension in sixteenths of an inch along the parent split axis |
| 40 | record | A kind 15 node may contain a placement of type 123 here |
| 41 | u32 | Child count for kinds 19 and 20 only |
| 45 | bytes | First child for a group, otherwise a variable tail may follow |

A leaf has no known universal stride. After consuming at least 45 bytes, or the entire nested appliance, scan forward for the next validated node **within this descriptor**. Track pending nodes, starting at the root count. Consume one per node and add its child count. Stop at zero. The reader rejects incomplete trees, counts above 64, more than 256 total nodes, recursion beyond eight levels and sizes above 8000 ticks except the sentinel 0x7fffffff. The sentinel is estimated as a 3/4 inch frame member. A failed layout falls back to one plain front.

| Node kind | Inferred rendering |
| --- | --- |
| 1 | Open bay |
| 2 | Plain face or filler |
| 4, 5 | Blank drawer face and working drawer respectively |
| 8, 9, 10 | Single doors, with opposite pull edges for 8 and 9 |
| 11 | Paired doors meeting at the center |
| 12, 14 | Frame or spacing, without a separate face |
| 15 | Integrated appliance, if the nested symbol resolves |
| 18 | Paneled face estimate |
| 19, 20 | Row and column groups respectively |

The renderer normalizes sibling sizes to the available span after deductions. For example, two rows sized 96 and 288 ticks divide a 24 inch field into 6 and 18 inches. A kind 20 group in the second row with children of 160 and 320 ticks gives 10 and 20 inch doors in a 30 inch opening. The synthetic test `drawer_over_unequal_doors` checks both axes.

## Reconstruction choices

* Case depth, front thickness, pulls, stile widths, top overhang and toe recess profiles are estimates. A floor-standing case in the counter height range gets a 1.5 inch top. A very short false drawer between two rails can indicate a suspended apron with knee space below it.
* A kind 15 appliance uses the face cell center and head height. Any placement **123** directly under the cabinet, outside the front tree, is considered separately as a possible countertop fixture. The renderer checks its dimensions, centers a matching library symbol and cuts a rectangular hole only when the symbol resolves. Actual bowl outlines and offsets can differ.
* Each such nested placement has its own footprint. A material batch can contain both a top-level **123** and one or more built-ins. For 2D projection the reader tracks each placement’s vertex range within the batch, including after texture sorting. These ranges are derived during import. They are independent of saved design part numbers and are not fields in the plan.
* The current slab-style test looks for library descriptions containing `Slab Drawer` or `Slab Door`. Other designs may use estimated recessed panels. Generated pulls and dark reveals share a display batch. Their shapes do not identify a particular manufacturer.
