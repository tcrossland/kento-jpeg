//! A block of 64 coefficients to its 64 samples: libjpeg-turbo's accurate integer inverse DCT.
//!
//! This is `jpeg_idct_islow` of libjpeg-turbo 3.2.2's `src/jidctint.c`, in Rust: the same constants, the same two
//! passes, columns and then rows, and the same rounding after each. Where a value leaves the range in which
//! libjpeg-turbo's C and vector transforms agree, it returns a `Fault` in place of samples. docs/architecture.md
//! says where those ranges come from. Each value is checked where it is made, with no loop of its own: a
//! dequantised coefficient where it is dequantised, which for a sequential file is in `scan` and for a progressive
//! one as `stored` copies the block's corner for the transform, and a result of the first pass, or a sample, where
//! the pass writes it.
//!
//! The first pass transforms the block's columns together, one step for all of them before the next, with a
//! row of the block one to a row of the array: a compiler can put a row in a vector register that way. The second
//! takes the rows one at a time. Neither transforms more than the corner of the block that holds coefficients:
//! the rest are 0, and leaving a 0 out of a sum or a product changes nothing, as with libjpeg-turbo's shortcut
//! for a column of zero AC coefficients.

use crate::error::Fault;

/// The bits after the binary point in the constants.
const CONST_BITS: u32 = 13;
/// The bits after the binary point in what the first pass gives.
const PASS1_BITS: u32 = 2;

// The constants, each times 2^CONST_BITS and rounded.
const FIX_0_298631336: i32 = 2446;
const FIX_0_390180644: i32 = 3196;
const FIX_0_541196100: i32 = 4433;
const FIX_0_765366865: i32 = 6270;
const FIX_0_899976223: i32 = 7373;
const FIX_1_175875602: i32 = 9633;
const FIX_1_501321110: i32 = 12299;
const FIX_1_847759065: i32 = 15137;
const FIX_1_961570560: i32 = 16069;
const FIX_2_053119869: i32 = 16819;
const FIX_2_562915447: i32 = 20995;
const FIX_3_072711026: i32 = 25172;

/// The most a dequantised coefficient or a result of the first pass may be, either side of 0. It is also what
/// keeps every sum here inside 32 bits.
const MOST: i32 = 16_383;

/// Eight lines of eight values: value `k` of line `n` is at `[k][n]`.
type Lines = [[i32; 8]; 8];

/// How far a value is above `-MOST`, as a number without a sign: a value below `-MOST` wraps to a large one. The
/// furthest of a set of values is in range, from `-MOST` to `MOST`, if `in_range` says so.
#[inline(always)]
pub(crate) fn reach(value: i32) -> u32 {
    value.wrapping_add(MOST) as u32
}

/// Whether the furthest `reach` of a set of values puts every one of them from `-MOST` to `MOST`.
#[inline(always)]
pub(crate) fn in_range(furthest: u32) -> bool {
    furthest <= 2 * MOST as u32
}

/// Writes the samples of a block from its dequantised coefficients, in rows from the lowest frequency. Row `n`
/// of the block goes to the eight bytes of `into` from `n * stride`. `extent` is how many rows and columns from
/// the first hold every coefficient that isn't 0, or more: what `extent` gives, or what the decoder kept. The
/// caller has refused a block with a coefficient past `MOST` either side of 0.
pub(crate) fn samples(
    coefficients: &[i32; 64],
    extent: (usize, usize),
    into: &mut [u8],
    stride: usize,
) -> Result<(), Fault> {
    // The transform of the corner that holds every coefficient but the zeros is the transform of the block: what
    // it leaves out are sums and products of 0. Most blocks of most pictures fit a small corner.
    let load = |place: usize| coefficients[place];
    match extent {
        (..=1, ..=1) => corner::<1, 1>(load, false, into, stride),
        (..=2, ..=2) => corner::<2, 2>(load, false, into, stride),
        (..=4, ..=4) => corner::<4, 4>(load, false, into, stride),
        (_, ..=4) => corner::<8, 4>(load, false, into, stride),
        (..=4, _) => corner::<4, 8>(load, false, into, stride),
        _ => corner::<8, 8>(load, false, into, stride),
    }
}

