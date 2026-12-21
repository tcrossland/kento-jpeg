//! Rows of a channel stored at half the width, half the height or both, to rows of the picture's size.
//!
//! The filters are those of `h2v1_fancy_upsample`, `h1v2_fancy_upsample` and `h2v2_fancy_upsample` in
//! libjpeg-turbo 3.2.2's `src/jdsample.c`, with their rounding. In each halved direction, a pixel is three parts
//! the sample that covers it and one part the next nearest. At a picture's edge the next nearest is the sample
//! itself, and only samples the picture covers count: the rest of an edge block is never looked at.

use crate::header::Layout;
use crate::scan::Samples;

/// The most samples across that libjpeg-turbo repeats, not smooths, in a channel of half the width
/// (`jinit_upsampler` in its `src/jdsample.c`). It has no such rule for one of half the height alone.
const REPEATED: usize = 2;

/// How many samples a channel stored in this layout has across and down that a picture of this size covers.
pub(crate) fn covered(layout: Layout, (width, height): (usize, usize)) -> (usize, usize) {
    match layout {
        Layout::Full => (width, height),
        Layout::HalfWidth => (width.div_ceil(2), height),
        Layout::HalfHeight => (width, height.div_ceil(2)),
        Layout::HalfBoth => (width.div_ceil(2), height.div_ceil(2)),
    }
}

/// How many rows of the picture can be made once the first `held` rows of a full-size channel are read, and the
/// rows of the others stored beside them. Over a channel of half the height the last two rows wait for the
/// samples below them, except at the picture's end, which has none below.
pub(crate) fn ready(layout: Layout, held: usize, height: usize) -> usize {
    match layout {
        _ if held >= height => height,
        Layout::Full | Layout::HalfWidth => held,
        Layout::HalfHeight | Layout::HalfBoth => held - 2,
    }
}

/// Row `row` of a picture of this size, from a channel stored in this layout. It is made in `space`, which has
/// room for a sample more than the picture's width, or is the channel's own row where that is full size.
pub(crate) fn row<'a>(
    layout: Layout,
    channel: &'a Samples,
    row: usize,
    size: (usize, usize),
    space: &'a mut [u8],
) -> &'a [u8] {
    let (across, down) = covered(layout, size);
    let nearest = |row| channel.row(row, across);
    // the row that covers this one and the next nearest, in a channel of half the height
    let (near, below) = (row / 2, row % 2 == 1);
    let far = if below {
        (near + 1).min(down - 1)
    } else {
        near.saturating_sub(1)
    };
    match layout {
        Layout::Full => return nearest(row),
        Layout::HalfWidth if across <= REPEATED => repeat(nearest(row), space),
        Layout::HalfWidth => widen(nearest(row), space),
        Layout::HalfHeight => between(nearest(near), nearest(far), below, space),
        Layout::HalfBoth if across <= REPEATED => repeat(nearest(near), space),
        Layout::HalfBoth => widen_between(nearest(near), nearest(far), space),
    }
    &space[..size.0]
}

/// Writes each sample twice.
fn repeat(samples: &[u8], into: &mut [u8]) {
    for (pair, &sample) in into.as_chunks_mut::<2>().0.iter_mut().zip(samples) {
        *pair = [sample; 2];
    }
}

/// Writes a row of twice as many samples. A half rounds up in the pixel on a sample's right and down in the one
/// on its left, so the rounding favours neither.
fn widen(samples: &[u8], into: &mut [u8]) {
    let last = samples.len() - 1;
    into[0] = samples[0];
    into[2 * last + 1] = samples[last];
    // the two pixels between each sample's middle and the next one's
    let pairs = into[1..].as_chunks_mut::<2>().0;
    for ((pair, &left), &right) in pairs.iter_mut().zip(&samples[..last]).zip(&samples[1..]) {
        let (left, right) = (u16::from(left), u16::from(right));
        *pair = [(3 * left + right + 2) >> 2, (3 * right + left + 1) >> 2].map(|value| value as u8);
    }
}

/// Writes a row between two: three parts `near` and one part `far`. A half rounds up where `far` is below and
/// down where it is above.
fn between(near: &[u8], far: &[u8], below: bool, into: &mut [u8]) {
    let bias = 1 + u16::from(below);
    for ((pixel, &near), &far) in into.iter_mut().zip(near).zip(far) {
        *pixel = ((3 * u16::from(near) + u16::from(far) + bias) >> 2) as u8;
    }
}

