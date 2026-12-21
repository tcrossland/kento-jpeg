//! Decoding files built or damaged a byte at a time: what is refused, where, and in what words.

use std::fs;
use std::path::Path;

use kento_jpeg::{Error, Jpeg, Limits, open};
use writer::{block, file, frame, frame_of, grey, quant, scan, segment, tables};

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
            "a scan's data has a code that means nothing in its kind of scan",
            1
        )
    );
    // 48 zeros and then 16 more, which is one past the last
    assert_eq!(
        refused(&[dc_zero, zeros, zeros, zeros, zeros]),
        message("a block has coefficients past the last its scan codes", 5)
    );
    // 48 zeros, 15 more, and a coefficient
    assert_eq!(
        refused(&[dc_zero, zeros, zeros, zeros, (0xF1, 9), (0, 1)]),
        message("a block has coefficients past the last its scan codes", 5)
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
    // nor does 20,000, past the bound on a coefficient, which is checked apart from the transform
    assert_eq!(decode(&picture(20_000)), Ok(vec![128; 192]));
    let inside = file(&[
        quant(0, &ONES),
        frame(8, 8, &[(1, 1, 1, 0), (2, 1, 1, 0), (3, 1, 1, 0)]),
        tables(),
        scan(
            &[1, 2, 3],
            &[
                (0, block(&[(0, 0, 20_000)])),
                (1, block(&[])),
                (2, block(&[])),
            ],
        ),
    ]);
    assert!(
        refusal(&inside).contains("a block has a coefficient past ±16,383 once it is dequantised")
    );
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
fn a_progressive_file_left_unfinished_is_refused() {
    let whole = corpus("8x8-420-progressive.jpg");
    assert!(decode(&whole).is_ok());
    let scans = whole.windows(2).filter(|pair| pair == &[0xFF, 0xDA]);
    let last = marker(&whole, 0xDA, scans.count() - 1);
    let unfinished = [&whole[..last], &[0xFF, 0xD9]].concat();
    assert_eq!(
        refusal(&unfinished),
        format!(
            "it is cut short: it ends before its scans have coded every coefficient (byte {last})"
        )
    );
}

#[test]
fn a_progressive_channel_keeps_the_quantisation_tables_of_its_first_scan() {
    // new tables after the first scan, which codes every channel's DC: `djpeg` gives the same pixels too
    let whole = corpus("444-progressive.jpg");
    let second = marker(&whole, 0xDA, 1);
    let tables = [quant(0, &[99; 64]), quant(1, &[7; 64])].concat();
    let changed = [&whole[..second], &tables, &whole[second..]].concat();
    assert_eq!(decode(&changed), decode(&whole));
}

/// A scan of a progressive file's one channel: the first and last coefficient it codes, the bits it takes them
/// from and to, and its data.
type Pass<'a> = ([u8; 4], &'a [(u32, u32)]);

