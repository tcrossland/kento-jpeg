//! What the `agree` and `agree_made` targets check: a file kento-jpeg decodes, zune-jpeg decodes to the same pixels.
//! And `made`, which turns a fuzzer's bytes into a file that must decode.

#![forbid(unsafe_code)]

pub mod made;

use kento_jpeg::{Error, Limits, open};
use zune_jpeg::JpegDecoder;
use zune_jpeg::errors::DecodeErrors;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

/// Limits a fuzzed header can fall either side of, small enough that no file takes long.
pub const LIMITS: Limits = Limits {
    most_side: 4096,
    most_pixels: 1 << 20,
};

/// A file's pixels as kento-jpeg decodes them.
pub fn pixels(file: &[u8]) -> Result<Vec<u8>, Error> {
    open(file, LIMITS)?.decode()
}

/// Whether a file was refused for a block that has no reference pixels, which zune-jpeg decodes all the same. It goes
/// by the ends of kento-jpeg's messages: were one to change, `made_agrees` would panic at the first such file.
pub fn out_of_range(refusal: &Error) -> bool {
    matches!(refusal, Error::Damaged { why, .. }
        if ["once it is dequantised", "its inverse transform", "before it is clamped"]
            .iter()
            .any(|end| why.ends_with(end)))
}

/// Whether zune-jpeg can check a file kento-jpeg has decoded. It can't where luma is four blocks tall in a unit:
/// zune-jpeg 0.5.17 refuses such a file or gives other pixels than `djpeg` (`docs/plans/archive/decoder.md`, Stage 3).
pub fn checkable(file: &[u8]) -> bool {
    let mut at = 2;
    // the file decoded, so a frame header comes before its first scan, every length is right, and no marker without
    // a length comes before it: kento-jpeg refuses those there
    while !(0xC0..=0xC2).contains(&file[at + 1]) {
        // a marker may have any number of 0xFF bytes before its code
        at += match file[at + 1] {
            0xFF => 1,
            _ => 2 + usize::from(u16::from_be_bytes([file[at + 2], file[at + 3]])),
        };
    }
    let (channels, first_factors) = (file[at + 9], file[at + 11]);
    channels == 1 || first_factors & 15 != 4
}

/// Panics unless zune-jpeg, strict and with its vector code off, gives these pixels for a file kento-jpeg decoded to
/// them, or can't check it.
///
/// zune-jpeg 0.5.17 also refuses a scan of several channels' later DC bits that names a DC Huffman table no segment
/// has defined. Such a scan reads bits and no codes, so `djpeg` decodes it, and so does kento-jpeg. It refuses a scan
/// that needs a table it doesn't have, so no other file it decodes gets that refusal. Were it to stop, this would not
/// see it: its own tests hold that refusal.
///
/// zune-jpeg also refuses an Adobe segment with a colour transform past 2, or too short to have one, wherever it is.
/// `djpeg` passes over one that doesn't settle the colours: after the first scan, in a grey file, in one of three
/// channels with a JFIF segment, or too short. So does kento-jpeg, which refuses a file whose colours need a transform
/// it doesn't know. This would not see it accept one: its own tests hold that refusal too.
///
/// zune-jpeg also refuses a DC Huffman table with a symbol past 15 (16 in one after the frame header), wherever it is.
/// `djpeg` refuses one only when a scan uses it, and so does kento-jpeg. zune-jpeg gives the same refusal for a table
/// with more codes than its lengths have room for, which kento-jpeg refuses wherever it is. Its own tests hold both.
pub fn agree(file: &[u8], pixels: &[u8]) {
    if !checkable(file) {
        return;
    }
    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_use_unsafe(false)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let theirs = match JpegDecoder::new_with_options(ZCursor::new(file), options).decode() {
        Ok(theirs) => theirs,
        Err(DecodeErrors::Format(why))
            if ["DC Huffman table at index", "Unknown Adobe colorspace"]
                .iter()
                .any(|start| why.starts_with(start)) =>
        {
            return;
        }
        Err(DecodeErrors::FormatStatic("Too short of a length for App14 segment")) => return,
        Err(DecodeErrors::HuffmanDecode(why)) if why == "Bad Huffman Table" => return,
        Err(refusal) => panic!("zune-jpeg refuses a file kento-jpeg decodes: {refusal}"),
    };
    assert_eq!(theirs.len(), pixels.len(), "the sizes differ");
    let differs = theirs.iter().zip(pixels).position(|(a, b)| a != b);
    if let Some(at) = differs {
        panic!(
            "byte {at} of the pixels is {} here and {} from zune-jpeg",
            pixels[at], theirs[at]
        );
    }
}

