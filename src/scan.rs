//! A scan's data to its channels' samples, a row of units at a time, or to coefficients where later scans refine
//! them.

use std::ops::Range;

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
    /// Room for a row of units of a channel, `across` blocks by `down`, and the rows kept from the one before.
    fn room(channel: usize, across: usize, down: usize) -> Self {
        let stride = 8 * across;
        Self {
            channel,
            stride,
            top: 0,
            kept: KEPT,
            samples: vec![0; (KEPT + 8 * down) * stride],
        }
    }

    /// The rows the block at `column` and block row `row` of the new rows goes to, from its first sample on.
    #[inline]
    fn block(&mut self, column: usize, row: usize) -> &mut [u8] {
        &mut self.samples[(self.kept + 8 * row) * self.stride + 8 * column..]
    }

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
            Channel {
                dc: Table::of(tables.dc[part.dc].as_ref().expect(undefined)),
                ac: AcTable::of(tables.ac[part.ac].as_ref().expect(undefined)),
                quant: quant(frame, tables, part.index),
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
        .map(|(part, channel)| Samples::room(part.index, across * channel.unit.0, channel.unit.1))
        .collect();

    let interval = usize::from(tables.restart);
    let mut bits = Bits::new(file, start);
    let mut last_dc = [0i32; 4];
    let mut coefficients = [0i32; 64];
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
                let (extent, furthest) = block(channel, last_dc, &mut bits, &mut coefficients)
                    .map_err(|fault| bits.error(fault))?;
                // the corner `block` says it filled holds all it wrote, which the checked builds confirm
                let held = idct::extent(&coefficients);
                debug_assert!(held.0 <= extent.0 && held.1 <= extent.1);
                let column = unit_x * channel.unit.0 + x;
                if column < channel.covers.0 && unit_y * channel.unit.1 + y < channel.covers.1 {
                    if !idct::in_range(furthest) {
                        return Err(before.error(Fault::Coefficient));
                    }
                    let stride = rows.stride;
                    idct::samples(&coefficients, extent, rows.block(column, y), stride)
                        .map_err(|fault| before.error(fault))?;
                }
                // all 0 again for the next block: only these rows were written to
                coefficients[..8 * extent.0].fill(0);
            }
        }
        if unit_x == across - 1 {
            each(&rows);
            rows.iter_mut().for_each(Samples::advance);
        }
    }
    bits.finish()
}

/// Reads the next block into `coefficients`, which must be all 0: each coefficient times its quantisation step,
/// in rows. It returns how many rows and columns from the first hold all it wrote, and the furthest `idct::reach`
/// of what it wrote. `last_dc` is the DC coefficient of the channel's last block, which this block's is stored as
/// the difference from.
///
/// Multiplying here, where only the coefficients a block has are touched, saves `idct` a pass over all 64, the
/// corner saves it a search, and the reach saves it a loop to check their range. A product is at most 32,768 ×
/// 65,535, which 32 bits hold. The caller checks the reach once all of the block has been read, so a block that is
/// damaged later on is refused for that, as before.
#[inline]
fn block(
    channel: &Channel,
    last_dc: &mut i32,
    bits: &mut Bits<'_>,
    coefficients: &mut [i32; 64],
) -> Result<((usize, usize), u32), Fault> {
    // a bit for each row and each column written to; the DC coefficient is in the first of both
    let (mut rows, mut columns) = (1u32, 1u32);
    bits.fill();
    let size = channel.dc.symbol(bits)?;
    *last_dc += i32::from(bits.value(u32::from(size))?);
    let dc = i16::try_from(*last_dc).map_err(|_| Fault::Dc)?;
    coefficients[0] = i32::from(dc) * i32::from(channel.quant[0]);
    let mut furthest = idct::reach(coefficients[0]);
    let mut next = 1;
    while next < 64 {
        bits.fill();
        match channel.ac.next(bits)? {
            Ac::Value { zeros, value } => {
                let &place = ZIGZAG.get(next + zeros).ok_or(Fault::PastLast)?;
                let place = usize::from(place);
                coefficients[place] = i32::from(value) * i32::from(channel.quant[place]);
                furthest = furthest.max(idct::reach(coefficients[place]));
                rows |= 1 << (place >> 3);
                columns |= 1 << (place & 7);
                next += zeros + 1;
            }
            Ac::Zeros if next + 16 > 64 => return Err(Fault::PastLast),
            Ac::Zeros => next += 16,
            Ac::End(0) => break,
            Ac::End(_) => return Err(Fault::NoMeaning),
        }
    }
    let extent = (
        (32 - rows.leading_zeros()) as usize,
        (32 - columns.leading_zeros()) as usize,
    );
    Ok((extent, furthest))
}

