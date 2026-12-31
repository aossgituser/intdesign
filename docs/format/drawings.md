# CAD definitions and variable chord records

[Format index](README.md) · [Independent CAD checks](../../tools/cad_audit.py) · [Window paths](windows.md#custom-grille-paths)

## Definition envelope

Type **97** at outer document scope appears to define reusable CAD blocks. In 20 plans and 13 layouts the scanner found 3,878 such records occupying 92,189,727 bytes, all in modern documents. Treat identifiers, descriptive strings and coordinates as local data. Do not look up external resources named by a block.

1. At record +8 read a u16 matching the low word of the document revision. At +10 read two fields, each a u32 length, that many bytes and a terminator. The first can carry attribution. The second contains the block name.
2. A variable prefix follows the name. Find the first bounded child after these fields. The four bytes immediately before its tag are a u32 group count. Walk that many consecutive children by their own envelope lengths. If another group follows, it has its own u32 count directly after the last child. The group interpretation accounts for all intervening bytes in 3,868 single-group and 10 two-group records. A zero count or gap inside a group is unverified.
3. The byte at the end of the last group was 0 with 49 bytes remaining or 1 with 53 bytes remaining, counting that byte. In the latter case skip four additional bytes of unknown meaning. Read six f64 values from the last 48 bytes. The first two vary and are possible insertion offsets. The next two were 0 and 1. The last two are height then width. The first two fields are **not** required for centering the drawing.
4. In 1,912 of 1,916 straight-only definitions the last two dimensions match the extents of the endpoints within 0.01 drawing units. The same number have a minimum Y of zero and X bounds centered on zero at that tolerance. Four exceptions prevent assuming these are universal geometric constraints. Mixed blocks can also include labels, nested drawings and fills.

### Identifiers and sequence numbers

After the second label skip 18 bytes, observed zero. Read a u32 category count followed by that many counted NUL-terminated strings. Of 3,878 blocks, 68 have one to six categories. The next u32 was zero throughout. Skip it and read a 16-byte identifier at D. The first group count starts at D+214 for X17. X18 has 1,059 occurrences at D+290 and ten at D+286. The cause of the short form is unknown. Locate and check the groups before assuming an offset.

For child types 25, 31, 33, 34, 35, 40, 41, 48, 49, 75, 109, 252, 263, 289 and 320, read the identifier at child +8. At child +30 a u32 matches the zero-based index in its group for all 217,996 tested children. Include every child in the running index, restarting at each group. Type 24 has an identifier but differs at +30. The 49 values there are consistent with signed −1, −55 and −2. Types 27 and 67 have different prefixes.

For each inline line or arc in a polyline, measure from the u16 type. The identifier starts at +2. The u32 at +24 equals the zero-based edge number within its own contour, including arcs and extended edges. These two fields are at −42 and −20 relative to the chord. All 415,130 edges agree. This gives an independent alignment check beyond testing endpoints.

Across the block, child, inner contour and edge fields above, 638,068 16-byte values have the variant and version bits of a version 4 UUID under at least one of the two common byte orders. None repeat within a document. Compare the original bytes. The observed field order alone does not prove cross-document identity or which objects survive a resave.

## Line, arc and ellipse records

Use the [chord table](windows.md#custom-grille-paths) for **31** and **40**. The origin, direction and length occupy the first 40 bytes of the chord tuple. At **chord +45** read the extension byte. With zero, no extra bytes intervene. With one, skip an extra 292 bytes in X17 or 298 bytes in X18 **after** chord +45. The interpretation of this extension is unresolved. The circular metadata of an arc starts immediately after the extension.

| Encoding | Chord offset | Plain total | Extended X17 | Extended X18 |
| --- | ---: | ---: | ---: | ---: |
| Standalone **31** | 50 | 96 | 388 | 394 |
| Standalone **40** | 50 | 148 | 440 | 446 |
| Inline **31** | 44 | 90 | 382 | 388 |
| Inline **40** | 44 | 142 | 434 | 440 |

Lengths include the type and any envelope. Use the actual standalone length and flag together. Inline edges have no separate size. The 397 extended records include both lines and arcs. All 11,197 sampled arcs have endpoints agreeing with the circle equations within 0.02 units when the extension is honored. Seven have equal angles within 0.000001 radians and vanishingly short chords. The viewer leaves these ambiguous sweeps out. The available data does not distinguish a full circle from a degenerate stroke in this case. In the full set of 570,054 chords, 20,044 lengths are at most 0.001. The renderer's minimum useful length is a display threshold.

For **35**, 1,731 records end in the two-axis tuple described in the window notes. The nine definitions containing only one such primitive are circles. Advancing half the first diameter from the stored endpoint in the stored direction gives the center (0, height/2) within 0.01 in each. This supports the axis origin convention. Rotation of a noncircular ellipse still needs independent examples.

## Polyline children

In **48** children of **97**, start at record +272 for X17 or +627 for X18. Read the u32 edge count four bytes before this position. In two X17 cases an extra 26 bytes precede the edge list. The audit recognizes the bytes `f0 3f 00 ff ff ff ff 03` at +273 and tests the adjusted count and full edge sequence. This discriminator is a candidate, not a universal header.

Each inline edge starts with its u16 type. Use the sizes above, validate every edge and require consecutive endpoints within 0.01. Do not force closure. The scanner found 58,240 nonempty sequences, 18,789 of which return to the initial point. One additional child has a zero count.

### Linked contours and trailers

Let Q follow the last inline edge, or the edge count when it is zero. Read a byte at Q (0 or 1, purpose unresolved) and a continuation byte at Q+1.

* With 1 at Q+1, expect u16 type 48 at Q+2. There is no marker or length. Read a 16-byte identifier at Q+4. The u32 at Q+26 is 0xffffffff throughout. Measure from Q−4 when reusing the standalone edge offsets, because the inline header is six bytes shorter. The normal first edge therefore starts at Q+268 in X17 or Q+623 in X18. Read its count four bytes earlier. Parse this contour and repeat with a **new Q** immediately following its edges.
* With 0 at Q+1, the entire sequence of edges ends. Beginning at Q+2 read **one trailer for each contour including the outer one**. Check the end of the final trailer against the original type 48 envelope. Walking the chain iteratively avoids recursive calls on long lists.

At each trailer, skip six unresolved bytes, then read a property presence byte. With 1 consume the four [property arrays](properties.md) before proceeding. With 0 there is no table. The next nine bytes are 01 and eight zeros. Read a u32 pair count (one throughout), a counted NUL-terminated key and a value in the same encoding, then a u32 observed zero. Every observed pair has key `description` and value `%automatic_description%`. Treat this expression as inert text. Of 59,256 trailers, 39,296 include the property arrays. The association of each trailer with an individual contour is still provisional.

The 35 compound drawings include 21 with one additional contour and 14 with 71 additional contours. These 1,015 inner contours add 8,036 edges including 18 arcs. All inner and corresponding outer paths close within 0.01. Each inner contour has a smaller absolute area and the opposite winding from its outer path. To reproduce this check use twice the signed polygon area from the edge starts, adding r²(θ − sin θ) for each arc of radius r and signed sweep θ. Two inner paths made from paired arcs would have zero area if tested using only their chords.

As a separate check, sample arcs with angular steps no larger than half a degree. Cast a horizontal ray from each inner edge start and added arc sample, counting crossings of the sampled outer path. All 9,812 samples are inside by the odd crossing rule. This supports treating the inner paths as cutouts. Finite sampling cannot rule out every edge intersection, and the actual fill rule needs visual confirmation.

### Comparison with 3D surfaces

Run `python3 -B tools/mesh_audit.py samples` with NumPy installed. The [mesh check](../../tools/mesh_audit.py) independently extracts the top surfaces of candidate type 116 definitions. This comparison uses geometry only. It first requires agreement of the XY extents with the block width and height within 0.01. Translate native mesh XY by subtracting the midpoint of X and the minimum Y. Within each part keep triangles with all three vertices within 0.000001 of the highest Z of the mesh. Count unordered sides rounded to five decimal places and remove sides shared by two triangles. Reject a part if a side appears more than twice. Compare the **entire** multiset of exposed sides to all outer and inner straight edges combined.

Of 32 compound paths in plans, 14 have arcs and are excluded from this particular comparison. Of the other 18, 13 match exactly, including 923 inner contours and 7,436 boundary segments in total. These are strip drain examples with 71 openings each. The top triangles leave those openings clear. Five paths have multiple matching definitions. Equality of the boundary geometry cannot establish a unique symbol link. Five straight examples lack an exact match. A top face need not depict every line in a plan view. Three additional compound paths occur only in layouts.

Run `python3 -B tools/cad_audit.py samples` to reproduce the checks. The [window reader](../../src/plan/windows/drawing.rs) uses the extended edge rule inside custom drawings and molding sections. The sampled window grille blocks themselves contain simple lines. Synthetic mixed and extended fixtures test the transfer from CAD definitions.
