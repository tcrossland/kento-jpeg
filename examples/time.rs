//! Times this decoder against the second oracle, zune-jpeg with its vector code off: the ratio the plan's speed
//! target is about (docs/plans/decoder.md, Stage 6).
//!
//!     cargo run --release --example time -- [--best <count>] <file.jpg>...
//!
//! For each file it prints the megapixels, the best of `count` decodes by each (seven unless given) in
//! milliseconds, and how many times as long this decoder took. It stops if the two give different pixels.

use std::time::{Duration, Instant};

use kento_jpeg::{Limits, open};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

/// No limit a real file meets: the timing is of decoding, not of refusing.
const LIMITS: Limits = Limits {
    most_side: 65_535,
    most_pixels: u64::MAX,
};

fn ours(file: &[u8]) -> Vec<u8> {
    let jpeg = open(file, LIMITS).expect("a JPEG this decoder reads");
    jpeg.decode().expect("a JPEG this decoder reads")
}

fn oracle(file: &[u8]) -> Vec<u8> {
    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_use_unsafe(false)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(file), options);
    decoder.decode().expect("a JPEG the oracle reads")
}

/// The shortest of `count` runs of `decode`, and the pixels it gave.
fn best(count: usize, file: &[u8], decode: fn(&[u8]) -> Vec<u8>) -> (Duration, Vec<u8>) {
    (0..count)
        .map(|_| {
            let start = Instant::now();
            let rgb = decode(file);
            (start.elapsed(), rgb)
        })
        .min_by_key(|(taken, _)| *taken)
        .expect("at least one run")
}

fn tenths(taken: Duration) -> String {
    format!("{}.{}", taken.as_millis(), taken.as_micros() / 100 % 10)
}

fn main() {
    let mut paths: Vec<String> = std::env::args().skip(1).collect();
    let mut count = 7;
    if paths.first().is_some_and(|first| first == "--best") {
        count = paths[1].parse().expect("a count after --best");
        paths.drain(..2);
    }
    println!("megapixels   ours ms  oracle ms  ratio  file");
    for path in paths {
        let file = std::fs::read(&path).expect("a file to read");
        // Alternate, so that neither decoder always runs on a machine the other has just warmed.
        let (mut here, mut there) = (Duration::MAX, Duration::MAX);
        let mut pixels = 0;
        for _ in 0..count {
            let (taken, rgb) = best(1, &file, ours);
            here = here.min(taken);
            let (taken, expected) = best(1, &file, oracle);
            there = there.min(taken);
            assert!(rgb == expected, "{path}: the two decoders differ");
            pixels = rgb.len() / 3;
        }
        let ratio = here.as_micros() * 100 / there.as_micros().max(1);
        println!(
            "{:8}.{}  {:>8}  {:>9}  {}.{:02}  {path}",
            pixels / 1_000_000,
            pixels / 100_000 % 10,
            tenths(here),
            tenths(there),
            ratio / 100,
            ratio % 100,
        );
    }
}