/// The quantisation table in force for a channel, in rows.
pub(crate) fn quant(frame: &Frame, tables: &Tables, channel: usize) -> [u16; 64] {
    let stored = tables.quant[frame.components[channel].quant]
        .expect("header::scan refuses a scan whose tables aren't defined");
    let mut quant = [0; 64];
    for (&place, step) in ZIGZAG.iter().zip(stored) {
        quant[usize::from(place)] = step;
    }
    quant
}

/// Every coefficient of a channel of a progressive file: its blocks, `across` to a row, padded out to whole units,
/// each in rows from the lowest frequency.
#[derive(Debug, Clone)]
pub(crate) struct Coefficients {
    across: usize,
    blocks: Vec<[i16; 64]>,
}

impl Coefficients {
    /// A channel's coefficients before any scan, all 0, or `None` if there is no memory for them.
    pub(crate) fn of(frame: &Frame, channel: usize) -> Option<Self> {
        let (across, down) = frame.stored(channel);
        let mut blocks = Vec::new();
        blocks.try_reserve_exact(across * down).ok()?;
        blocks.resize(across * down, [0; 64]);
        Some(Self { across, blocks })
    }
}

/// What a scan of a progressive file does to each block, with the tables it reads through. The four are those of
/// libjpeg-turbo 3.2.2's `src/jdphuff.c`, which `dc`, `dc_bit`, `ac_band` and `ac_bit` follow.
enum Pass {
    /// Gives each channel's DC coefficients all but their last bits.
    Dc(Vec<Table>),
    /// Gives DC coefficients one more bit.
    DcBit,
    /// Gives a band of one channel's AC coefficients all but their last bits.
    Ac(Box<AcTable>),
    /// Gives a band of one channel's AC coefficients one more bit.
    AcBit(Box<Table>),
}

