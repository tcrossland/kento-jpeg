//! Times the second oracle, zune-jpeg, on JPEG files, with its vector code on and off: the figures the decoder's
//! speed is held to (docs/plans/decoder.md).
//!
//!     cargo run --release --example oracle_time -- <file.jpg>...
//!
//! For each file it prints the megapixels, the best of five decodes each way in milliseconds, and how much
//! longer the scalar decode took.

use std::time::{Duration, Instant};

use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

/// The best of five decodes of `file`, and its size in pixels.
fn best(file: &[u8], vector: bool) -> (Duration, usize) {
    let mut pixels = 0;
    let times = (0..5).map(|_| {
        let options = DecoderOptions::default()
            .set_strict_mode(true)
            .set_use_unsafe(vector)
            .jpeg_set_out_colorspace(ColorSpace::RGB);
        let start = Instant::now();
        let mut decoder = JpegDecoder::new_with_options(ZCursor::new(file), options);
        let rgb = decoder.decode().expect("a JPEG the oracle reads");
        let taken = start.elapsed();
        pixels = rgb.len() / 3;
        taken
    });
    (times.min().expect("five decodes"), pixels)
}

fn main() {
    println!("megapixels  vector ms  scalar ms  scalar/vector  file");
    for path in std::env::args().skip(1) {
        let file = std::fs::read(&path).expect("a file to read");
        let (vector, pixels) = best(&file, true);
        let (scalar, _) = best(&file, false);
        println!(
            "{:10}  {:9}  {:9}  {:>10}.{:02}  {path}",
            pixels / 1_000_000,
            vector.as_millis(),
            scalar.as_millis(),
            scalar.as_micros() / vector.as_micros().max(1),
            scalar.as_micros() * 100 / vector.as_micros().max(1) % 100,
        );
    }
}
