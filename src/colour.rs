//! Rows of samples to rows of RGB.
//!
//! The YCbCr arithmetic is that of `build_ycc_rgb_table` in libjpeg-turbo 3.2.2's `src/jdcolor.c` and
//! `ycc_rgb_convert` in its `src/jdcolext.c`: the same fixed-point constants and the same rounding. libjpeg-turbo
//! gives no RGB for four channels, so CMYK and YCCK give what zune-jpeg 0.5.17 does.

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

/// Writes a row of cyan, magenta and yellow samples and one of black to `rgb`. Adobe's files store all four
/// inverted, so a sample is how much light its ink lets through, and a colour's is its own times black's.
pub(crate) fn from_cmyk(inks: [&[u8]; 3], black: &[u8], rgb: &mut [u8]) {
    interleaved(inks, rgb);
    darken(rgb, black);
}

/// Writes a row of luma, Cb and Cr samples and one of black to `rgb`. The first three convert to the inks as
/// amounts, not inverted, so they are inverted to be what `from_cmyk` takes.
pub(crate) fn from_ycck(channels: [&[u8]; 3], black: &[u8], rgb: &mut [u8]) {
    from_ycbcr(channels, rgb);
    for value in &mut *rgb {
        *value = 255 - *value;
    }
    darken(rgb, black);
}

/// Multiplies each pixel by its black sample over 255, rounded to the nearest: `blinn_8x8` in zune-jpeg 0.5.17's
/// `src/worker.rs` gives the same for every pair.
fn darken(rgb: &mut [u8], black: &[u8]) {
    for (pixel, &k) in rgb.as_chunks_mut::<3>().0.iter_mut().zip(black) {
        *pixel = pixel.map(|value| times(value, k));
    }
}

fn times(value: u8, k: u8) -> u8 {
    ((u32::from(value) * u32::from(k) + 127) / 255) as u8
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
    fn a_colour_times_black_rounds_as_the_second_oracle_does() {
        // zune-jpeg 0.5.17's `blinn_8x8`, for every pair
        for value in 0..=255u8 {
            for k in 0..=255u8 {
                let sum = u32::from(value) * u32::from(k) + 128;
                assert_eq!(u32::from(times(value, k)), (sum + (sum >> 8)) >> 8);
            }
        }
    }

    #[test]
    fn four_channels_are_inks_stored_inverted() {
        let mut rgb = [0; 6];
        from_cmyk([&[255, 200], &[0, 100], &[128, 50]], &[255, 51], &mut rgb);
        assert_eq!(rgb, [255, 0, 128, 40, 20, 10]);
        from_ycck([&[0, 155], &[128; 2], &[128; 2]], &[200, 51], &mut rgb);
        assert_eq!(rgb, [200, 200, 200, 20, 20, 20]);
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
