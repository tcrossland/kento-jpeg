//! Times decoding where a file asks for the most work and memory, for docs/architecture.md's figures.
//!
//!     cargo run --release --example worst_case -- [<file.jpg>...]
//!
//! With no files it makes one: 150 megapixels at 4:4:4, 12,000 by 12,500, progressive, in the most scans a file may
//! have. Every coefficient is 0, so the file is under a megabyte: the most work for its length. Run it under
//! `/usr/bin/time -l` (macOS) or `-v` (Linux) for the most memory it held, which includes the file.

use std::time::Instant;

use kento_jpeg::{Limits, MOST_SCANS, open};
use writer::{Writer, file, frame_of, quant, segment};

#[path = "../tests/support/writer.rs"]
mod writer;

const SIDE: (u16, u16) = (12_000, 12_500);

/// A scan of the channels with these ids: its band, the bits it takes it from and to, and its data.
fn scan(ids: &[u8], band: (u8, u8), high: u8, low: u8, data: Writer) -> Vec<u8> {
    let channels = ids.iter().flat_map(|&id| [id, 0]);
    let body: Vec<u8> = [ids.len() as u8]
        .into_iter()
        .chain(channels)
        .chain([band.0, band.1, high << 4 | low])
        .collect();
    [segment(0xDA, &body), data.bytes()].concat()
}

/// An empty picture in `MOST_SCANS` scans. A scan of later bits looks at every coefficient of its band in every block
/// for one that isn't 0, so after the DC each channel's AC goes over and over the widest bands that fill the count: a
/// first pass to bit 13 and a scan for each bit after it.
fn made() -> Vec<u8> {
    // one DC code, of one bit, for a difference of 0, and 15 AC codes of 4 bits, for runs of 1 to 32,767 blocks
    let mut dc = vec![0x00, 1];
    dc.extend([0; 15]);
    dc.push(0);
    let mut ac = vec![0x10, 0, 0, 0, 15];
    ac.extend([0; 12]);
    ac.extend((0..15).map(|bits| bits << 4));

    let blocks = usize::from(SIDE.0).div_ceil(8) * usize::from(SIDE.1).div_ceil(8);
    let mut parts = vec![
        quant(0, &[1; 64]),
        frame_of(
            0xC2,
            SIDE.0,
            SIDE.1,
            &[(1, 1, 1, 0), (2, 1, 1, 0), (3, 1, 1, 0)],
        ),
        segment(0xC4, &dc),
        segment(0xC4, &ac),
    ];
    let mut zeros = Writer::default();
    for _ in 0..3 * blocks {
        zeros.put(0, 1);
    }
    parts.push(scan(&[1, 2, 3], (0, 0), 0, 0, zeros));
    let empty = || {
        let mut data = Writer::default();
        let mut left = blocks as u32;
        while left > 0 {
            let run = left.min(32_767);
            data.put(run.ilog2(), 4);
            data.put(run - (1 << run.ilog2()), run.ilog2());
            left -= run;
        }
        data
    };
    // seven bands of 14 scans make 98, and the DC scan 99; a band cut in two makes the last
    let bands = [
        (1, (1, 21)),
        (1, (22, 42)),
        (1, (43, 63)),
        (2, (1, 32)),
        (2, (33, 63)),
        (3, (1, 32)),
        (3, (33, 62)),
    ];
    for (id, band) in bands {
        parts.push(scan(&[id], band, 0, 13, empty()));
        for low in (0..13).rev() {
            parts.push(scan(&[id], band, low + 1, low, empty()));
        }
    }
    parts.push(scan(&[3], (63, 63), 0, 0, empty()));
    assert_eq!(parts.len() - 4, MOST_SCANS as usize);
    file(&parts)
}

fn time(name: &str, file: &[u8]) {
    let any = Limits {
        most_side: u32::MAX,
        most_pixels: u64::MAX,
    };
    let start = Instant::now();
    let jpeg = open(file, any).expect("a file that opens");
    let (width, height) = (jpeg.width(), jpeg.height());
    let rgb = jpeg.decode().expect("a file that decodes");
    let taken = start.elapsed();
    println!(
        "{width} × {height}, {} bytes in and {} out, {} ms: {name}",
        file.len(),
        rgb.len(),
        taken.as_millis()
    );
}

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        time("made, in the most scans", &made());
    }
    for path in files {
        let file = std::fs::read(&path).expect("a file to read");
        time(&path, &file);
    }
}
