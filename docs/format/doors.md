# Door assemblies

[Format index](README.md) · [Opening tuple](architecture.md#wall-openings) · [Door decoder](../../src/plan/doors.rs) · [Panel placement](../../src/plan/symbols.rs)

The same tag **9** occurs at different scopes. Top-level records describe defaults. Only records inside a floor's walls are candidates for geometry. Apply the wall opening tuple O first. A cut in the wall does not necessarily contain a door leaf. All integer and floating-point fields below are little-endian. Offsets include any intervening unaligned fields.

## X17 and X18 style block

Variable-length trim and casing fields separate O from the style. Let B denote the operation field. The Rust reader limits its search to 16 KiB per record to allow for long headers. Within that search window, look for the first byte of a candidate mode (1, 2 or 3), subtract 37 and validate the following fields together. In particular require plausible thickness, operation, rail dimensions, row count and a complete optional descriptor. The scanner does not require an English door name.

| Offset from B | Type | Interpretation and checks |
| ---: | --- | --- |
| −36 | f64 | Leaf thickness in inches, accepted from 0.125 to 8. Common values include 0.375, 0.5, 1.375 and 1.75. |
| 0 | u32 | Operation code, see below |
| 4 | u32 | Design. Observed associations include 1 slab, 2 library panel, 10 framed glass, 14 frameless glass and 0x7ffe inherited. The scanner allows 0 through 16 and the inheritance value. |
| 8 | u16 | Unresolved options |
| 10, 12, 14 | 3 × u16 | Inferred inside, outside and hardware paint IDs. 0x8000 requests a fallback. |
| 16 | u8 | Usually 1. A 0 with operation 6 and design 10 occurs on solid garage doors with inset windows. |
| 17, 19, 21, 23 | 4 × u16 | Suspected frame dimensions. Common values 32 and 64. Require 1 to 512, allowing up to 8192 for the first field. |
| 25–28 | 4 bytes | Unresolved light and frame options. For +26 equal to 1 and +27 at most 1, the viewer tries horizontal divisions from +29. |
| 29 | u32 | Candidate light count. The simple single-column layout uses 1 to 16 lights. More complex grids remain unresolved. |
| 33 | u32 | Garage section count, 1 to 32. Other operations commonly retain an unused value of 4. |
| 37 | u32 | Leaf mode. 1 forces a single hinged leaf, 2 appears automatic, 3 carries explicit sliding stacks. |
| 41, 45 | 2 × u32 | Stack counts in mode 3. Accept a combined count of 1 to 16. Fields may have other meanings in mode 2. |
| 49 | u8 | Panel descriptor present, 0 or 1 |
| 50 | record if present | Require type 114, a size at +54 of at least 8 and an end at B + 54 + size within the type 9 record. |

The viewer chooses defaults of the same operation, preferring matching leaf thickness within 0.01 inches and then matching presence of a panel. It fills inherited paint and design fields and uses a matching default library panel if needed. This is an inference about the association between placed records and defaults. An explicit panel descriptor takes priority. Restrict the panel search to that child so later hardware descriptors cannot substitute for the leaf.

### Operation and geometry

| Code | Observed use | Current reconstruction |
| ---: | --- | --- |
| 0 | Open passage, cased opening or clearance cut | Leave the opening empty even if it contains a default panel. Omit trim on cuts below 48 inches high. |
| 3 | Bypass or sliding | Sum mode 3 stack counts. Otherwise estimate two leaves. Offset alternate panels onto separate tracks. |
| 4 | Pocket | Closed leaves within the wall |
| 5 | Bifold | Estimate two or four closed panels using width and stack hints |
| 6 | Overhead or garage | One assembly across the span. Repeat its panel vertically by the section count. |
| 7 | Hinged or pivot | Respect forced single mode. Estimate a pair above 48 inches in automatic mode. |
| 8 | Sidelight | One fixed light without a handle |
| 9 | Surface sliding or barn | Offset from the wall face with an estimated overhead track |
| 10 | Thin glass door | Frameless glazing and pull. This interpretation comes from thicknesses and the default design. |

For matched [library meshes](library.md#mesh-definition-and-instance-matching), the original local X follows the opening, Y spans the saved thickness and Z maps to one leaf or section. Require original width at least 10 inches. Allow original heights down to 10 inches for repeated sections and 45 inches for full leaves. A one-section garage mesh can already contain raised panels and glazing. Repeating the full-height assembly would duplicate its windows.

A foundation may repeat a garage or pedestrian opening at a similar elevation, slightly wider than the opening above. Keep the wall cut. Interpolate the wall profiles at the center of the opening. With a nondegenerate vertical envelope, emit the garage assembly only if that envelope includes the door midpoint. For example, in Modern Bungalow a foundation opening reaches 80 inches while its wall ends at 0. The adjacent level supplies the operable leaf. The desktop viewer filters the clearance panel from drawing and interaction after identifying its material ranges, preserving the original part sequence used to validate saved designs. This is a geometric heuristic and could miss a door split across multiple short walls.

Panel sizes, operation and paint are independent. A garage mesh can use a named frosted material even when the slot says only “Panels”. For procedural garage glazing with inset windows the viewer estimates a band of three-pane banks in the second section from the top. It estimates handle locations, handing, tracks, arch profiles and rail sizes. The source view displays doors closed. Exact panel stretching and the full option bitfields remain unresolved.

### Handle descriptors and mounting

In nine cached X17 and X18 plans, all 269 decoded modern styles (including defaults) have the following block. Set H to B+50 when the optional panel flag is zero, otherwise to the end of the panel descriptor. All reads must stay within the parent type 9 record.

| Location | Layout | Interpretation |
| --- | --- | --- |
| H | u32 | Count 7 |
| H+4 | 7 × (u32, u16) | Ordinal 0 through 6 in sequence and a hardware option code. 0x7ffe inherits the matching default. |
| H+46 | 7 variable entries | One byte each. Zero means absent. One is followed by a complete type 114 descriptor including its tag and size. Advance by 4 + size after the flag, even for unused slots. |
| Immediately after the seventh entry | 2 × u16 | Probable backset and handle centre above the leaf bottom, in sixteenths of an inch. Each may independently be 0x7ffe. |

Slots 0 and 1 correspond to the two handle faces. The viewer places them on the negative and positive wall normals respectively. This face orientation and the hinge side remain estimates. A placed descriptor takes precedence even with an inherited option code. Code 6 commonly has a library descriptor. The meanings of the other codes are provisional. The reader skips later descriptors, including observed hinges in slot 4 and sliding track components in slots 5 and 6. A malformed table leaves the door panel intact.

Use the type 114 mesh key and matching native dimensions to resolve type 116. Keep the inch dimensions, place the largest local Y at the face and project negative Y outwards. Rotate the opposite side 180 degrees about Z. Centre the width and retain the Z origin of a lockset that straddles zero. Centre pulls authored from an end. The following slot material IDs can identify multiple paints on one handle. A positive ID selects the part finish. For inherited hardware use the door paint at B+14, then the project hardware colour at P+12.

Observed backsets include 32, 36, 40 and 48, and heights include 576, 592, 608 and 672. For example, the Modern Bungalow interior default gives 2¼ inches and 36 inches. Its Classic Knob 5 has 1,040 and 656 triangles, projects 2¾ inches and uses −6 on both parts. The project resolves this to paint 312, Black Metal - Brushed. The measurements are inferred from these records and have not been confirmed by controlled authoring changes.

When a symbol cannot be resolved, the viewer approximates knobs, levers (candidate code 3), pull bars and finger cups. Absent measurements fall back to 2½ and 36 inches. A low-detail proxy limits unusually large repeated placements. The saved-design fingerprint still uses the previous proxy count and bounds. This keeps older .pvproj files compatible without changing the original source check.

### Walkthrough interpretation

The importer records the wall owner, each leaf’s bottom edge in model metres and the assembly height for operable doors. It tracks vertex ranges through batching for procedural solids, library panels, glass and hardware. This keeps a moving door separate from other doors, blinds and fixed glazing that share the same wall and material. These ranges are derived in memory. They have no file offsets and do not change saved design indices.

In Walk mode, 0 remains a passage and 8 stays fixed. Operations 7 and 10 pivot about the edge opposite the estimated handle. Paired leaves pivot at the outside jambs. Operation 3 stacks panels along their tracks, 4 and 9 translate along the wall, 5 folds in pairs and 6 pivots the assembled panel at the head. Overhead sections do not follow individual curved tracks. The approach side determines which way a swinging door opens. These simulated poses and opening times are viewer choices. The reader does not claim to recover the original hinge settings or an authored open angle.

## Project palette and signed material references

In the 19 modern sample plans, a material table precedes the first top-level door default. Within the first 128 KiB, search before the first type 9 tag for the six bytes `23 00 ff ff ff ff`. Call the start P. Require at least 74 bytes there and 0xffff at P+58, P+60 and P+66. The meaning of the leading 0x23 is uncertain.

Read the type 114 slot values as signed 32-bit integers. Positive material IDs are direct. For these four negative references the corresponding project paint is a u16 at P + 2 × the magnitude of the reference. Reject values at or above 0x8000.

| Reference | Offset | Observed association |
| ---: | ---: | --- |
| −5 | 10 | Door exterior or frame finish |
| −6 | 12 | Door hardware finish |
| −22 | 44 | Glazing |
| −36 | 72 | Interior door finish |

The same signed value can occur on both faces. Do not select the project paint by the slot name alone. Without a palette, −5 and −36 fall back to the outside and inside paints. The viewer separates glass from opaque panel parts. It recognizes −22 and the word “glass” in the material name before the paint ID in type 57. Frosted, milk and textured glass receive higher display opacity. These are display settings, not decoded optical properties. Other negative IDs are unresolved.

## Legacy layout

The older sample has a shorter block. Find `fe 7f` and call the byte immediately after it L. Validate all fields before use.

| Offset from L | Type | Observed interpretation |
| ---: | --- | --- |
| −12 | u8 | Thickness in sixteenths of an inch, typically 22 or 28 |
| 0 | u16 | Operation, same recognized values as above |
| 2 | f64 | Candidate swing angle, 0 to 180 degrees |
| 10 | u16 | Design or 0x7ffe |
| 14, 16, 18 | 3 × u16 | Inside, outside and hardware paint candidates |
| 20, 22 | 2 × u16 | Frame dimension candidates, accepted ranges 1 to 512 and 1 to 2048 |
| 31 | u8 | Descriptor presence, 0 or 1 |

An older type 114 can contain a model name without the modern mesh signature. The reader uses the operation and approximate procedural geometry. A garage description triggers estimated sections and top lights. For missing or unrecognized blocks, the viewer retains a description and opening-size fallback.

## Interior trim estimate

On modern single-finish partitions with tall passages or common door styles (operations 0, 4, 5 and 7), the viewer estimates three-inch jamb casings and a 3½-inch header. Close jambs share the gap. The modeled casing returns up to ⅛ inch into the jambs and header to keep the wall cap from showing through the trim. This offset affects display only. It adds four-inch baseboards on the same partition when the thresholds agree, stopping at other low openings. It uses the majority opaque paint among matching-sided nonsectional door panel parts on the level when repeated, otherwise a neutral finish. These dimensions and color choices are rendering approximations. The actual molding profile, room-specific finish and trim on adjoining partitions remain unresolved.

For a short blank partition next to a door casing, the viewer can continue an existing baseboard along the side facing the door and around the free end. This estimate requires a single matching base, a common floor height, a full wall profile and clearance from other walls. It does not infer trim on the far side.

At a T junction a thicker partition can project through the baseboard. The viewer estimates a short return over the exposed end when the perpendicular wall has no openings, its end covers the base height and the entire projection fits within an uninterrupted trim span. The return belongs to the wall carrying the baseboard. The original profiles and opening sections are unchanged.
