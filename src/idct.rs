//! A block of 64 coefficients to its 64 samples: libjpeg-turbo's accurate integer inverse DCT.
//!
//! This is `jpeg_idct_islow` of libjpeg-turbo 3.2.2's `src/jidctint.c`, in Rust, step for step: the same
//! constants, the same two passes, columns and then rows, and the same rounding after each. It differs in one
//! thing. Where a value leaves the range in which libjpeg-turbo's C and vector transforms agree, it returns a
//! `Fault` in place of samples. docs/architecture.md says where those ranges come from.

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

/// The samples of a block, row by row, from its coefficients and its channel's quantisation table, both in rows
/// from the lowest frequency.
pub(crate) fn samples(coefficients: &[i16; 64], quant: &[u16; 64]) -> Result<[u8; 64], Fault> {
    let mut whole = [0i32; 64];
    for ((value, &coefficient), &step) in whole.iter_mut().zip(coefficients).zip(quant) {
        // at most 32,768 × 65,535, which 32 bits hold
        *value = i32::from(coefficient) * i32::from(step);
    }
    if !within(&whole) {
        return Err(Fault::Coefficient);
    }

    let mut half = [0i32; 64];
    for column in 0..8 {
        let input: [i32; 8] = std::array::from_fn(|row| whole[row * 8 + column]);
        let output = if input[1..] == [0; 7] {
            // exact: the transform gives input[0] << CONST_BITS for each, and rounding changes nothing
            [input[0] << PASS1_BITS; 8]
        } else {
            transform(input).map(|sum| descale(sum, CONST_BITS - PASS1_BITS))
        };
        for (row, value) in output.into_iter().enumerate() {
            half[row * 8 + column] = value;
        }
    }
    if !within(&half) {
        return Err(Fault::FirstPass);
    }

    let mut samples = [0u8; 64];
    let mut in_range = true;
    for (row, input) in samples
        .as_chunks_mut::<8>()
        .0
        .iter_mut()
        .zip(half.as_chunks::<8>().0)
    {
        // the first pass left its results 8 times too large, beside PASS1_BITS
        let output = transform(*input).map(|sum| descale(sum, CONST_BITS + PASS1_BITS + 3));
        in_range &= output.iter().all(|value| (-512..=511).contains(value));
        *row = output.map(|value| (value + 128).clamp(0, 255) as u8);
    }
    if in_range {
        Ok(samples)
    } else {
        Err(Fault::Sample)
    }
}

/// Whether every value is at most `MOST` either side of 0.
fn within(values: &[i32; 64]) -> bool {
    values.iter().all(|value| (-MOST..=MOST).contains(value))
}

/// A sum with `bits` bits after its binary point, rounded to a whole number, halves up.
fn descale(sum: i32, bits: u32) -> i32 {
    (sum + (1 << (bits - 1))) >> bits
}

/// One pass over one column or row: the 8-point inverse DCT, its results `CONST_BITS` bits above its inputs'
/// scale and not yet rounded. Inputs up to `MOST` either side of 0 keep every sum in 32 bits.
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
    fn the_shortcut_for_a_column_of_dc_alone_is_exact() {
        for dc in -4095..=4095 {
            let full = transform([dc, 0, 0, 0, 0, 0, 0, 0]);
            assert_eq!(
                full.map(|sum| descale(sum, CONST_BITS - PASS1_BITS)),
                [dc << PASS1_BITS; 8]
            );
        }
    }
}