/// Writes a row of twice as many samples between two rows: `between` and `widen` with one rounding, of
/// sixteenths, whose half goes down in the pixel on a sample's right and up in the one on its left.
fn widen_between(near: &[u8], far: &[u8], into: &mut [u8]) {
    let last = near.len() - 1;
    let far = &far[..=last];
    let sum = |near: u8, far: u8| 3 * u16::from(near) + u16::from(far);
    into[0] = ((4 * sum(near[0], far[0]) + 8) >> 4) as u8;
    into[2 * last + 1] = ((4 * sum(near[last], far[last]) + 7) >> 4) as u8;
    let pairs = into[1..].as_chunks_mut::<2>().0;
    let lefts = near[..last].iter().zip(&far[..last]);
    let rights = near[1..].iter().zip(&far[1..]);
    for ((pair, left), right) in pairs.iter_mut().zip(lefts).zip(rights) {
        let (left, right) = (sum(*left.0, *left.1), sum(*right.0, *right.1));
        *pair = [(3 * left + right + 7) >> 4, (3 * right + left + 8) >> 4].map(|value| value as u8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three rows of five samples in blocks 8 wide, the rest of each block 255, which no pixel may show.
    fn channel() -> Samples {
        let mut samples = vec![255; 8 * 8];
        for (row, first) in [0, 40, 100].into_iter().enumerate() {
            for column in 0..5 {
                samples[8 * row + column] = first + column as u8;
            }
        }
        Samples {
            channel: 1,
            stride: 8,
            top: 0,
            kept: 0,
            samples,
        }
    }

    fn made(layout: Layout, at: usize, size: (usize, usize)) -> Vec<u8> {
        row(layout, &channel(), at, size, &mut [0; 11]).to_vec()
    }

    #[test]
    fn half_the_width_is_smoothed_across() {
        // (3 × 0 + 1 + 2) / 4 is 0 and (3 × 1 + 0 + 1) / 4 is 1: each pixel falls to the sample over it
        assert_eq!(
            made(Layout::HalfWidth, 0, (10, 3)),
            [0, 0, 1, 1, 2, 2, 3, 3, 4, 4]
        );
        // an odd width leaves out the last sample's second pixel
        assert_eq!(
            made(Layout::HalfWidth, 1, (9, 3)),
            [40, 40, 41, 41, 42, 42, 43, 43, 44]
        );
        let mut wide = [0; 6];
        widen(&[10, 20, 0], &mut wide);
        // 12.5 is up, on the right of the 10, and 17.5 down, on the left of the 20; then 15 and 5
        assert_eq!(wide, [10, 13, 17, 15, 5, 0]);
    }

    #[test]
    fn two_samples_across_are_repeated() {
        assert_eq!(made(Layout::HalfWidth, 1, (4, 3)), [40, 40, 41, 41]);
        assert_eq!(made(Layout::HalfBoth, 3, (3, 6)), [40, 40, 41]);
        // but not where only the height is halved: (3 × 40 + 100 + 2) / 4
        assert_eq!(made(Layout::HalfHeight, 3, (2, 6)), [55, 56]);
    }

    #[test]
    fn half_the_height_is_smoothed_down_and_stops_at_the_pictures_edges() {
        let firsts: Vec<u8> = (0..6)
            .map(|at| made(Layout::HalfHeight, at, (5, 6))[0])
            .collect();
        assert_eq!(firsts, [0, 10, 30, 55, 85, 100]);
        // a picture of 3 rows covers two rows of samples, and its last has none below
        assert_eq!(made(Layout::HalfHeight, 3, (5, 4))[0], 40);
        let mut half = [0; 1];
        between(&[10], &[12], false, &mut half);
        assert_eq!(half, [10]);
        between(&[10], &[12], true, &mut half);
        assert_eq!(half, [11]);
    }

    #[test]
    fn half_both_ways_is_rounded_once() {
        // rows 40.. and 100..: 55, 56, 57, 58, 59 before rounding, in sixteenths 880, 896 …
        assert_eq!(
            made(Layout::HalfBoth, 3, (10, 6)),
            [55, 55, 56, 56, 57, 57, 58, 58, 59, 59]
        );
        let mut wide = [0; 6];
        widen_between(&[10, 20, 0], &[10, 20, 8], &mut wide);
        // sums of 40, 80 and 8: 200, 280, 248 and 104 sixteenths, then 32 at the edge
        assert_eq!(wide, [10, 12, 18, 15, 7, 2]);
    }

    #[test]
    fn rows_wait_for_the_chroma_below_them() {
        assert_eq!(ready(Layout::Full, 8, 20), 8);
        assert_eq!(ready(Layout::HalfWidth, 8, 20), 8);
        assert_eq!(ready(Layout::HalfHeight, 16, 20), 14);
        assert_eq!(ready(Layout::HalfBoth, 16, 17), 14);
        assert_eq!(ready(Layout::HalfBoth, 32, 17), 17);
        assert_eq!(ready(Layout::HalfBoth, 16, 16), 16);
    }
}