/// Panics unless the file `made::file` makes of these bytes decodes, to the pixels zune-jpeg gives and to those of
/// the same coefficients stored in the plainest way. It may be refused only for a block out of range, and then the
/// plain file must be too.
pub fn made_agrees(data: &[u8]) -> Result<(), Error> {
    let (file, plain) = made::file(data);
    match (pixels(&file), pixels(&plain)) {
        (Ok(ours), Ok(plainly)) => {
            assert!(ours == plainly, "the same coefficients give other pixels");
            agree(&file, &ours);
            Ok(())
        }
        (Err(refusal), Err(plainly)) if out_of_range(&refusal) && out_of_range(&plainly) => {
            Err(refusal)
        }
        (ours, plainly) => panic!(
            "a file made to be valid: {:?}, and stored plainly: {:?}",
            ours.map(|pixels| pixels.len()),
            plainly.map(|pixels| pixels.len())
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Bytes that differ for each seed (SplitMix64).
    fn noise(seed: u64, length: usize) -> Vec<u8> {
        (1..=length as u64)
            .map(|count| {
                let state = (seed << 20 | count).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let state = (state ^ state >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                (state ^ state >> 27) as u8
            })
            .collect()
    }

    #[test]
    fn made_files_decode_as_the_oracle_decodes_them() {
        let lengths = [0, 3, 20, 100, 400, 1500];
        let outcomes: Vec<bool> = (0..3000)
            .map(|seed| made_agrees(&noise(seed, lengths[seed as usize % lengths.len()])).is_ok())
            .collect();
        // most of them, or the test says little
        let decoded = outcomes.iter().filter(|&&decoded| decoded).count();
        assert!(decoded > 2000, "{decoded} of {} decoded", outcomes.len());
    }

    #[test]
    fn fill_bytes_before_a_marker_are_passed_over() {
        let corpus = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/corpus/");
        for (name, can) in [("420.jpg", true), ("420-tall.jpg", false)] {
            let file = fs::read(corpus.to_owned() + name).unwrap();
            let filled = [&file[..2], &[0xFF, 0xFF], &file[2..]].concat();
            let ours = pixels(&filled).unwrap();
            assert_eq!(checkable(&filled), can);
            agree(&filled, &ours);
        }
    }

    #[test]
    fn an_adobe_segment_that_settles_nothing_changes_nothing() {
        let corpus = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/corpus/");
        let unknown = b"\xFF\xEE\x00\x0EAdobe\0\x64\0\0\0\0\xFF".as_slice();
        let short = b"\xFF\xEE\x00\x0DAdobe\0\x64\0\0\0\0".as_slice();
        // the first three have a JFIF segment or are grey, so one before the scan settles nothing either
        for (name, first_too) in [
            ("420.jpg", true),
            ("420-progressive.jpg", true),
            ("grey.jpg", true),
            ("cmyk.jpg", false),
            ("ycck.jpg", false),
        ] {
            let file = fs::read(corpus.to_owned() + name).unwrap();
            let plain = pixels(&file).unwrap();
            let end = file.len() - 2;
            for segment in [unknown, short] {
                let last = [&file[..end], segment, &file[end..]].concat();
                let first = [&file[..2], segment, &file[2..]].concat();
                for with in [Some(last), first_too.then_some(first)]
                    .into_iter()
                    .flatten()
                {
                    let ours = pixels(&with).unwrap();
                    assert!(ours == plain, "{name}");
                    agree(&with, &ours);
                }
            }
        }
    }

    #[test]
    fn a_table_no_scan_uses_may_have_any_symbol() {
        let corpus = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/corpus/");
        // the fourth DC table, with one code, of one bit, for the symbol 64
        let table = b"\xFF\xC4\x00\x14\x03\x01\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x40".as_slice();
        for name in ["420.jpg", "420-progressive.jpg", "grey.jpg"] {
            let file = fs::read(corpus.to_owned() + name).unwrap();
            let plain = pixels(&file).unwrap();
            for at in [2, file.len() - 2] {
                let with = [&file[..at], table, &file[at..]].concat();
                let ours = pixels(&with).unwrap();
                assert!(ours == plain, "{name}");
                agree(&with, &ours);
            }
        }
    }

    #[test]
    fn the_corpus_agrees_but_where_the_oracle_cant_check() {
        let corpus = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/corpus");
        // some of the corpus is past `LIMITS`, which keep the fuzzers fast
        let any = Limits {
            most_side: u32::MAX,
            most_pixels: u64::MAX,
        };
        let mut unchecked = Vec::new();
        for entry in fs::read_dir(corpus).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            if name.ends_with(".jpg") {
                let file = fs::read(entry.path()).unwrap();
                agree(&file, &open(&file, any).unwrap().decode().unwrap());
                if !checkable(&file) {
                    unchecked.push(name);
                }
            }
        }
        unchecked.sort();
        assert_eq!(unchecked, ["420-tall.jpg", "440-tall.jpg"]);
    }
}
