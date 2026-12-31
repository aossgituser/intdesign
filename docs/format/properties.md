# Object properties and room identifiers

[Format index](README.md) · [Property audit](../../tools/property_audit.py) · [Room reader](../../src/plan/rooms.rs)

## Counted properties

The following four arrays occur together in the modern streams. Read one u32 count before each array, then for every entry a u32 key followed immediately by its value. Check the entire sequence of keys, including the last two arrays. Searching for the first count and key alone has false positives. All offsets are unaligned.

| Value encoding | X17 keys in order | X18 keys in order |
| --- | --- | --- |
| Four bytes per value | 1–6, 11–14, 21, 24–26 | 1–6, 11–14, 21, 24–26, 29–34 |
| One byte, 0 or 1 | 8, 15–20, 22, 23, 27, 28 | 8, 16–20, 22, 23, 27, 28, 35 |
| Counted list of names and flags | 0, 7, 10 | 0, 7, 10 |
| Counted list of identifiers | 9 | 9 |

The first two arrays have counts 14 and 11 on X17, 20 and 11 on X18. Key 15 is absent from the X18 sequence. In the third array each value starts with a u32 count. Each member is a u32 length, that many name bytes, NUL and one additional byte, 0 or 1. Names are nonempty and strictly increasing by raw bytes within each list. In the last array the value starts with a u32 count followed by that many 16-byte keys in strictly increasing byte order. Preserve byte order when looking up identifiers. With empty lists the four arrays occupy 215 bytes on X17 and 263 bytes on X18.

Running `python3 -B tools/property_audit.py samples` located 66,593 X17 and 32,026 X18 sequences in 31 modern documents. Together they occupy 23,632,937 bytes. The ledger counts the structure of the arrays, including keys, counted names and identifiers, separately from 7,419,653 bytes of unassigned values and flags. These measurements refer to the full bounded sequences, including occurrences in nested objects. The signature by itself does not identify an owning object.

| Key | Entries | Flag set | Evidence |
| ---: | ---: | ---: | --- |
| 0 | 1,276 | 36 | Names include Garage, Pool and Terrain |
| 7 | 10,135 | 302 | Includes note categories such as Bath Note and Electrical Note |
| 10 | 32,145 | 1,721 | Includes wall types such as Interior-4, Room Divider and Glass Wall |
| 9 | 1,535 | — | 1,098 exact matches to a room type in the same document, 42 all-zero values and 395 other references |

The lists are consistent with category choices or filters. Neither selection polarity nor the effect of the four-byte values is established. In particular, a key 9 list can have multiple members and cannot substitute for the single type reference on a placed room.

## Type 23

All offsets begin at the envelope marker unless a different base is specified. This layout covers 1,046 document-scope definitions and 546 floor-scope rooms in X17 and X18. The older revision remains unverified.

1. In a definition, the property presence byte is at +40. In a placed room read a u32 count N at +35. The presence byte is at +40 + 21N. The observed counts are zero in 350 placements, one in 194, two in one and three in one. The 21-byte elements remain under review.
2. A presence byte of 1 introduces the four arrays above immediately after the byte. A zero omits them entirely. The arrays appear in 522 definitions and 371 placements. Continue at the first byte after the arrays or directly after the zero marker.
3. Check the next nine bytes for 01 followed by eight zeros. Read a u32 byte count, that many name bytes and a NUL. Empty overrides occur on placements. Next comes a byte of 0 or 1 of unresolved meaning, then a 16-byte identifier at G. A definition supplies the dictionary entry for its name at this point. Each definition identifier is unique within its document.
4. For a placement, G identifies a different field. Read the type presence byte at G+17. If it is 1, G+18 holds a 16-byte reference to a definition. All 461 such references resolve by byte equality. With 0, the reference is absent, as in 85 placements. Do not treat a nearby 16-byte sequence as an implicit reference.
5. Room statistics begin at R = G+34 with no type link or G+50 with the link. Read four consecutive f64 values giving width, depth, center X and center Y in inches. These drive the [viewer’s room and finish approximations](surfaces.md#rooms-and-finish-assignment).

For an independent check, the old search for a pair of 8 or 128 values agreed with R+67 in all 541 rooms in which the pair occurred. Four other rooms have (8,2) there and one has (32,32). A fixed-value search misses all five. The explicit type key, when present, is at R−32. The stored label can be a custom name, Default or empty. The last two cases allow lookup by the type key. Filter the Living Area summary separately. Repeated labels and auxiliary spaces can appear in the resulting navigation list.
