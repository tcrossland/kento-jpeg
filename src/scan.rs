//! A scan's data to its channels' samples, a row of units at a time.

use crate::bits::Bits;
use crate::error::{Error, Fault, damaged};
use crate::header::{Frame, Scan, Tables, code, segment};
use crate::huffman::{Ac, AcTable, Table};
use crate::idct;

/// Where each coefficient of the order the file stores them in goes in a block's rows, from the lowest frequency.
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// How many rows of each channel are kept from one row of units to the next, for upsampling: chroma of half the
/// height needs the row above its last, and the two rows of luma over that last row wait for the row below it.
pub(crate) const KEPT: usize = 2;

/// Some rows of one channel's samples, `stride` to a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Samples {
    /// The channel's index in the frame.
    pub channel: usize,
    pub stride: usize,
    /// The channel's row that follows the first `kept` rows held.
    pub top: usize,
    pub kept: usize,
    pub samples: Vec<u8>,
}

impl Samples {
    /// The first `width` samples of the channel's row `row`, which is one of those held.
    pub(crate) fn row(&self, row: usize, width: usize) -> &[u8] {
        &self.samples[(row + self.kept - self.top) * self.stride..][..width]
    }

    /// The channel's row after the last one held.
    pub(crate) fn end(&self) -> usize {
        self.top + self.samples.len() / self.stride - self.kept
    }

    /// The rows held but those kept from before.
    pub(crate) fn new_rows(&self) -> &[u8] {
        &self.samples[self.kept * self.stride..]
    }

    /// Moves the last `kept` rows to the front, and makes the rest room for the rows after them.
    fn advance(&mut self) {
        self.top = self.end();
        let kept = self.samples.len() - self.kept * self.stride;
        self.samples.copy_within(kept.., 0);
    }
}

/// One channel of a scan, made ready to decode.
struct Channel {
    dc: Table,
    ac: AcTable,
    /// Its quantisation table, in rows.
    quant: [u16; 64],
    /// How many blocks of it a unit holds, across and down.
    unit: (usize, usize),
    /// How many blocks of it the picture covers. A unit at the right or bottom edge may hold more, which are read
    /// and not turned to samples: libjpeg-turbo doesn't either (`decompress_onepass` in its `src/jdcoefct.c`).
    covers: (usize, usize),
}

/// Reads the data of a scan of a sequential file, which starts at byte `start`. `each` is given the scan's
/// channels' samples, in the scan's order, once for each row of the scan's units, from the top, with the last
/// `KEPT` rows of the row of units before. Returns the offset of the marker after the data.
///
/// Each channel is dequantised with the table in force now. A sequential file codes a channel in one scan, so
/// that is the table at its first scan, which libjpeg-turbo keeps (`latch_quant_tables` in its `src/jdinput.c`).
pub(crate) fn sequential(
    file: &[u8],
    start: usize,
    frame: &Frame,
    scan: &Scan,
    tables: &Tables,
    mut each: impl FnMut(&[Samples]),
) -> Result<usize, Error> {
    let alone = scan.components.len() == 1;
    let channels: Vec<Channel> = scan
        .components
        .iter()
        .map(|part| {
            let undefined = "header::scan refuses a scan whose tables aren't defined";
            let stored = tables.quant[frame.components[part.index].quant].expect(undefined);
            let mut quant = [0; 64];
            for (&place, step) in ZIGZAG.iter().zip(stored) {
                quant[usize::from(place)] = step;
            }
            Channel {
                dc: Table::of(tables.dc[part.dc].as_ref().expect(undefined)),
                ac: AcTable::of(tables.ac[part.ac].as_ref().expect(undefined)),
                quant,
                // a scan of one channel stores it a block at a time
                unit: if alone {
                    (1, 1)
                } else {
                    frame.unit(part.index)
                },
                covers: frame.covers(part.index),
            }
        })
        .collect();
    let (across, down) = if alone {
        channels[0].covers
    } else {
        frame.units()
    };
    let mut rows: Vec<Samples> = scan
        .components
        .iter()
        .zip(&channels)
        .map(|(part, channel)| {
            let stride = 8 * across * channel.unit.0;
            Samples {
                channel: part.index,
                stride,
                top: 0,
                kept: KEPT,
                samples: vec![0; (KEPT + 8 * channel.unit.1) * stride],
            }
        })
        .collect();

    let interval = usize::from(tables.restart);
    let mut bits = Bits::new(file, start);
    let mut last_dc = [0i32; 4];
    for unit in 0..across * down {
        if interval > 0 && unit > 0 && unit % interval == 0 {
            let number = ((unit / interval - 1) % 8) as u8;
            bits = Bits::new(file, restart(file, bits.finish()?, number)?);
            last_dc = [0; 4];
        }
        let (unit_x, unit_y) = (unit % across, unit / across);
        for ((channel, last_dc), rows) in channels.iter().zip(&mut last_dc).zip(&mut rows) {
            for index in 0..channel.unit.0 * channel.unit.1 {
                let (x, y) = (index % channel.unit.0, index / channel.unit.0);
                let before = bits;
                let coefficients =
                    block(channel, last_dc, &mut bits).map_err(|fault| bits.error(fault))?;
                let column = unit_x * channel.unit.0 + x;
                if column >= channel.covers.0 || unit_y * channel.unit.1 + y >= channel.covers.1 {
                    continue;
                }
                let samples = idct::samples(&coefficients, &channel.quant)
                    .map_err(|fault| before.error(fault))?;
                let stride = rows.stride;
                for (into, from) in rows.samples[(KEPT + 8 * y) * stride..]
                    .chunks_exact_mut(stride)
                    .zip(samples.as_chunks::<8>().0)
                {
                    into[8 * column..8 * column + 8].copy_from_slice(from);
                }
            }
        }
        if unit_x == across - 1 {
            each(&rows);
            rows.iter_mut().for_each(Samples::advance);
        }
    }
    bits.finish()
}

/// The coefficients of the next block, in rows. `last_dc` is the DC coefficient of the channel's last block,
/// which this block's is stored as the difference from.
#[inline]
fn block(channel: &Channel, last_dc: &mut i32, bits: &mut Bits<'_>) -> Result<[i16; 64], Fault> {
    let mut coefficients = [0i16; 64];
    bits.fill();
    let size = channel.dc.symbol(bits)?;
    *last_dc += i32::from(bits.value(u32::from(size))?);
    coefficients[0] = i16::try_from(*last_dc).map_err(|_| Fault::Dc)?;
    let mut next = 1;
    while next < 64 {
        bits.fill();
        match channel.ac.next(bits)? {
            Ac::Value { zeros, value } => {
                let &place = ZIGZAG.get(next + zeros).ok_or(Fault::PastLast)?;
                coefficients[usize::from(place)] = value;
                next += zeros + 1;
            }
            Ac::Zeros if next + 16 > 64 => return Err(Fault::PastLast),
            Ac::Zeros => next += 16,
            Ac::End => break,
        }
    }
    Ok(coefficients)
}

/// The offset of the data after the restart marker at byte `at`, which must be there and have this number.
fn restart(file: &[u8], at: usize, number: u8) -> Result<usize, Error> {
    let marker = segment(file, at)?;
    if marker.code == code::RST0 + number {
        Ok(marker.next)
    } else {
        Err(damaged(
            format!("restart marker {number} is missing from a scan or out of order"),
            at,
        ))
    }
}
