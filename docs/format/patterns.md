# Material hatch patterns

[Format index](README.md) · [Material fields](library.md#materials-and-embedded-files) · [Independent checks](../../tools/pattern_audit.py)

In the 9,602 modern material records with a **306** table, set R to the first byte **after** that nested envelope. Remain inside the containing **57**. At R+49 read a string (u32 byte count, bytes, zero). Read a u32 selector and another string. The labels sometimes contain pattern names. Let T be the byte immediately after the second terminator. The following interpretation applies only to the observed selector 11 or 12 and prefix `01 00 00 ff ff` at T. The other forms, including a diamond fill with a different prefix, require separate interpretation.

## Source columns

N is a u16 at T+6. Start at T+370. For each of the following **nine columns**, read a u32 count equal to N then the indicated scalar repeated N times. The arrays are consecutive, with no alignment. The units for distances are local to the pattern. Some patterns are within a unit square, others appear scaled in drawing units.

| Index | Type | Evidence for meaning |
| ---: | --- | --- |
| 0 | f64 | Angle in radians, independently reproduced by the stored directions |
| 1 | f64 | Repeat length. Matches column 2 plus column 3 within 0.00001 |
| 2 | f64 | Drawn length for mode 1 |
| 3 | f64 | Gap candidate, the remainder of the repeat length |
| 4 | f64 | Signed pitch candidate. Its absolute value matches the last field of a mode 0 row |
| 5 | u16 | Mode 1 for segments or 0 for a line family |
| 6, 7 | f64 each | Local X and Y |
| 8 | f64 | Offset candidate. Matches the third field of the mode 0 row |

After column 8 read a u32 count J. With byte T+369 equal to 0, J equals N. With byte 1, J is zero. Skip 82 × J bytes. The count and total extent are verified. How to subdivide the 2,996,690 bytes in these optional regions is unknown.

## Second representation

Read a byte equal to 1 and a u32 group count. For each group skip four f64-sized fields (possible tile transform or limits), then read a u32 count of **40-byte lines**. Each line has five f64 values for X, Y, unit direction X and Y, and drawn length. For mode 1 these correspond to columns 6, 7, cosine of column 0, sine of column 0 and column 2. Groups can be empty. More than one group can be present.

After the last group read a u32 zero and a u32 line family count. Each family occupies 48 bytes as six f64 values. The first three correspond to columns 6, 7, 8. The fourth is unresolved. The last two match column 0 and the magnitude of column 4. Read this section even when there are no groups. Other material fields follow the last family.

## Verification

Run `python3 -B tools/pattern_audit.py samples`. The 258 recognized blocks occupy 41,807,550 bytes starting at their respective R positions and ending after the families. The nine columns account for 380,226 rows. The second representation contains 255 groups with 339,161 segments and 217 families in total. Compare the two representations as multisets rounded to five decimal places, preserving duplicates and allowing reordered lines.

* All tested values agree for 253 blocks containing 339,271 source rows, including all families. Every source row in all 258 satisfies the repeat equation.
* In five X17 blocks there are 8,191 source rows but only 21 or 22 stored segments. These mismatches reproduce across runs. Neither representation has been established as authoritative in those cases. Never expand a second array to N without checking its own length.

Agreement verifies a geometric relationship inside the files. It does not identify the edit history, which drawing scale is applied, whether a particular sheet displays the hatch or how it interacts with a bitmap. The 3D viewer uses the separate material maps for surface textures.
