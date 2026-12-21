//! Rows of samples to rows of RGB.
//!
//! The YCbCr arithmetic is that of `build_ycc_rgb_table` in libjpeg-turbo 3.2.2's `src/jdcolor.c` and
//! `ycc_rgb_convert` in its `src/jdcolext.c`: the same fixed-point constants and the same rounding.

/// The bits after the binary point in the constants.
const SCALE_BITS: u32 = 16;
const HALF: i32 = 1 << (SCALE_BITS - 1);

// The constants, each times 2^SCALE_BITS and rounded: 1.40200, 1.77200, 0.71414 and 0.34414.
const CR_TO_RED: i32 = 91_881;
const CB_TO_BLUE: i32 = 116_130;
const CR_TO_GREEN: i32 = 46_802;
const CB_TO_GREEN: i32 = 22_554;

/// Writes a row of grey samples to `rgb`, each three times.
pub(crate) fn grey(row: &[u8], rgb: &mut [u8]) {
    for (pixel, &sample) in rgb.as_chunks_mut::<3>().0.iter_mut().zip(row) {
        *pixel = [sample; 3];
    }
}

/// Writes a row of red, green and blue samples to `rgb`.
pub(crate) fn interleaved([red, green, blue]: [&[u8]; 3], rgb: &mut [u8]) {
    let pixels = rgb.as_chunks_mut::<3>().0;
    for (((pixel, &r), &g), &b) in pixels.iter_mut().zip(red).zip(green).zip(blue) {
        *pixel = [r, g, b];
    }
}

/// Writes a row of luma, Cb and Cr samples to `rgb`.
pub(crate) fn from_ycbcr([luma, blue, red]: [&[u8]; 3], rgb: &mut [u8]) {
    let pixels = rgb.as_chunks_mut::<3>().0;
    for (((pixel, &y), &cb), &cr) in pixels.iter_mut().zip(luma).zip(blue).zip(red) {
        *pixel = pixel_of(y, cb, cr);
    }
}

fn pixel_of(y: u8, cb: u8, cr: u8) -> [u8; 3] {
    let (y, cb, cr) = (i32::from(y), i32::from(cb) - 128, i32::from(cr) - 128);
    [
        y + ((CR_TO_RED * cr + HALF) >> SCALE_BITS),
        y + ((HALF - CB_TO_GREEN * cb - CR_TO_GREEN * cr) >> SCALE_BITS),
        y + ((CB_TO_BLUE * cb + HALF) >> SCALE_BITS),
    ]
    .map(|value| value.clamp(0, 255) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ycbcr_rounds_and_clamps_as_the_reference_does() {
        // no colour: grey, whatever the luma
        for y in 0..=255 {
            assert_eq!(pixel_of(y, 128, 128), [y; 3]);
        }
        // 1.402 × 127 = 178.05, 1.772 × 127 = 225.04, 0.34414 × 127 = 43.71, 0.71414 × 127 = 90.70
        assert_eq!(pixel_of(20, 128, 255), [198, 0, 20]);
        assert_eq!(pixel_of(20, 255, 128), [20, 0, 245]);
        assert_eq!(pixel_of(200, 255, 255), [255, 66, 255]);
        assert_eq!(pixel_of(100, 0, 0), [0, 235, 0]);
        // a half rounds up, towards red: 1.402 × -1 = -1.402 is -1, and 0.71414 is 1
        assert_eq!(pixel_of(100, 128, 127), [99, 101, 100]);
    }

    #[test]
    fn rows_are_written_a_pixel_at_a_time() {
        let mut rgb = [0; 6];
        grey(&[7, 9], &mut rgb);
        assert_eq!(rgb, [7, 7, 7, 9, 9, 9]);
        interleaved([&[1, 2], &[3, 4], &[5, 6]], &mut rgb);
        assert_eq!(rgb, [1, 3, 5, 2, 4, 6]);
        from_ycbcr([&[1, 2], &[128, 128], &[128, 128]], &mut rgb);
        assert_eq!(rgb, [1, 1, 1, 2, 2, 2]);
    }
}
