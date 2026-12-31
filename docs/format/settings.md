# Document settings after the layer directory

[Format index](README.md) · [Independent checks](../../tools/settings_audit.py) · [Layer directory](surfaces.md#saved-camera-layers)

Run `python3 -B tools/settings_audit.py samples`. In all 31 modern documents the first byte after the selected layer-set field is the base S for this section. The audit follows a chain of counts and variable-length fields up to the second list of line-style keys. The total extent is 739,452 bytes. The text here can include personal and project data. The audit reports only aggregate counts. Strings below are u32 byte lengths followed by the specified bytes and one NUL.

## Dimensions and material references

At S+85 read five rows of 37 bytes on X17 or 40 bytes on X18. The four preceding bytes are 05 00 02 00 throughout, so the encoding of a different first row count is unverified. A gap of five bytes on X17 or six on X18 follows the rows.

At S+275 on X17 or S+291 on X18 a u32 gives the next count N. The following N rows are 82 bytes on X17 and 86 on X18. Each starts with four f64 values, often 4, 4, 16, 16. Another copy of the following common fields begins 32 bytes into each row. For the first five rows, use the beginning of each row instead.

| Relative byte | Field |
| ---: | --- |
| 0 | 16-byte identifier. A little-endian version 4 GUID or all zero |
| 16 | First f64 dimension candidate |
| 24 | Byte zero |
| 25 | Second f64 dimension candidate |
| 35 | u16 material reference |

All 247 material references resolve in the same document. The first doubles range from 1.5 to 21 and the second from 1 to 9.25. Examples include 9.25 × 1.5 and 5.5 × 5.5. Paint names include framing lumber and light steel. These observations support stock section sizes in inches. The specific assignments and the trailing parameters are unknown. The second table has 92 rows, 33 with a zero identifier.

## History and layer-set names

Skip three bytes after the last row. Read a u32 count followed by the following variable-length intervals.

1. Two u64 values in ascending order. Each next start is at or after the previous end in that document. All 7,328 pairs are consistent with Unix seconds. Start and end values range from 1,220,374,102 to 1,791,221,231. Their spacing and adjacent text suggest work history. Which user actions open and close intervals remains unverified.
2. Two strings. Four first strings and 251 second strings are nonempty. The latter include names. Empty strings still carry the extra NUL.
3. One byte of 0 or 1. The four set flags accompany the nonempty first strings.

Skip 48 bytes after the final interval. The next u32 counts pairs of u32 slot and string. The keys are 1 through 7 then 9 in 24 documents. The other seven begin with 2. Of 241 slots, 80 have empty names. Some populated names refer to camera, detail and reference-display layer sets. Names can differ from those present in the current layer directory. Do not use them as guaranteed foreign keys.

## Project fields

A u32 observed as 2 or 4 comes before the project fields. Its value is independent of the next X18 count.

* X17 contains 26 consecutive strings, 598 fields across 23 documents. Their contents suggest two contact records. The meanings of individual positions are unconfirmed.
* X18 contains a u32 group count and groups of a string name, a u32 property count and pairs of string key and string value. All eight documents contain Project, Designer and Client in that order. Designer and Client each have 13 properties. Project has 10 or 13. The 24 groups hold 294 pairs.

## Line-style dictionary

The project fields end immediately before bytes 01 00 00. Read a u32 count and that many styles.

1. At row start read a u16 style key, a 16-byte identifier, byte 1 and a u32 element count. Of 1,529 identifiers, 217 are all zero.
2. At each element read an f64 signed length, a string token, a string font name and four f64 parameters. With empty strings the stride is 50 bytes. There are 2,745 positive, 2,983 negative and 1,281 zero values. The 1,065 nonempty text runs each have a zero value and a nonempty font name. Another 216 zero values lack text. The roles of the four parameters, rotation convention and physical length units need verification.
3. A byte of 0 or 1 and two strings, short name and description, follow the final element.
4. After the last style, a second u32 count equals the first. Read that many u16 keys. This list is a permutation of the unique keys in every document. Order differs from definition order in 23 documents. Do not infer a key from row position.

The following six key and name associations recur in all 31 documents. Dash sequences support positive values for ink and negative values for gaps. A dot can be a short positive segment. The semantics of a zero-length element depend on further fields.

| Key | Name | Observed length sequence |
| ---: | --- | --- |
| 0 | Solid | 1 |
| 1 | Dash | 0.15, −0.075 |
| 2 | Dot | 0.075, −0.075 |
| 3 | Dash-Dot | 0.4, −0.1, 0.1, −0.1 |
| 4 | Dash-Dot-Dot | 0.4, −0.08, 0.01, −0.08, 0.01, −0.08 |
| 5 | Invisible | −1 |

These keys are local to the dictionary. A similar integer in a cached stroke is insufficient to establish a link. The remaining bytes between the key order and the next envelope or counted image are still under review.
