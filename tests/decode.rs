//! Decoding files built or damaged a byte at a time: what is refused, where, and in what words.

use std::fs;
use std::path::Path;

use kento_jpeg::{Error, Jpeg, Limits, open};
use writer::{block, file, frame, quant, scan, segment, tables};

#[path = "support/writer.rs"]
mod writer;

const ANY: Limits = Limits {
    most_side: u32::MAX,
    most_pixels: u64::MAX,
};

fn decode(file: &[u8]) -> Result<Vec<u8>, Error> {
    open(file, ANY).and_then(Jpeg::decode)
}

/// The message a file is refused with.
fn refusal(file: &[u8]) -> String {
    match decode(file) {
        Ok(_) => panic!("it was decoded"),
        Err(refusal) => refusal.to_string(),
    }
}

fn corpus(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    fs::read(folder.join(name)).unwrap()
}

/// The offset of the first marker with this code, or a later one, `skip` of them on.
fn marker(file: &[u8], code: u8, skip: usize) -> usize {
    let mut found = (0..file.len() - 1).filter(|&at| file[at..at + 2] == [0xFF, code]);
    found.nth(skip).unwrap()
}

const ONES: [u16; 64] = [1; 64];

/// A file with a grey frame of 8 × 8, tables, and these parts after them.
fn grey_with(parts: &[Vec<u8>]) -> Vec<u8> {
    let head = [quant(0, &ONES), frame(8, 8, &[(1, 1, 1, 0)]), tables()];
    file(&[&head[..], parts].concat())
}

/// A scan header for the grey channel through these tables, then this data.
fn raw_scan(data: &[u8]) -> Vec<u8> {
    [segment(0xDA, &[1, 1, 0, 0, 63, 0]), data.to_vec()].concat()
}

/// Data of these codes, each a value and its length in bits, padded with ones.
fn data(codes: &[(u32, u32)]) -> Vec<u8> {
    let mut bits: Vec<u32> = codes
        .iter()
        .flat_map(|&(value, length)| (0..length).rev().map(move |bit| value >> bit & 1))
        .collect();
    bits.resize(bits.len().next_multiple_of(8), 1);
    bits.chunks(8)
        .map(|byte| byte.iter().fold(0, |value, bit| value << 1 | *bit as u8))
        .collect()
}

#[test]
fn a_grey_block_decodes_to_grey() {
    let file = grey_with(&[scan(&[1], &[(0, block(&[(0, 0, 80)]))])]);
    assert_eq!(decode(&file), Ok(vec![138; 8 * 8 * 3]));
}

#[test]
fn restart_markers_must_be_there_and_in_order() {
    let whole = corpus("444-restart-1.jpg");
    assert!(decode(&whole).is_ok());
    let third = marker(&whole, 0xD2, 0);
    let refused = |number: u8, at: usize| {
        format!(
            "it is damaged: restart marker {number} is missing from a scan or out of order (byte {at})"
        )
    };
    let mut wrong = whole.clone();
    wrong[third + 1] = 0xD3;
    assert_eq!(refusal(&wrong), refused(2, third));
    // left out, the next block's data follows
    let missing = [&whole[..third], &whole[third + 2..]].concat();
    assert!(
        refusal(&missing).contains("a scan's data goes on after its last block"),
        "{}",
        refusal(&missing)
    );
    // left out with the block after it, the next marker is the wrong one
    let fourth = marker(&whole, 0xD3, 0);
    let skipped = [&whole[..third], &whole[fourth..]].concat();
    assert_eq!(refusal(&skipped), refused(2, third));
    // any marker may have 0xFF bytes before it
    let filled = [&whole[..third], &[0xFF, 0xFF], &whole[third..]].concat();
    assert_eq!(decode(&filled), decode(&whole));
    // and a marker where the file declares none ends the data
    let interval = marker(&whole, 0xDD, 0);
    let undeclared = [&whole[..interval], &whole[interval + 6..]].concat();
    let first = marker(&undeclared, 0xD0, 0);
    assert_eq!(
        refusal(&undeclared),
        format!("it is damaged: a scan's data ends before its last block (byte {first})")
    );
}

#[test]
fn a_scan_cut_anywhere_is_refused() {
    for name in ["17x17-444.jpg", "3x3-grey.jpg"] {
        let whole = corpus(name);
        assert!(decode(&whole).is_ok());
        for length in marker(&whole, 0xDA, 0)..whole.len() - 2 {
            let cut = [&whole[..length], &[0xFF, 0xD9]].concat();
            assert!(
                matches!(
                    decode(&cut),
                    Err(Error::Damaged { .. } | Error::CutShort { .. })
                ),
                "{name} cut to {length}"
            );
        }
    }
}

