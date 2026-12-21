//! A file, which kento-jpeg never trusts: any bytes must be decoded or refused with an `Error`, and never panic.
//! A file that opens has a size within the limits it was opened with, and one that decodes has three bytes a pixel.
//!
//! Seed it with the test files: `cargo +nightly fuzz run open_decode fuzz/corpus/open_decode tests/corpus
//! tests/refused -- -dict=fuzz/open_decode.dict`.
#![no_main]

use kento_jpeg::{Limits, open};
use libfuzzer_sys::fuzz_target;

/// Limits a fuzzed header can fall either side of.
const LIMITS: Limits = Limits {
    most_side: 4096,
    most_pixels: 1 << 20,
};

fuzz_target!(|data: &[u8]| {
    if let Ok(jpeg) = open(data, LIMITS) {
        let (width, height) = (jpeg.width(), jpeg.height());
        assert!(
            (1..=LIMITS.most_side).contains(&width) && (1..=LIMITS.most_side).contains(&height)
        );
        let pixels = u64::from(width) * u64::from(height);
        assert!(pixels <= LIMITS.most_pixels);
        if let Ok(rgb) = jpeg.decode() {
            assert_eq!(rgb.len() as u64, 3 * pixels);
        }
    }
});