/// Reads the data of a scan of a progressive file, which starts at byte `start`, into `store`, the coefficients of
/// each of the frame's channels. Returns the offset of the marker after the data.
///
/// `header::Progress` has checked the scan against those before it, so a pass that gives a first value finds
/// zeros, and one that gives a bit finds coefficients whose bits from there down are all 0.
pub(crate) fn progressive(
    file: &[u8],
    start: usize,
    frame: &Frame,
    scan: &Scan,
    tables: &Tables,
    store: &mut [Coefficients],
) -> Result<usize, Error> {
    let undefined = "header::scan refuses a scan whose tables aren't defined";
    let ac = || {
        let slot = scan.components[0].ac;
        tables.ac[slot].as_ref().expect(undefined)
    };
    let pass = match (scan.first, scan.high) {
        (0, 0) => {
            let table = |slot: usize| Table::of(tables.dc[slot].as_ref().expect(undefined));
            Pass::Dc(scan.components.iter().map(|part| table(part.dc)).collect())
        }
        (0, _) => Pass::DcBit,
        (_, 0) => Pass::Ac(Box::new(AcTable::of(ac()))),
        (_, _) => Pass::AcBit(Box::new(Table::of(ac()))),
    };
    let band = usize::from(scan.first)..usize::from(scan.last) + 1;
    let low = u32::from(scan.low);

    let alone = scan.components.len() == 1;
    let (across, down) = if alone {
        frame.covers(scan.components[0].index)
    } else {
        frame.units()
    };
    let interval = usize::from(tables.restart);
    let mut bits = Bits::new(file, start);
    let mut last_dc = [0i32; 4];
    // how many blocks more end where their band starts, but for bits of coefficients that aren't 0
    let mut run = 0;
    for unit in 0..across * down {
        if interval > 0 && unit > 0 && unit % interval == 0 {
            if run > 0 {
                return Err(bits.error(Fault::Run));
            }
            let number = ((unit / interval - 1) % 8) as u8;
            bits = Bits::new(file, restart(file, bits.finish()?, number)?);
            last_dc = [0; 4];
        }
        let (unit_x, unit_y) = (unit % across, unit / across);
        for (place, part) in scan.components.iter().enumerate() {
            let (wide, tall) = if alone {
                (1, 1)
            } else {
                frame.unit(part.index)
            };
            let channel = &mut store[part.index];
            for index in 0..wide * tall {
                let column = unit_x * wide + index % wide;
                let row = unit_y * tall + index / wide;
                let block = &mut channel.blocks[row * channel.across + column];
                match &pass {
                    Pass::Dc(tables) => {
                        dc(&tables[place], low, &mut last_dc[place], &mut bits, block)
                    }
                    Pass::DcBit => dc_bit(low, &mut bits, block),
                    Pass::Ac(table) => {
                        ac_band(table, band.clone(), low, &mut run, &mut bits, block)
                    }
                    Pass::AcBit(table) => {
                        ac_bit(table, band.clone(), low, &mut run, &mut bits, block)
                    }
                }
                .map_err(|fault| bits.error(fault))?;
            }
        }
    }
    if run > 0 {
        return Err(bits.error(Fault::Run));
    }
    bits.finish()
}

/// The first pass over a block's DC coefficient, down to bit `low`. `last` is that of the channel's last block,
/// without the bits below `low`, which this block's is stored as the difference from.
#[inline]
fn dc(
    table: &Table,
    low: u32,
    last: &mut i32,
    bits: &mut Bits<'_>,
    block: &mut [i16; 64],
) -> Result<(), Fault> {
    bits.fill();
    let size = table.symbol(bits)?;
    *last += i32::from(bits.value(u32::from(size))?);
    // `last` was in 16 bits, its difference is in 16 too, and `low` is at most 13, so 32 bits hold this
    block[0] = i16::try_from(*last << low).map_err(|_| Fault::Dc)?;
    Ok(())
}

/// One more bit of a block's DC coefficient: bit `low` of it, as two's complement has it.
#[inline]
fn dc_bit(low: u32, bits: &mut Bits<'_>, block: &mut [i16; 64]) -> Result<(), Fault> {
    bits.fill();
    block[0] |= (bits.take(1)? as i16) << low;
    Ok(())
}

/// The first pass over a band of a block's AC coefficients, down to bit `low`. `run` is how many blocks, from this
/// one, have nothing in the band.
#[inline]
fn ac_band(
    table: &AcTable,
    band: Range<usize>,
    low: u32,
    run: &mut u32,
    bits: &mut Bits<'_>,
    block: &mut [i16; 64],
) -> Result<(), Fault> {
    if *run > 0 {
        *run -= 1;
        return Ok(());
    }
    let mut next = band.start;
    while next < band.end {
        bits.fill();
        match table.next(bits)? {
            Ac::Value { zeros, value } => {
                next += zeros;
                if next >= band.end {
                    return Err(Fault::PastLast);
                }
                block[usize::from(ZIGZAG[next])] =
                    i16::try_from(i32::from(value) << low).map_err(|_| Fault::Ac)?;
                next += 1;
            }
            Ac::Zeros if next + 16 > band.end => return Err(Fault::PastLast),
            Ac::Zeros => next += 16,
            Ac::End(size) => {
                // this block is the first of the run
                *run = (1 << size) - 1 + bits.take(size)?;
                break;
            }
        }
    }
    Ok(())
}

