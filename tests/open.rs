//! `open` on real files: every file of the corpus opens with its size, and every file of `tests/refused/` is
//! refused, by `open` or by decoding it, with the message `expected.txt` holds for it.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use kento_jpeg::{Error, Jpeg, Limits, open};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/corpus");
const REFUSED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/refused");

/// Limits no JPEG is over: its sides are 16-bit.
const ANY: Limits = Limits {
    most_side: u32::MAX,
    most_pixels: u64::MAX,
};

/// The JPEG files of a folder, by name, with their bytes.
fn files(folder: &str) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".jpg"))
        .map(|name| {
            let bytes = fs::read(Path::new(folder).join(&name)).unwrap();
            (name, bytes)
        })
        .collect()
}

#[test]
fn every_file_of_the_corpus_opens_with_its_size() {
    let corpus = files(CORPUS);
    assert!(corpus.len() > 90);
    for (name, file) in corpus {
        let jpeg = open(&file, ANY).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut oracle = JpegDecoder::new(ZCursor::new(&file));
        oracle.decode_headers().unwrap();
        let (width, height) = oracle.dimensions().unwrap();
        assert_eq!(
            (jpeg.width() as usize, jpeg.height() as usize),
            (width, height),
            "{name}"
        );
    }
}

/// `KENTO_JPEG_BLESS=1` writes the messages; read what changed before committing it.
#[test]
fn every_file_to_refuse_is_refused_in_the_words_expected() {
    let made: String = files(REFUSED)
        .iter()
        .map(
            |(name, file)| match open(file, ANY).and_then(Jpeg::decode) {
                Ok(_) => panic!("{name} was decoded"),
                Err(refusal) => format!("{name}: {refusal}\n"),
            },
        )
        .collect();
    let expected = Path::new(REFUSED).join("expected.txt");
    if std::env::var_os("KENTO_JPEG_BLESS").is_some() {
        fs::write(&expected, &made).unwrap();
    }
    assert_eq!(made, fs::read_to_string(&expected).unwrap());
}

#[test]
fn a_picture_over_the_limits_is_too_large() {
    let file = fs::read(Path::new(CORPUS).join("great-wave.jpg")).unwrap();
    let within = |most_side, most_pixels| {
        open(
            &file,
            Limits {
                most_side,
                most_pixels,
            },
        )
        .map(|_| ())
    };
    let too_large = Err(Error::TooLarge {
        width: 1200,
        height: 806,
        at: 156,
    });
    assert_eq!(within(1200, 967_200), Ok(()));
    assert_eq!(within(1199, 967_200), too_large);
    assert_eq!(within(1200, 967_199), too_large);
    // the height is checked against the side too
    assert_eq!(
        within(805, u64::MAX).map_err(|e| e.to_string()),
        Err("it is 1200 × 806, over the limits it was opened with (byte 156)".into())
    );
}

#[test]
fn a_file_cut_anywhere_is_refused() {
    // every length of a small file, short of the whole: cut in its headers, in its scan, or in its last marker
    let file = fs::read(Path::new(CORPUS).join("17x17-420.jpg")).unwrap();
    for length in 0..file.len() {
        let refused = open(&file[..length], ANY).map(|_| ());
        assert!(
            matches!(refused, Err(Error::NotJpeg | Error::CutShort { .. })),
            "{length}: {refused:?}"
        );
    }
    assert!(open(&file, ANY).is_ok());
}
