//! Makes the test files whose blocks are chosen a coefficient at a time, which no encoder will write: `cargo run
//! --example make_blocks`. It writes them into `tests/corpus/` and `tests/refused/`, the same bytes each run; the
//! README in each says what they are for.

use std::fs;
use std::path::Path;

use kento_jpeg::{Limits, open};
use writer::{Block, block, file, frame, grey, quant, scan, segment, tables};

#[path = "../tests/support/writer.rs"]
mod writer;

const ONES: [u16; 64] = [1; 64];

fn main() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let write = |name: &str, bytes: Vec<u8>| fs::write(tests.join(name), bytes).unwrap();
    // a grey picture of one block
    let one = |table: &[u16; 64], values: &[(usize, usize, i32)]| grey(1, table, &[block(values)]);

    // each bound of decision 9 in docs/plans/archive/decoder.md: a block that just meets it, and one just past
    write(
        "corpus/block-half-minus-16383.jpg",
        one(&ONES, &[(0, 0, -3791), (1, 0, 86), (2, 0, 215)]),
    );
    write(
        "refused/block-half-minus-16384.jpg",
        one(&ONES, &[(0, 0, -3667), (1, 0, 420), (2, 0, 183)]),
    );
    let high = [(0, 2, -650), (0, 3, 633), (3, 4, -718), (6, 4, 428)];
    write(
        "corpus/block-sample-511.jpg",
        one(&ONES, &[&high[..], &[(6, 7, 656)]].concat()),
    );
    let past_high = [(1, 3, 299), (2, 4, 282), (5, 6, 417), (7, 1, -890)];
    write(
        "refused/block-sample-512.jpg",
        one(&ONES, &[&past_high[..], &[(7, 5, 863)]].concat()),
    );
    let low = [(0, 7, -716), (1, 2, -59), (1, 4, 627), (1, 6, 794)];
    write(
        "corpus/block-sample-minus-512.jpg",
        one(&ONES, &[&low[..], &[(3, 1, 855)]].concat()),
    );
    let past_low = [(0, 2, 566), (1, 5, -899), (2, 2, -807), (4, 7, -715)];
    write(
        "refused/block-sample-minus-513.jpg",
        one(&ONES, &[&past_low[..], &[(5, 5, -510)]].concat()),
    );
    // no block just inside this bound decodes: its first pass goes past its own bound
    write(
        "refused/block-coefficient-16384.jpg",
        one(&[4; 64], &[(3, 2, 4096)]),
    );
    write(
        "refused/block-coefficient-minus-16384.jpg",
        one(&[4; 64], &[(3, 2, -4096)]),
    );

    write("corpus/blocks.jpg", blocks());
    write("corpus/444-dqt-between.jpg", tables_between_scans());
    write("refused/huffman-all-ones.jpg", all_ones());
}

/// Numbers from 0 up to `below`, the same ones each run: xorshift.
fn numbers() -> impl FnMut(i32) -> i32 {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    move |below| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        ((state >> 33) % below as u64) as i32
    }
}

/// 256 blocks, 16 to a row, of 1 to 64 coefficients up to a size that differs by block, every one in range.
fn blocks() -> Vec<u8> {
    let table: [u16; 64] = std::array::from_fn(|place| 1 + (place % 8 + place / 8) as u16);
    let limits = Limits {
        most_side: 8,
        most_pixels: 64,
    };
    let mut number = numbers();
    let mut kept: Vec<Block> = Vec::new();
    while kept.len() < 256 {
        let (count, size) = (1 + number(64), 1 + number(600));
        let mut block = [0; 64];
        for _ in 0..count {
            block[number(64) as usize] = number(2 * size + 1) - size;
        }
        if open(&grey(1, &table, &[block]), limits)
            .and_then(|jpeg| jpeg.decode())
            .is_ok()
        {
            kept.push(block);
        }
    }
    grey(16, &table, &kept)
}

/// 4:4:4 at 20 × 12, a scan a channel and not in the frame's order, every channel dequantised by table 0, and a
/// new table 0 after each scan.
fn tables_between_scans() -> Vec<u8> {
    let mut number = numbers();
    let mut six = || -> Vec<(usize, Block)> {
        (0..6)
            .map(|_| {
                let mut block = [0; 64];
                for place in [0, 1, 8, 9, 2, 16] {
                    block[place] = number(41) - 20;
                }
                (0, block)
            })
            .collect()
    };
    file(&[
        frame(20, 12, &[(1, 1, 1, 0), (2, 1, 1, 0), (3, 1, 1, 0)]),
        tables(),
        quant(0, &[7; 64]),
        scan(&[3], &six()),
        quant(0, &[19; 64]),
        scan(&[1], &six()),
        quant(0, &[11; 64]),
        scan(&[2], &six()),
        quant(0, &[1; 64]),
    ])
}

/// A grey block whose DC table has two codes of one bit, 0 and 1: the second is all ones.
fn all_ones() -> Vec<u8> {
    let mut dc = [0; 19];
    (dc[1], dc[18]) = (2, 1);
    file(&[
        quant(0, &ONES),
        frame(8, 8, &[(1, 1, 1, 0)]),
        tables(),
        segment(0xC4, &dc),
        scan(&[1], &[(0, block(&[]))]),
    ])
}