/// `samples` from a block's coefficients as a progressive file stores them, and its channel's quantisation table:
/// or `Fault::Coefficient` if a coefficient is past `MOST` either side of 0 once it is dequantised. A product is at
/// most 32,768 × 65,535 either side of 0, which 32 bits hold.
///
/// Only the corner that holds the coefficients is dequantised and checked, as the transform copies it: the rest
/// are 0. The corner is found from the coefficients, not their products, by the rule of `extent`; where a step is
/// 0 it can be larger than the products need, which changes no sample.
pub(crate) fn stored(
    block: &[i16; 64],
    quant: &[u16; 64],
    into: &mut [u8],
    stride: usize,
) -> Result<(), Fault> {
    let mut columns = [0i16; 8];
    let mut rows = 0;
    for (index, row) in block.as_chunks::<8>().0.iter().enumerate() {
        let mut any = 0;
        for column in 0..8 {
            columns[column] |= row[column];
            any |= row[column];
        }
        if any != 0 {
            rows = index + 1;
        }
    }
    let last = columns.iter().rposition(|&column| column != 0);
    let load = |place: usize| i32::from(block[place]) * i32::from(quant[place]);
    match (rows, last.map_or(0, |last| last + 1)) {
        (..=1, ..=1) => corner::<1, 1>(load, true, into, stride),
        (..=2, ..=2) => corner::<2, 2>(load, true, into, stride),
        (..=4, ..=4) => corner::<4, 4>(load, true, into, stride),
        (_, ..=4) => corner::<8, 4>(load, true, into, stride),
        (..=4, _) => corner::<4, 8>(load, true, into, stride),
        _ => corner::<8, 8>(load, true, into, stride),
    }
}

/// How many rows and how many columns from the lowest frequency hold every coefficient that isn't 0.
#[inline(always)]
pub(crate) fn extent(coefficients: &[i32; 64]) -> (usize, usize) {
    let mut columns = [0i32; 8];
    let mut rows = 0;
    for (index, row) in coefficients.as_chunks::<8>().0.iter().enumerate() {
        let mut any = 0;
        for column in 0..8 {
            columns[column] |= row[column];
            any |= row[column];
        }
        if any != 0 {
            rows = index + 1;
        }
    }
    let last = columns.iter().rposition(|&column| column != 0);
    (rows, last.map_or(0, |last| last + 1))
}

/// The samples of a block whose coefficients past the first `ROWS` rows and `COLUMNS` columns are all 0. `load`
/// gives the dequantised coefficient at a place. With `check` it refuses the block if one is out of range; without,
/// the caller has checked them.
// Always: each caller's `load` and `check` are then known here, so the copy costs no call or test for them.
#[inline(always)]
fn corner<const ROWS: usize, const COLUMNS: usize>(
    load: impl Fn(usize) -> i32,
    check: bool,
    into: &mut [u8],
    stride: usize,
) -> Result<(), Fault> {
    // the lines are the block's columns, so a row of the block is a row here
    let mut lines: Lines = [[0; 8]; 8];
    let mut reached = 0;
    for (row, line) in lines[..ROWS].iter_mut().enumerate() {
        for (column, slot) in line[..COLUMNS].iter_mut().enumerate() {
            let value = load(row * 8 + column);
            reached = reached.max(reach(value));
            *slot = value;
        }
    }
    if check && !in_range(reached) {
        return Err(Fault::Coefficient);
    }
    // the checked builds and the fuzz targets confirm that a caller that checked did so
    debug_assert!(in_range(reached));

    let mut done: Lines = [[0; 8]; 8];
    if !in_range(pass::<ROWS, COLUMNS>(
        &lines,
        &mut done,
        CONST_BITS - PASS1_BITS,
    )) {
        return Err(Fault::FirstPass);
    }

    // Its rows next, one at a time, each already together in `done`. The first pass left its results 8 times too
    // large, beside PASS1_BITS.
    let mut furthest = 0;
    for row in 0..8 {
        let value = |k: usize| if k < COLUMNS { done[row][k] } else { 0 };
        let sums = transform([
            value(0),
            value(1),
            value(2),
            value(3),
            value(4),
            value(5),
            value(6),
            value(7),
        ]);
        let mut samples = [0; 8];
        for k in 0..8 {
            let sample = descale(sums[k], CONST_BITS + PASS1_BITS + 3);
            furthest = furthest.max(sample.wrapping_add(512) as u32);
            samples[k] = (sample + 128).clamp(0, 255) as u8;
        }
        into[row * stride..][..8].copy_from_slice(&samples);
    }
    if furthest > 1023 {
        return Err(Fault::Sample);
    }
    Ok(())
}

