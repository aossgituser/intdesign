# Framing members and attached objects

[Format index](README.md) · [Independent checks](../../tools/framing_audit.py) · [Solids](surfaces.md#counted-solids-and-shape-references)

Run `python3 -B tools/framing_audit.py samples`. Across the 19 modern plans, **6,196** type **68** envelopes occur directly on a floor and **28,359** are children of type **79**. The names include wall framing, joists, headers, deck planking, roof ridges and rafters. This is evidence for a framing member representation. The viewer does not yet place these members. The parent transform for grouped geometry, cut planes, profile orientation and visibility still need verification.

## Identifiers and metadata

In all 34,555 records the u32 at +42 resolves to a [layer entry](surfaces.md#saved-camera-layers) by raw key. Some layers are defaults. A resolved layer alone does not identify a member's function.

Find the first counted, NUL-terminated key `description` inside the member before the trailer. The u32 immediately before its length is the number of key/value pairs. Read that many pairs, each consisting of two such strings. The first value may be a macro expression. Do not execute it. In 72 cases a second pair has key `manufacturer`. After the last value, a zero u32 precedes a counted NUL-terminated style name. Call the first byte after its terminator F. At F is a byte of 0 or 1. The 16 bytes at F+1 form a key. Across 31,067 distinct document-local keys, repeated keys always have the same name. The reverse lookup is ambiguous.

## Member axis

The trailer contains a single sequence of u16 5, u16 4, f64 20, u16 3, u16 8, f64 5. Its meaning is unknown. Read the byte immediately after these 24 bytes. With 1, skip another 111 bytes on X17 or 187 on X18. With 0, skip none. This extension occurs on 16,517 members.

Next read the attached-object collection below and a byte of 0 or 1. The resulting offset A agrees exactly with the envelope end minus 119 bytes on X17 or 124 on X18 in every member. This provides a second way to verify the collection boundary.

| Offset from A | Encoding | Interpretation |
| ---: | --- | --- |
| 0 | f64 × 2 | Origin in the member's drawing plane |
| 16 | f64 × 2 | Direction, length within 1e−9 of one |
| 32 | f64 | Positive axis length |
| 40 | f64 | Positive width candidate, exactly 1.5 inches in 25,918 cases |
| 48 | 71 or 76 bytes | Remaining values and flags, partly zero |

A common width among labeled wall studs, joists and rafters supports the width interpretation. Coordinates inside **79** can be local to an assembly. Applying all axes directly in plan XY would be unsafe.

### Depth and end values under review

Let S be the start of the 24-byte sequence. These alignments identify three consecutive doubles in 33,751 records. The table gives the start of the triple. Keep the remaining 804 prefixes unresolved.

| Revision | S−F | Offset |
| --- | --- | --- |
| X17 | 235 or 461 | F+116 |
| X17 | 294 | S−119 |
| X18 | 237 or 539 | F+118 |
| X18 | 301 | S−119 |

The first double behaves like section depth. Values include 3.5, 5.5 and 9.25 inches. The next two could represent heights at the two ends. For the 1,498 records where the difference exceeds 0.000001 inch, divide its absolute value by axis length. Compare with the absolute value of the [roof slope](architecture.md) projected along the member. Given directions (dx,dy) and (rx,ry) for the member and roof baseline, use `abs((dx × ry − dy × rx) × tan(pitch))`. In 866 cases a baseline in the plan agrees within 0.000001. This test does not establish ownership by a specific roof or explain the remaining cases. The ledger keeps all three doubles in partial ranges.

## Attached-object collection

The same grammar occurs at [E+11 in type 281](surfaces.md#counted-solids-and-shape-references). The collection comprises the following fields.

1. A u32 count N. Repeat N times a byte 1, an eight-byte little-endian handle and a complete **376** envelope. Handles increase strictly inside each collection.
2. A second u32 count equal to N. Read N rows of 27 bytes on X17 or 42 bytes on X18. A row starts with a u32 key. The rest is byte 1, zero bytes filling the interior, then byte 1. Row keys increase within the list. In one-row member lists they are 0 or 5. Five-row member lists have keys 1 through 5. These are separate from the handles.
3. The next byte belongs to the parent. Only the framing case uses the axis rule above.

Of the members, 28,512 have zero children, 5,790 have one and 253 have five, totaling 7,055 children. All 3,659 solids satisfy the count and row checks with 1,406 children in total. The two counts and row keys have structural evidence. The function of the nested records, the relation of a row to a particular child and the effect of the invariant bytes remain unresolved.