/// A progressive file with one grey channel, `across` blocks wide, and these scans. The last is at the byte given.
fn passes(across: u16, before: &[Vec<u8>], scans: &[Pass<'_>]) -> (Vec<u8>, usize) {
    passes_over((across, 1), before, scans)
}

/// As `passes`, with this many blocks across and down.
fn passes_over(
    (across, down): (u16, u16),
    before: &[Vec<u8>],
    scans: &[Pass<'_>],
) -> (Vec<u8>, usize) {
    let head = [
        quant(0, &ONES),
        frame_of(0xC2, 8 * across, 8 * down, &[(1, 1, 1, 0)]),
        tables(),
    ];
    let scans: Vec<Vec<u8>> = scans
        .iter()
        .map(|&([first, last, high, low], codes)| {
            let header = segment(0xDA, &[1, 1, 0, first, last, high << 4 | low]);
            let stuffed = data(codes)
                .into_iter()
                .flat_map(|byte| [byte, 0].into_iter().take(1 + usize::from(byte == 0xFF)));
            header.into_iter().chain(stuffed).collect()
        })
        .collect();
    let file = file(&[&head[..], before, &scans].concat());
    let last = marker(&file, 0xDA, scans.len() - 1);
    (file, last)
}

/// An AC symbol, as `tables` codes it.
fn ac(zeros: u32, size: u32) -> (u32, u32) {
    (zeros << 4 | size, 9)
}

/// A DC scan of one block, whole and 0.
const NO_DC: Pass<'_> = ([0, 0, 0, 0], &[(0, 5)]);

#[test]
fn refining_scans_add_a_bit_at_a_time() {
    // DC: 5 down to bit 1 is 2, then its last bit. AC 1: 3 down to bit 1 is 1, then a bit; AC 2: -1 comes new in the
    // last scan, and AC 63 too, after a run of zeros that passes over neither of the first two
    let (made, _) = passes(
        1,
        &[],
        &[
            ([0, 0, 0, 1], &[(2, 5), (0b10, 2)]),
            ([1, 63, 0, 1], &[ac(0, 1), (1, 1), ac(0, 0)]),
            ([0, 0, 1, 0], &[(1, 1)]),
            (
                [1, 63, 1, 0],
                &[
                    // -1 after no zeros, with the bit of AC 1 between
                    ac(0, 1),
                    (0, 1),
                    (1, 1),
                    ac(15, 0),
                    ac(15, 0),
                    ac(15, 0),
                    // 60 zeros lie between AC 2 and AC 63: 48 above and 12 here
                    ac(12, 1),
                    (1, 1),
                ],
            ),
        ],
    );
    let values = block(&[(0, 0, 5), (0, 1, 3), (1, 0, -1), (7, 7, 1)]);
    assert_eq!(decode(&made), decode(&grey(1, &ONES, &[values])));
    assert!(decode(&made).is_ok());
}

#[test]
fn runs_of_blocks_end_with_their_scan_or_interval() {
    let dc = ([0, 0, 0, 0], &[(0, 5); 6][..]);
    // of six blocks: a run of two, one block with a value, and a run of three
    let good = [
        ac(1, 0),
        (0, 1),
        ac(0, 1),
        (1, 1),
        ac(0, 0),
        ac(1, 0),
        (1, 1),
    ];
    let (made, _) = passes(6, &[], &[dc, ([1, 63, 0, 0], &good)]);
    let (none, one) = (block(&[]), block(&[(0, 1, 1)]));
    let same = grey(6, &ONES, &[none, none, one, none, none, none]);
    assert_eq!(decode(&made), decode(&same));
    // a run of seven
    let (long, _) = passes(6, &[], &[dc, ([1, 63, 0, 0], &[ac(2, 0), (3, 2)])]);
    let message =
        "it is damaged: a run of blocks goes past the end of its scan or of its restart interval";
    assert!(refusal(&long).starts_with(message));
    // a run of three where a restart marker is due after two blocks. The DC scan needs its own, so it comes first
    let restart = segment(0xDD, &[0, 2]);
    let one_interval = [data(&[ac(1, 0), (1, 1)]), vec![0xFF, 0xD0]].concat();
    let (dc_only, _) = passes(6, &[], &[dc]);
    let end = dc_only.len() - 2;
    let scan = segment(0xDA, &[1, 1, 0, 1, 63, 0]);
    let cut = [
        &dc_only[..end],
        &restart,
        &scan,
        &one_interval,
        &[0xFF, 0xD9],
    ]
    .concat();
    assert!(refusal(&cut).starts_with(message));
}

#[test]
fn a_run_of_blocks_in_a_refining_scan_still_holds_their_later_bits() {
    let dc = ([0, 0, 0, 0], &[(0, 5); 4][..]);
    // AC 1 of the blocks down to bit 1: 1, -1, 0 and -1
    let first = [
        (ac(0, 1), Some((1, 1))),
        (ac(0, 1), Some((0, 1))),
        (ac(0, 0), None),
        (ac(0, 1), Some((0, 1))),
    ];
    let first: Vec<(u32, u32)> = first
        .into_iter()
        .flat_map(|(code, sign)| match sign {
            Some(sign) => vec![code, sign, ac(0, 0)],
            None => vec![code],
        })
        .collect();
    // a run of all four blocks, then a bit for each of the three values
    let bits = [ac(2, 0), (0, 2), (1, 1), (1, 1), (0, 1)];
    let (made, _) = passes(
        4,
        &[],
        &[dc, ([1, 63, 0, 1], &first), ([1, 63, 1, 0], &bits)],
    );
    let same = [3, -3, 0, -2].map(|value| block(&[(0, 1, value)]));
    assert!(decode(&made).is_ok());
    assert_eq!(decode(&made), decode(&grey(4, &ONES, &same)));
}

#[test]
fn a_progressive_scans_data_that_breaks_the_rules_is_refused() {
    let first = |low: u8| -> Pass<'static> { ([1, 5, 0, low], &[(1, 9), (1, 1), (0, 9)]) };
    let past = "a block has coefficients past the last its scan codes";
    let nothing = "a scan's data has a code that means nothing in its kind of scan";
    let sixteen = "a block has an AC coefficient past 16 bits";
    let most = (0x7FFF, 15);
    let cases: [(&[Pass<'_>], &str); 9] = [
        (&[NO_DC, ([1, 5, 0, 0], &[ac(5, 1), (1, 1)])], past),
        (&[NO_DC, ([1, 5, 0, 0], &[ac(15, 0)])], past),
        // in a refining scan AC 1 isn't a zero to count, so five zeros are one too many
        (
            &[NO_DC, first(1), ([1, 5, 1, 0], &[ac(4, 1), (1, 1), (0, 1)])],
            past,
        ),
        (
            &[NO_DC, first(1), ([1, 5, 1, 0], &[ac(15, 0), (0, 1)])],
            past,
        ),
        (
            &[NO_DC, first(1), ([1, 5, 1, 0], &[ac(0, 2), (3, 2)])],
            nothing,
        ),
        (
            &[NO_DC, ([1, 5, 0, 1], &[ac(0, 15), most, (0, 9)])],
            sixteen,
        ),
        // -4 at bit 13 is -32,768, and a bit takes it further
        (
            &[
                NO_DC,
                ([1, 5, 0, 13], &[ac(0, 3), (3, 3), (0, 9)]),
                ([1, 5, 13, 12], &[(0, 9), (1, 1)]),
            ],
            sixteen,
        ),
        (
            &[([0, 0, 0, 1], &[(15, 5), most])],
            "a block's DC coefficient is past 16 bits",
        ),
        (
            &[NO_DC, ([1, 5, 0, 0], &[])],
            "a scan's data ends before its last block",
        ),
    ];
    for (scans, message) in cases {
        let (file, _) = passes(1, &[], scans);
        let refused = refusal(&file);
        assert!(
            refused.starts_with(&format!("it is damaged: {message} (")),
            "{refused}"
        );
    }
}

#[test]
fn a_progressive_block_out_of_range_is_placed_at_its_channels_last_scan() {
    let ac_scan = ([1, 63, 0, 0], &[ac(0, 0)][..]);
    let (file, last) = passes(1, &[], &[([0, 0, 0, 0], &[(14, 5), (0x3FFF, 14)]), ac_scan]);
    assert_eq!(
        refusal(&file),
        format!(
            "it is damaged: a block's values pass ±16,383 half way through its inverse transform (byte {last})"
        )
    );
}

#[test]
fn the_longest_runs_of_empty_blocks_end_where_they_should() {
    // a run of each length code from 10 to 14, one block longer than its least, then a block with AC 1; and a run
    // of what is left
    let (across, down) = (256, 125);
    let mut blocks = Vec::new();
    let mut codes = Vec::new();
    for size in 10..=14 {
        blocks.resize(blocks.len() + (1 << size) + 1, block(&[]));
        blocks.push(block(&[(0, 1, 1)]));
        codes.extend([ac(size, 0), (1, size), ac(0, 1), (1, 1), ac(0, 0)]);
    }
    let left = across * down - blocks.len();
    codes.extend([
        ac(left.ilog2(), 0),
        (left as u32 - (1 << left.ilog2()), left.ilog2()),
    ]);
    blocks.resize(across * down, block(&[]));

    let same = decode(&grey(across, &ONES, &blocks));
    assert!(same.is_ok());
    let dc = vec![(0, 5); across * down];
    // the first time the band is coded, and when a later bit of it is, after a scan of nothing
    let nothing = [ac(14, 0), ((across * down) as u32 - (1 << 14), 14)];
    let first = [([0, 0, 0, 0], &dc[..]), ([1, 63, 0, 0], &codes[..])];
    let later = [
        ([0, 0, 0, 0], &dc[..]),
        ([1, 63, 0, 1], &nothing[..]),
        ([1, 63, 1, 0], &codes[..]),
    ];
    for scans in [&first[..], &later[..]] {
        let (made, _) = passes_over((across as u16, down as u16), &[], scans);
        assert!(decode(&made) == same, "the pixels differ");
    }
}

#[test]
fn a_file_may_have_the_most_scans_and_no_more() {
    // DC, then each AC coefficient alone: the first `twice` of them in two scans, a first pass and its last bit
    let of = |twice: u8| {
        let end = [ac(0, 0)];
        let bands = (1..=63).flat_map(|place| match place <= twice {
            true => vec![[place, place, 0, 1], [place, place, 1, 0]],
            false => vec![[place, place, 0, 0]],
        });
        let bands: Vec<Pass<'_>> = bands.map(|band| (band, &end[..])).collect();
        passes(1, &[], &[&[NO_DC][..], &bands].concat())
    };
    let most = kento_jpeg::MOST_SCANS as u8;
    let (within, _) = of(most - 64);
    assert_eq!(decode(&within), Ok(vec![128; 8 * 8 * 3]));
    let (past, last) = of(most - 63);
    assert_eq!(
        refusal(&past),
        format!("it would take too much work: it has more than 100 scans (byte {last})")
    );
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