/// One more bit, `low`, of a band of a block's AC coefficients. Each that isn't 0 has the bit in the data, in its
/// turn; the codes between them give those that stop being 0 here, each ±1 at that bit, and count only the zeros
/// before it. `run` is how many blocks, from this one, have none of those.
#[inline]
fn ac_bit(
    table: &Table,
    band: Range<usize>,
    low: u32,
    run: &mut u32,
    bits: &mut Bits<'_>,
    block: &mut [i16; 64],
) -> Result<(), Fault> {
    let one = 1i16 << low;
    let mut places = ZIGZAG[band].iter().map(|&place| usize::from(place));
    while *run == 0 && places.len() > 0 {
        bits.fill();
        let symbol = table.symbol(bits)?;
        let (zeros, size) = (symbol >> 4, symbol & 15);
        let new = match (zeros, size) {
            // sixteen zeros, the last of which stays one
            (15, 0) => 0,
            (_, 0) => {
                *run = (1 << zeros) + bits.take(zeros.into())?;
                break;
            }
            (_, 1) if bits.take(1)? == 1 => one,
            (_, 1) => -one,
            _ => return Err(Fault::NoMeaning),
        };
        let mut zeros = zeros;
        loop {
            let coefficient = &mut block[places.next().ok_or(Fault::PastLast)?];
            if *coefficient != 0 {
                correct(coefficient, one, bits)?;
            } else if zeros == 0 {
                *coefficient = new;
                break;
            } else {
                zeros -= 1;
            }
        }
    }
    if *run > 0 {
        for place in places {
            if block[place] != 0 {
                correct(&mut block[place], one, bits)?;
            }
        }
        *run -= 1;
    }
    Ok(())
}

/// Reads a bit, and if it is 1 takes a coefficient that isn't 0 further from 0 by `one`.
#[inline]
fn correct(coefficient: &mut i16, one: i16, bits: &mut Bits<'_>) -> Result<(), Fault> {
    bits.fill();
    if bits.take(1)? == 1 {
        let further = coefficient.checked_add(coefficient.signum() * one);
        *coefficient = further.ok_or(Fault::Ac)?;
    }
    Ok(())
}

/// Turns the finished coefficients of a progressive file to samples. `store` and `quants` have the coefficients and
/// the quantisation table of each of the frame's channels. `each` is given what it is by `sequential`. A block out
/// of range gives its channel and its fault.
pub(crate) fn finished(
    frame: &Frame,
    store: &[Coefficients],
    quants: &[[u16; 64]],
    mut each: impl FnMut(&[Samples]),
) -> Result<(), (usize, Fault)> {
    let (_, down) = frame.units();
    let mut rows: Vec<Samples> = (0..store.len())
        .map(|channel| Samples::room(channel, store[channel].across, frame.unit(channel).1))
        .collect();
    for unit_y in 0..down {
        for (channel, rows) in rows.iter_mut().enumerate() {
            let (store, quant) = (&store[channel], &quants[channel]);
            let (tall, covers) = (frame.unit(channel).1, frame.covers(channel));
            // the blocks past the picture's edges are left out, as they are in `sequential`
            for y in (0..tall).take_while(|y| unit_y * tall + y < covers.1) {
                let blocks = &store.blocks[(unit_y * tall + y) * store.across..][..covers.0];
                for (column, block) in blocks.iter().enumerate() {
                    let stride = rows.stride;
                    let (whole, extent) =
                        idct::prepared(block, quant).map_err(|fault| (channel, fault))?;
                    idct::samples(&whole, extent, rows.block(column, y), stride)
                        .map_err(|fault| (channel, fault))?;
                }
            }
        }
        each(&rows);
        rows.iter_mut().for_each(Samples::advance);
    }
    Ok(())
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
