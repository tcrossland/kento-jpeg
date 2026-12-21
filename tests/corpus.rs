//! The corpus: every file kento-jpeg must decode, and the hash of the pixels each must decode to.
//!
//! `tests/corpus/expected.sha256` is the reference, made from libjpeg-turbo's `djpeg` by `expect.sh`. kento-jpeg
//! is held to it, and so is the second oracle, zune-jpeg with its vector code off: a file the oracle and `djpeg`
//! disagree on is one the oracle can't check, and must be listed in `ORACLE_DIFFERS`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use kento_jpeg::{Error, Limits, open};
use sha2::{Digest, Sha256};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/corpus");

/// Files zune-jpeg decodes to other pixels than `djpeg`: none.
const ORACLE_DIFFERS: [&str; 0] = [];

/// The hashes a file of `sha256sum`'s lines holds, by file name.
fn hashes(name: &str) -> BTreeMap<String, String> {
    let text = fs::read_to_string(Path::new(CORPUS).join(name)).unwrap();
    text.lines()
        .map(|line| {
            let (hash, file) = line.split_once("  ").unwrap();
            (file.to_owned(), hash.to_owned())
        })
        .collect()
}

/// The corpus's JPEG files, by name.
fn files() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(CORPUS)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".jpg"))
        .collect();
    names.sort();
    names
}

/// The SHA-256 of the PPM `djpeg -rgb -ppm` would write for these pixels.
fn ppm_hash(width: usize, height: usize, rgb: &[u8]) -> String {
    assert_eq!(rgb.len(), width * height * 3);
    let mut hash = Sha256::new();
    hash.update(format!("P6\n{width} {height}\n255\n"));
    hash.update(rgb);
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A file's pixels as the second oracle decodes them: strict, and scalar code alone.
fn oracle(name: &str) -> String {
    let file = fs::read(Path::new(CORPUS).join(name)).unwrap();
    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_use_unsafe(false)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(&file), options);
    let rgb = decoder.decode().unwrap_or_else(|e| panic!("{name}: {e}"));
    let (width, height) = decoder.dimensions().unwrap();
    ppm_hash(width, height, &rgb)
}

/// Whether a file is of a kind that isn't decoded yet, by its name: progressive, chroma smaller than luma, or four
/// channels.
fn not_yet(name: &str) -> bool {
    [
        "progressive",
        "bands",
        "spectral",
        "420",
        "422",
        "440",
        "cmyk",
        "ycck",
        "great-wave",
    ]
    .iter()
    .any(|kind| name.contains(kind))
}

#[test]
fn every_file_decodes_to_its_hash() {
    let any = Limits {
        most_side: u32::MAX,
        most_pixels: u64::MAX,
    };
    let mut decoded = 0;
    for (name, expected) in hashes("expected.sha256")
        .into_iter()
        .chain(hashes("expected-four.sha256"))
    {
        let file = fs::read(Path::new(CORPUS).join(&name)).unwrap();
        let jpeg = open(&file, any).unwrap_or_else(|e| panic!("{name}: {e}"));
        let (width, height) = (jpeg.width() as usize, jpeg.height() as usize);
        match jpeg.decode() {
            Ok(rgb) => {
                assert!(!not_yet(&name), "{name} decodes now: take it off not_yet");
                assert_eq!(ppm_hash(width, height, &rgb), expected, "{name}");
                decoded += 1;
            }
            Err(Error::NotRead { .. }) if not_yet(&name) => {}
            Err(refusal) => panic!("{name}: {refusal}"),
        }
    }
    assert_eq!(decoded, 31);
}

#[test]
fn every_file_has_one_expected_hash() {
    let (reference, four) = (hashes("expected.sha256"), hashes("expected-four.sha256"));
    for name in files() {
        assert!(
            reference.contains_key(&name) != four.contains_key(&name),
            "{name} must be in expected.sha256 or expected-four.sha256, and not both"
        );
    }
    for name in reference.keys().chain(four.keys()) {
        assert!(
            Path::new(CORPUS).join(name).exists(),
            "{name} has a hash and no file"
        );
    }
}

#[test]
fn the_second_oracle_gives_the_reference_pixels() {
    let differs: Vec<String> = hashes("expected.sha256")
        .into_iter()
        .filter(|(name, expected)| oracle(name) != *expected)
        .map(|(name, _)| name)
        .collect();
    assert_eq!(differs, ORACLE_DIFFERS);
}

/// The four-channel files have no `djpeg` reference, so the second oracle's pixels are the expected ones.
/// `KENTO_JPEG_BLESS=1` writes them.
#[test]
fn the_four_channel_files_decode_as_the_second_oracle_decodes_them() {
    let made: BTreeMap<String, String> = files()
        .into_iter()
        .filter(|name| name.starts_with("cmyk") || name.starts_with("ycck"))
        .map(|name| (oracle(&name), name))
        .map(|(hash, name)| (name, hash))
        .collect();
    if std::env::var_os("KENTO_JPEG_BLESS").is_some() {
        let text: String = made
            .iter()
            .map(|(name, hash)| format!("{hash}  {name}\n"))
            .collect();
        fs::write(Path::new(CORPUS).join("expected-four.sha256"), text).unwrap();
    }
    assert_eq!(made, hashes("expected-four.sha256"));
}