#[test]
fn a_damaged_byte_gives_pixels_or_a_refusal_and_never_a_panic() {
    for name in [
        "7x5-444.jpg",
        "444-dqt-between.jpg",
        "8x8-420-progressive.jpg",
    ] {
        let whole = corpus(name);
        // a changed size may be any, so the limits keep it near this one
        let limits = Limits {
            most_side: 1000,
            most_pixels: 100_000,
        };
        for at in 0..whole.len() {
            for change in [0x01, 0x10, 0x80, 0xFF] {
                let mut damaged = whole.clone();
                damaged[at] ^= change;
                if let Ok(jpeg) = open(&damaged, limits) {
                    let pixels = jpeg.width() * jpeg.height();
                    if let Ok(rgb) = jpeg.decode() {
                        assert_eq!(rgb.len(), 3 * pixels as usize, "{name}, byte {at}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_scans_data_that_breaks_the_rules_is_refused() {
    let at = marker(&grey_with(&[raw_scan(&[])]), 0xDA, 0) + 10;
    let refused = |codes: &[(u32, u32)]| refusal(&grey_with(&[raw_scan(&data(codes))]));
    let message = |why: &str, byte: usize| format!("it is damaged: {why} (byte {})", at + byte);
    // the writer's tables: a DC symbol is its own number in 5 bits, and an AC symbol in 9
    let (dc_zero, end, zeros) = ((0, 5), (0, 9), (0xF0, 9));
    assert!(decode(&grey_with(&[raw_scan(&data(&[dc_zero, end]))])).is_ok());
    assert_eq!(
        refused(&[(0b11110, 5)]),
        message("a scan's data has a code its Huffman table doesn't", 0)
    );
    assert_eq!(
        refused(&[dc_zero, (0x20, 9)]),
        message(
            "a scan's data has a code that means nothing in a sequential file",
            1
        )
    );
    // 48 zeros and then 16 more, which is one past the last
    assert_eq!(
        refused(&[dc_zero, zeros, zeros, zeros, zeros]),
        message("a block has coefficients past its 64th", 5)
    );
    // 48 zeros, 15 more, and a coefficient
    assert_eq!(
        refused(&[dc_zero, zeros, zeros, zeros, (0xF1, 9), (0, 1)]),
        message("a block has coefficients past its 64th", 5)
    );
    assert_eq!(
        refused(&[dc_zero, (0, 3)]),
        message("a scan's data ends before its last block", 1)
    );
    assert_eq!(
        refused(&[dc_zero, end, (0, 8)]),
        message("a scan's data goes on after its last block", 2)
    );
}

#[test]
fn a_run_of_zeros_may_end_on_the_last_coefficient() {
    // coefficients 1 to 47 zero but for the last, then sixteen zeros, 48 to 63, with no end of block
    let codes = [(0, 5), (0xF0, 9), (0xF0, 9), (0xE1, 9), (1, 1), (0xF0, 9)];
    let run = decode(&grey_with(&[raw_scan(&data(&codes))]));
    let mut coefficients = block(&[]);
    coefficients[writer::ZIGZAG[47]] = 1;
    assert_eq!(run, decode(&grey_with(&[scan(&[1], &[(0, coefficients)])])));
    assert!(run.is_ok());
}

#[test]
fn a_dc_coefficient_past_16_bits_is_refused() {
    // with a table of zeros every block is flat, whatever its coefficients
    let blocks = |values: &[i32]| {
        let blocks: Vec<_> = values
            .iter()
            .map(|&value| (0, block(&[(0, 0, value)])))
            .collect();
        file(&[
            quant(0, &[0; 64]),
            frame(8 * values.len() as u16, 8, &[(1, 1, 1, 0)]),
            tables(),
            scan(&[1], &blocks),
        ])
    };
    assert_eq!(decode(&blocks(&[30_000, 32_767])), Ok(vec![128; 16 * 24]));
    assert!(
        refusal(&blocks(&[30_000, 32_768])).contains("a block's DC coefficient is past 16 bits")
    );
    assert!(decode(&blocks(&[-30_000, -32_768])).is_ok());
    assert!(refusal(&blocks(&[-30_000, -32_769])).contains("past 16 bits"));
}

#[test]
fn a_block_outside_the_picture_is_read_and_not_transformed() {
    // 4:4:4 with every channel doubled across, 8 pixels wide: the second block of each pair is off the picture
    let picture = |off: i32| {
        let blocks: Vec<_> = (0..3)
            .flat_map(|channel| [(channel, block(&[])), (channel, block(&[(0, 0, off)]))])
            .collect();
        file(&[
            quant(0, &ONES),
            frame(8, 8, &[(1, 2, 1, 0), (2, 2, 1, 0), (3, 2, 1, 0)]),
            tables(),
            scan(&[1, 2, 3], &blocks),
        ])
    };
    // 9,000 is out of range in the picture, and has no pixel here
    assert_eq!(decode(&picture(9000)), Ok(vec![128; 192]));
}

#[test]
fn segments_after_the_first_scan_are_checked() {
    let one = || scan(&[1], &[(0, block(&[]))]);
    let scanned = |parts: &[Vec<u8>]| grey_with(&[&[one()], parts].concat());
    let after = scanned(&[]).len() - 2;
    let cases: [(Vec<Vec<u8>>, &str); 5] = [
        (
            vec![one()],
            "it is damaged: a scan codes coefficients an earlier scan coded",
        ),
        (
            vec![frame(8, 8, &[(1, 1, 1, 0)])],
            "it is damaged: it has a second frame header",
        ),
        (
            vec![vec![0xFF, 0xD0]],
            "it is damaged: it has a restart marker outside a scan",
        ),
        (
            vec![vec![0xFF, 0xFF, 0x00]],
            "it is damaged: there is a stuffed zero byte outside a scan",
        ),
        (
            vec![segment(0xDC, &[0, 8])],
            "its height comes after the first scan, in a DNL segment, which is not read",
        ),
    ];
    for (parts, message) in cases {
        assert_eq!(
            refusal(&scanned(&parts)),
            format!("{message} (byte {after})")
        );
    }
    let past = scanned(&[segment(0xDB, &[0x04])]);
    assert!(refusal(&past).contains("a quantisation table is numbered 4, past the fourth"));
    assert!(decode(&scanned(&[segment(0xFE, b"a comment"), quant(1, &ONES)])).is_ok());
    // an end-of-image marker that isn't the file's end
    let twice = [scanned(&[]), scanned(&[])].concat();
    assert_eq!(
        refusal(&twice),
        format!(
            "it has bytes after its end-of-image marker (byte {})",
            after + 2
        )
    );
}

#[test]
fn a_file_that_leaves_a_channel_out_is_refused() {
    let whole = corpus("444-dqt-between.jpg");
    let last = marker(&whole, 0xDA, 2);
    let without = [&whole[..last], &[0xFF, 0xD9]].concat();
    assert_eq!(
        refusal(&without),
        format!(
            "it is cut short: it ends before its scans have coded every coefficient (byte {last})"
        )
    );
}

#[test]
fn a_progressive_files_scans_are_checked_before_it_is_refused() {
    let whole = corpus("8x8-420-progressive.jpg");
    assert_eq!(
        refusal(&whole),
        "it is a progressive JPEG, which is not read (byte 158)"
    );
    let last = (0..).map_while(|skip| {
        (0..whole.len() - 1)
            .filter(|&at| whole[at..at + 2] == [0xFF, 0xDA])
            .nth(skip)
    });
    let last = last.last().unwrap();
    let unfinished = [&whole[..last], &[0xFF, 0xD9]].concat();
    assert!(refusal(&unfinished).contains("before its scans have coded every coefficient"));
}

#[test]
fn a_picture_past_all_memory_is_refused() {
    // 65,535 a side at 4:4:4 takes 12.9 GB: past what a 32-bit machine can address, and no work on any other,
    // since its data ends at once
    let huge = file(&[
        quant(0, &ONES),
        frame(65_535, 65_535, &[(1, 1, 1, 0), (2, 1, 1, 0), (3, 1, 1, 0)]),
        tables(),
        scan(&[1, 2, 3], &[]),
    ]);
    let refused = decode(&huge);
    if cfg!(target_pointer_width = "32") {
        assert!(
            matches!(refused, Err(Error::TooMuchWork { .. })),
            "{refused:?}"
        );
    } else {
        assert!(
            matches!(
                refused,
                Err(Error::Damaged { .. } | Error::TooMuchWork { .. })
            ),
            "{refused:?}"
        );
    }
}
