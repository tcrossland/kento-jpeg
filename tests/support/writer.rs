//! A small JPEG writer for tests: files built from their coefficients, so a test can say what every block holds.
//! `examples/make_blocks.rs` makes the corpus's and the refusals' files of chosen blocks with it.

#![allow(
    dead_code,
    reason = "each program that includes this file uses a part of it"
)]

/// Where each coefficient in the order a file stores them goes in a block's rows.
pub const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// A block's coefficients in rows, before dequantising. A DC coefficient is the block's own, not the difference
/// the file stores.
pub type Block = [i32; 64];

/// A block with these coefficients, given by row and column, and zeros elsewhere.
pub fn block(values: &[(usize, usize, i32)]) -> Block {
    let mut block = [0; 64];
    for &(row, column, value) in values {
        block[row * 8 + column] = value;
    }
    block
}

/// A segment: its marker, its length and its body.
pub fn segment(code: u8, body: &[u8]) -> Vec<u8> {
    let length = u16::try_from(body.len() + 2).unwrap().to_be_bytes();
    [&[0xFF, code], &length[..], body].concat()
}

/// A DQT segment with one 16-bit table, given in rows.
pub fn quant(slot: u8, table: &[u16; 64]) -> Vec<u8> {
    let stored = ZIGZAG.iter().flat_map(|&place| table[place].to_be_bytes());
    let body: Vec<u8> = [0x10 | slot].into_iter().chain(stored).collect();
    segment(0xDB, &body)
}

/// An extended sequential frame header, for channels given as (id, h, v, quantisation table).
pub fn frame(width: u16, height: u16, channels: &[(u8, u8, u8, u8)]) -> Vec<u8> {
    frame_of(0xC1, width, height, channels)
}

/// A frame header with this marker: 0xC2 is progressive.
pub fn frame_of(code: u8, width: u16, height: u16, channels: &[(u8, u8, u8, u8)]) -> Vec<u8> {
    let mut body = vec![8];
    body.extend(height.to_be_bytes());
    body.extend(width.to_be_bytes());
    body.push(channels.len() as u8);
    for &(id, h, v, quant) in channels {
        body.extend([id, h << 4 | v, quant]);
    }
    segment(code, &body)
}

/// Huffman tables 0 that can code anything: DC symbols 0 to 15 in 5 bits each, and every AC symbol, 0 to 254 in 9
/// bits and 255 in 10.
pub fn tables() -> Vec<u8> {
    let (mut dc, mut ac) = ([0u8; 16], [0u8; 16]);
    dc[4] = 16;
    (ac[8], ac[9]) = (255, 1);
    let dc: Vec<u8> = [0x00].into_iter().chain(dc).chain(0..16).collect();
    let ac: Vec<u8> = [0x10].into_iter().chain(ac).chain(0..=255).collect();
    [segment(0xC4, &dc), segment(0xC4, &ac)].concat()
}

/// Bits, joined into scan data.
#[derive(Default)]
pub struct Writer {
    bits: Vec<bool>,
}

impl Writer {
    pub fn put(&mut self, value: u32, length: u32) {
        self.bits
            .extend((0..length).rev().map(|bit| value >> bit & 1 == 1));
    }

    /// The low bits of a signed value's stored form.
    pub fn value(&mut self, value: i32, size: u32) {
        let stored = if value < 0 {
            value + (1 << size) - 1
        } else {
            value
        };
        self.put(stored as u32, size);
    }

    fn dc(&mut self, difference: i32) {
        let size = 32 - difference.unsigned_abs().leading_zeros();
        assert!(size <= 15, "a DC difference of {difference}");
        self.put(size, 5);
        self.value(difference, size);
    }

    fn ac_symbol(&mut self, symbol: u8) {
        match symbol {
            255 => self.put(255 << 1, 10),
            _ => self.put(symbol.into(), 9),
        }
    }

    fn block(&mut self, last_dc: i32, block: &Block) {
        self.dc(block[0] - last_dc);
        let mut zeros = 0;
        for &place in &ZIGZAG[1..] {
            let value = block[place];
            if value == 0 {
                zeros += 1;
                continue;
            }
            while zeros > 15 {
                self.ac_symbol(0xF0);
                zeros -= 16;
            }
            let size = 32 - value.unsigned_abs().leading_zeros();
            assert!(size <= 15, "an AC coefficient of {value}");
            self.ac_symbol((zeros << 4) as u8 | size as u8);
            self.value(value, size);
            zeros = 0;
        }
        if zeros > 0 {
            self.ac_symbol(0);
        }
    }

    /// The bytes, padded with ones, and a zero stuffed after each 0xFF.
    pub fn bytes(mut self) -> Vec<u8> {
        while !self.bits.len().is_multiple_of(8) {
            self.bits.push(true);
        }
        self.bits
            .chunks(8)
            .map(|byte| {
                byte.iter()
                    .fold(0, |value, &bit| value << 1 | u8::from(bit))
            })
            .flat_map(|byte| [byte, 0].into_iter().take(1 + usize::from(byte == 0xFF)))
            .collect()
    }
}

/// A sequential scan through Huffman tables 0 of the channels with these ids, and its data: the blocks in the
/// order the scan stores them, each with its channel's place in `ids`.
pub fn scan(ids: &[u8], blocks: &[(usize, Block)]) -> Vec<u8> {
    let mut body = vec![ids.len() as u8];
    body.extend(ids.iter().flat_map(|&id| [id, 0]));
    body.extend([0, 63, 0]);
    let mut writer = Writer::default();
    let mut last_dc = vec![0; ids.len()];
    for (channel, block) in blocks {
        writer.block(last_dc[*channel], block);
        last_dc[*channel] = block[0];
    }
    [segment(0xDA, &body), writer.bytes()].concat()
}

/// A file of these parts, between a start-of-image and an end-of-image marker.
pub fn file(parts: &[Vec<u8>]) -> Vec<u8> {
    [&[0xFF, 0xD8][..], &parts.concat(), &[0xFF, 0xD9]].concat()
}

/// A grey picture of these blocks, `across` of them to a row, dequantised by this table.
pub fn grey(across: usize, table: &[u16; 64], blocks: &[Block]) -> Vec<u8> {
    let (width, height) = (8 * across, 8 * blocks.len().div_ceil(across));
    let blocks: Vec<(usize, Block)> = blocks.iter().map(|&block| (0, block)).collect();
    file(&[
        quant(0, table),
        frame(width as u16, height as u16, &[(1, 1, 1, 0)]),
        tables(),
        scan(&[1], &blocks),
    ])
}
