//! A block of 64 coefficients to its 64 samples: libjpeg-turbo's accurate integer inverse DCT.
//!
//! This is `jpeg_idct_islow` of libjpeg-turbo 3.2.2's `src/jidctint.c`, in Rust: the same constants, the same two
//! passes, columns and then rows, and the same rounding after each. Where a value leaves the range in which
//! libjpeg-turbo's C and vector transforms agree, it returns a `Fault` in place of samples. docs/architecture.md
//! says where those ranges come from.
//!
//! Each pass transforms eight lines at once, one step for all of them before the next, with a line's values one
//! to a row of the array. A compiler can put a row in a vector register that way. It also leaves no use for
//! libjpeg-turbo's shortcut for a column of zero AC coefficients, which gives the same result.

#![expect(
    clippy::needless_range_loop,
    reason = "indexed loops over whole arrays are what compilers turn into vector code here"
)]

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

/// The samples of a block, row by row, from its coefficients and its channel's quantisation table, both in rows
/// from the lowest frequency.
pub(crate) fn samples(coefficients: &[i16; 64], quant: &[u16; 64]) -> Result<[u8; 64], Fault> {
    // the lines are the block's columns, so a row of the block is a row here
    let mut lines: Lines = [[0; 8]; 8];
    for row in 0..8 {
        for column in 0..8 {
            let place = row * 8 + column;
            // at most 32,768 × 65,535, which 32 bits hold
            lines[row][column] = i32::from(coefficients[place]) * i32::from(quant[place]);
        }
    }
    if !within(&lines, -MOST, MOST) {
        return Err(Fault::Coefficient);
    }

    let mut done: Lines = [[0; 8]; 8];
    pass(&lines, &mut done, CONST_BITS - PASS1_BITS);
    if !within(&done, -MOST, MOST) {
        return Err(Fault::FirstPass);
    }

    // and now they are its rows. The first pass left its results 8 times too large, beside PASS1_BITS
    for row in 0..8 {
        for column in 0..8 {
            lines[column][row] = done[row][column];
        }
    }
    pass(&lines, &mut done, CONST_BITS + PASS1_BITS + 3);
    if !within(&done, -512, 511) {
        return Err(Fault::Sample);
    }
    let mut samples = [0; 64];
    for row in 0..8 {
        for column in 0..8 {
            samples[row * 8 + column] = (done[column][row] + 128).clamp(0, 255) as u8;
        }
    }
    Ok(samples)
}

/// Whether every value is from `least` to `most`. It looks at them all, with no early way out, so that a compiler
/// can look at several at once.
#[inline(always)]
fn within(lines: &Lines, least: i32, most: i32) -> bool {
    let mut inside = true;
    for row in lines {
        for &value in row {
            inside &= value >= least && value <= most;
        }
    }
    inside
}

/// One pass: each line's 8-point inverse DCT, rounded to drop `bits` bits after the binary point, into `output`.
#[inline(always)]
fn pass(input: &Lines, output: &mut Lines, bits: u32) {
    for line in 0..8 {
        let sums = transform([
            input[0][line],
            input[1][line],
            input[2][line],
            input[3][line],
            input[4][line],
            input[5][line],
            input[6][line],
            input[7][line],
        ]);
        for k in 0..8 {
            output[k][line] = descale(sums[k], bits);
        }
    }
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
                pass(&input, &mut shared, bits);
                matrix_pass(&input, &mut matrix, bits);
                assert_eq!(shared, matrix);
            }
        }
    }
}