/// One pass over the first `COUNT` lines, whose values past the first `VALUES` are 0: each transformed and
/// rounded to `bits` fewer bits. It returns the furthest `reach` of what it wrote, gathered as it writes, so no
/// loop reads them back to check them.
#[inline(always)]
fn pass<const VALUES: usize, const COUNT: usize>(
    input: &Lines,
    output: &mut Lines,
    bits: u32,
) -> u32 {
    // no early return: a loop that always runs to its end is one a compiler can turn into vector code
    let mut furthest = 0;
    for line in 0..COUNT {
        // a 0 the compiler knows of, so that it drops the sums and products that hold nothing else
        let value = |k: usize| if k < VALUES { input[k][line] } else { 0 };
        let sums = transform([
            value(0),
            value(1),
            value(2),
            value(3),
            value(4),
            value(5),
            value(6),
            value(7),
        ]);
        for k in 0..8 {
            let value = descale(sums[k], bits);
            furthest = furthest.max(reach(value));
            output[k][line] = value;
        }
    }
    furthest
}

/// A sum with `bits` bits after its binary point, rounded to a whole number, halves up.
#[inline(always)]
fn descale(sum: i32, bits: u32) -> i32 {
    (sum + (1 << (bits - 1))) >> bits
}

/// One line's 8-point inverse DCT, its results `CONST_BITS` bits above its inputs' scale and not yet rounded.
/// Inputs up to `MOST` either side of 0 keep every sum in 32 bits.
#[inline(always)]
fn transform(input: [i32; 8]) -> [i32; 8] {
    // the even part
    let rotated = (input[2] + input[6]) * FIX_0_541196100;
    let low = rotated - input[6] * FIX_1_847759065;
    let high = rotated + input[2] * FIX_0_765366865;
    let sum = (input[0] + input[4]) << CONST_BITS;
    let difference = (input[0] - input[4]) << CONST_BITS;
    let even = [sum + high, difference + low, difference - low, sum - high];

    // the odd part
    let (a, b, c, d) = (input[7], input[5], input[3], input[1]);
    let z5 = (a + c + b + d) * FIX_1_175875602;
    let z1 = -(a + d) * FIX_0_899976223;
    let z2 = -(b + c) * FIX_2_562915447;
    let z3 = z5 - (a + c) * FIX_1_961570560;
    let z4 = z5 - (b + d) * FIX_0_390180644;
    let odd = [
        d * FIX_1_501321110 + z1 + z4,
        c * FIX_3_072711026 + z2 + z3,
        b * FIX_2_053119869 + z2 + z4,
        a * FIX_0_298631336 + z1 + z3,
    ];

    [
        even[0] + odd[0],
        even[1] + odd[1],
        even[2] + odd[2],
        even[3] + odd[3],
        even[3] - odd[3],
        even[2] - odd[2],
        even[1] - odd[1],
        even[0] - odd[0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONES: [u16; 64] = [1; 64];

    /// Whether each of the first `VALUES` values of the first `COUNT` lines is from `-MOST` to `MOST`.
    fn within<const VALUES: usize, const COUNT: usize>(lines: &Lines) -> bool {
        let values = lines[..VALUES].iter().flat_map(|row| &row[..COUNT]);
        in_range(values.map(|&value| reach(value)).max().unwrap_or(0))
    }

    /// The samples of a block, row by row, from its coefficients and a quantisation table.
    fn samples(coefficients: &[i16; 64], quant: &[u16; 64]) -> Result<[u8; 64], Fault> {
        let mut samples = [0; 64];
        stored(coefficients, quant, &mut samples, 8)?;
        Ok(samples)
    }

    /// A block with these coefficients, given by row and column.
    fn block(values: &[(usize, usize, i16)]) -> [i16; 64] {
        let mut block = [0; 64];
        for &(row, column, value) in values {
            block[row * 8 + column] = value;
        }
        block
    }

    // The samples in the next two tests are what djpeg 3.2.2 writes for a file of the same block, made with
    // tests/support/writer.rs. The first is tests/corpus/block-sample-511.jpg.

    #[test]
    fn a_block_with_coefficients_in_five_columns_gives_djpegs_samples() {
        let coefficients = block(&[
            (0, 2, -650),
            (0, 3, 633),
            (3, 4, -718),
            (6, 4, 428),
            (6, 7, 656),
        ]);
        let expected = [
            51, 104, 191, 34, 255, 255, 217, 0, 40, 192, 0, 255, 103, 255, 67, 0, 255, 0, 0, 218,
            255, 0, 0, 94, 144, 56, 0, 255, 255, 255, 29, 0, 3, 197, 110, 134, 135, 255, 170, 0,
            90, 33, 243, 0, 255, 210, 245, 0, 0, 241, 31, 226, 53, 255, 116, 0, 255, 0, 0, 245,
            255, 95, 6, 51,
        ];
        assert_eq!(samples(&coefficients, &ONES), Ok(expected));
    }

    #[test]
    fn a_block_with_one_column_gives_djpegs_samples() {
        let coefficients = block(&[(0, 0, 300), (1, 0, 86), (2, 0, 215), (5, 0, -333)]);
        let expected = [
            183, 183, 183, 183, 183, 183, 183, 183, 250, 250, 250, 250, 250, 250, 250, 250, 148,
            148, 148, 148, 148, 148, 148, 148, 84, 84, 84, 84, 84, 84, 84, 84, 176, 176, 176, 176,
            176, 176, 176, 176, 154, 154, 154, 154, 154, 154, 154, 154, 110, 110, 110, 110, 110,
            110, 110, 110, 218, 218, 218, 218, 218, 218, 218, 218,
        ];
        assert_eq!(samples(&coefficients, &ONES), Ok(expected));
    }

    #[test]
    fn a_first_pass_is_refused_past_its_bound() {
        // -16,383, and then -16,384 with every sample still in range
        let inside = block(&[(0, 0, -3791), (1, 0, 86), (2, 0, 215)]);
        assert_eq!(samples(&inside, &ONES), Ok([0; 64]));
        let past = block(&[(0, 0, -3667), (1, 0, 420), (2, 0, 183)]);
        assert_eq!(samples(&past, &ONES), Err(Fault::FirstPass));
    }

    #[test]
    fn a_first_pass_is_refused_past_its_bound_in_its_last_row_alone() {
        // a DC above 0 and a coefficient below it in the next row: the last row is the largest, 16,328 and then
        // 16,439, and every other row is inside the bound
        let inside = block(&[(0, 0, 3000), (1, 0, -780)]);
        assert!(samples(&inside, &ONES).is_ok());
        let past = block(&[(0, 0, 3000), (1, 0, -800)]);
        assert_eq!(samples(&past, &ONES), Err(Fault::FirstPass));
    }

    #[test]
    fn a_block_of_dc_alone_is_flat() {
        let flat = |dc: i16| samples(&block(&[(0, 0, dc)]), &ONES);
        // an eighth of the coefficient, halves up, about 128
        for (dc, sample) in [
            (0, 128),
            (3, 128),
            (4, 129),
            (-4, 128),
            (-5, 127),
            (1015, 255),
            (-1024, 0),
        ] {
            assert_eq!(flat(dc), Ok([sample; 64]), "{dc}");
        }
        // up to a sample of 511, and down to a first pass of -16,380
        assert_eq!(flat(4091), Ok([255; 64]));
        assert_eq!(flat(4092), Err(Fault::Sample));
        assert_eq!(flat(-4095), Ok([0; 64]));
        assert_eq!(flat(-4096), Err(Fault::FirstPass));
    }

    #[test]
    fn coefficients_are_dequantised_place_by_place() {
        let mut quant = ONES;
        (quant[0], quant[10]) = (16, 300);
        let stepped = samples(&block(&[(0, 0, 5), (1, 2, -2)]), &quant);
        assert_eq!(stepped, samples(&block(&[(0, 0, 80), (1, 2, -600)]), &ONES));
        assert!(stepped.is_ok());
    }

    #[test]
    fn a_coefficient_is_refused_past_its_bound_without_wrapping() {
        let of = |value: i16, step: u16| samples(&block(&[(3, 2, value)]), &[step; 64]);
        // just inside its own bound, a coefficient takes the first pass past its bound
        assert_eq!(of(16_383, 1), Err(Fault::FirstPass));
        assert_eq!(of(-16_383, 1), Err(Fault::FirstPass));
        assert_eq!(of(4096, 4), Err(Fault::Coefficient));
        assert_eq!(of(-4096, 4), Err(Fault::Coefficient));
        // 65,536, which 16 bits would wrap to 0, and the largest products there are
        assert_eq!(of(256, 256), Err(Fault::Coefficient));
        assert_eq!(of(i16::MIN, u16::MAX), Err(Fault::Coefficient));
        assert_eq!(of(i16::MAX, u16::MAX), Err(Fault::Coefficient));
        assert_eq!(of(i16::MIN, 0), Ok([128; 64]));
    }

    /// Blocks of made-up coefficients, none past the first `rows` rows and `columns` columns, each fuller and
    /// larger than the one before: the last few are refused.
    fn blocks(rows: usize, columns: usize) -> impl Iterator<Item = [i32; 64]> {
        let mut state = (rows * 8 + columns) as u32;
        (0..400).map(move |round| {
            std::array::from_fn(|place| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let (chance, size) = (
                    (state >> 8) as i32 % 400,
                    (state >> 20) as i32 % (2 + 12 * round),
                );
                let inside = place / 8 < rows && place % 8 < columns;
                if inside && chance <= round {
                    4 * (size - round * 6)
                } else {
                    0
                }
            })
        })
    }

    #[test]
    fn a_corner_gives_what_the_whole_transform_gives() {
        fn agrees<const ROWS: usize, const COLUMNS: usize>() -> usize {
            let (mut whole, mut corner) = ([0; 64], [0; 64]);
            let mut refused = 0;
            for block in blocks(ROWS, COLUMNS) {
                // a block with a coefficient out of range is refused before it gets here
                if !within::<8, 8>(&lines(&block)) {
                    continue;
                }
                let expected = super::corner::<8, 8>(|place| block[place], false, &mut whole, 8);
                assert_eq!(
                    super::corner::<ROWS, COLUMNS>(|place| block[place], false, &mut corner, 8),
                    expected
                );
                assert!(expected.is_err() || whole == corner);
                refused += usize::from(expected.is_err());
                // and the corner chosen for the block is one that holds it
                let chosen = super::samples(&block, extent(&block), &mut corner, 8);
                assert!(chosen == expected && (expected.is_err() || whole == corner));
            }
            refused
        }
        let refused = [
            agrees::<1, 1>(),
            agrees::<2, 2>(),
            agrees::<4, 4>(),
            agrees::<8, 4>(),
            agrees::<4, 8>(),
            agrees::<3, 7>(),
        ];
        // both kinds of block were tried at each size
        assert!(
            refused.iter().all(|&count| count > 0 && count < 400),
            "{refused:?}"
        );
    }

    /// A block's coefficients as the lines `corner` makes of them: a row of the block to a row of the array.
    fn lines(block: &[i32; 64]) -> Lines {
        std::array::from_fn(|row| std::array::from_fn(|column| block[row * 8 + column]))
    }

    #[test]
    fn a_stored_block_gives_what_dequantising_it_whole_gives() {
        // steps of 0 among them, where a coefficient stored isn't 0 and its product is, but not the DC's, so that
        // a block of DC alone can be refused
        let quant: [u16; 64] = std::array::from_fn(|place| (place as u16 * 37 + 3) % 5);
        let (mut kept, mut refused) = (0, 0);
        for (rows, columns) in [(1, 1), (2, 2), (2, 3), (4, 4), (8, 4), (4, 8), (8, 8)] {
            for made in blocks(rows, columns) {
                let block = made.map(|value| i16::try_from(value).unwrap());
                let whole: [i32; 64] =
                    std::array::from_fn(|place| i32::from(block[place]) * i32::from(quant[place]));
                let (mut expected, mut got) = ([0; 64], [0; 64]);
                let result = stored(&block, &quant, &mut got, 8);
                if within::<8, 8>(&lines(&whole)) {
                    assert_eq!(
                        result,
                        super::samples(&whole, extent(&whole), &mut expected, 8)
                    );
                    assert!(result.is_err() || got == expected);
                    kept += 1;
                } else {
                    assert_eq!(result, Err(Fault::Coefficient));
                    refused += 1;
                }
            }
        }
        assert!(kept > 0 && refused > 0, "{kept} kept, {refused} refused");
    }

    #[test]
    fn the_extent_is_the_corner_that_holds_every_coefficient() {
        let of = |places: &[usize]| {
            let mut block = [0; 64];
            places.iter().for_each(|&place| block[place] = -1);
            extent(&block)
        };
        assert_eq!(of(&[]), (0, 0));
        assert_eq!(of(&[0]), (1, 1));
        assert_eq!(of(&[7]), (1, 8));
        assert_eq!(of(&[56]), (8, 1));
        assert_eq!(of(&[2, 24]), (4, 3));
        assert_eq!(of(&[63]), (8, 8));
    }

    #[test]
    fn no_sum_passes_32_bits_with_every_input_at_its_bound() {
        // every sum is linear in the inputs, so each is at its largest with every input at one bound or the
        // other. An overflow panics here, as tests are built with the checks on.
        let most = (0..256u32)
            .flat_map(|signs| {
                transform(std::array::from_fn(|place| match signs >> place & 1 {
                    0 => MOST,
                    _ => -MOST,
                }))
            })
            .map(i32::abs)
            .max();
        // and there is room for the rounding
        assert!(most.unwrap() < i32::MAX - (1 << 17));
    }

    #[test]
    fn a_column_of_dc_alone_comes_out_as_libjpeg_turbos_shortcut_gives_it() {
        for dc in -4095..=4095 {
            let full = transform([dc, 0, 0, 0, 0, 0, 0, 0]);
            assert_eq!(
                full.map(|sum| descale(sum, CONST_BITS - PASS1_BITS)),
                [dc << PASS1_BITS; 8]
            );
        }
    }

    /// The transform as a matrix, the plain form of what `transform` shares products to do: `MATRIX[k][n]` is what
    /// one of input `k` adds to output `n`. Its entries are sums of the rounded constants, not cosines rounded
    /// afresh, which would move pixels: -2259, 2260 and 2261 are all one cosine.
    const MATRIX: [[i32; 8]; 8] = [
        [8192, 8192, 8192, 8192, 8192, 8192, 8192, 8192],
        [11363, 9633, 6437, 2260, -2260, -6437, -9633, -11363],
        [10703, 4433, -4433, -10703, -10703, -4433, 4433, 10703],
        [9633, -2259, -11362, -6436, 6436, 11362, 2259, -9633],
        [8192, -8192, -8192, 8192, 8192, -8192, -8192, 8192],
        [6437, -11362, 2261, 9633, -9633, -2261, 11362, -6437],
        [4433, -10704, 10704, -4433, -4433, 10704, -10704, 4433],
        [2260, -6436, 9633, -11363, 11363, -9633, 6436, -2260],
    ];

    /// `pass`, by the matrix.
    #[inline(always)]
    fn matrix_pass(input: &Lines, output: &mut Lines, bits: u32) {
        for n in 0..8 {
            let mut sums = [1 << (bits - 1); 8];
            for k in 0..8 {
                for line in 0..8 {
                    sums[line] += MATRIX[k][n] * input[k][line];
                }
            }
            for line in 0..8 {
                output[n][line] = sums[line] >> bits;
            }
        }
    }

    #[test]
    fn the_transform_is_its_matrix() {
        // both are sums of products of the inputs, so agreeing on each input alone is agreeing on all
        for (k, factors) in MATRIX.iter().enumerate() {
            let one = std::array::from_fn(|place| i32::from(place == k));
            assert_eq!(transform(one), *factors);
        }
        // and with the rounding, on every line of inputs at their bounds, eight at a time
        for signs in (0..256usize).step_by(8) {
            let input: Lines = std::array::from_fn(|k| {
                std::array::from_fn(|line| match (signs + line) >> k & 1 {
                    0 => MOST,
                    _ => -MOST,
                })
            });
            for bits in [CONST_BITS - PASS1_BITS, CONST_BITS + PASS1_BITS + 3] {
                let (mut shared, mut matrix) = ([[0; 8]; 8], [[0; 8]; 8]);
                pass::<8, 8>(&input, &mut shared, bits);
                matrix_pass(&input, &mut matrix, bits);
                assert_eq!(shared, matrix);
            }
        }
    }
}
