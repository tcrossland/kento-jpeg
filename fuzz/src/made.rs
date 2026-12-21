//! A valid JPEG file made from any bytes, which choose its size, layout, colour, tables, scans, restart intervals and
//! coefficients. The bytes run out as zeros, and a choice of 0 is always the plainest.

#[path = "../../tests/support/writer.rs"]
mod writer;

use writer::{Block, Writer, ZIGZAG, frame_of, segment};

/// The fuzzer's bytes, taken one choice at a time.
struct Input<'a> {
    bytes: &'a [u8],
}

impl Input<'_> {
    fn byte(&mut self) -> u8 {
        let (first, rest) = self.bytes.split_first().unwrap_or((&0, &[]));
        self.bytes = rest;
        *first
    }

    /// A number under `count`, which is 1 to 256.
    fn below(&mut self, count: usize) -> usize {
        usize::from(self.byte()) % count
    }

    /// True for one byte in `count`, and never for 0.
    fn once_in(&mut self, count: usize) -> bool {
        self.below(count) == count - 1
    }
}

/// The sampling factors of luma (and of a fourth channel) and of chroma: every way of writing the layouts read.
const FACTORS: [((u8, u8), (u8, u8)); 14] = [
    ((1, 1), (1, 1)),
    ((2, 2), (1, 1)),
    ((2, 1), (1, 1)),
    ((1, 2), (1, 1)),
    ((2, 1), (2, 1)),
    ((1, 2), (1, 2)),
    ((2, 2), (2, 2)),
    ((2, 2), (1, 2)),
    ((4, 1), (2, 1)),
    ((2, 2), (2, 1)),
    ((1, 4), (1, 2)),
    ((4, 2), (2, 1)),
    ((2, 4), (1, 2)),
    ((4, 4), (2, 2)),
];

/// One channel: its id, sampling factors and quantisation table, how many blocks a unit of several channels holds of
/// it, how many the picture covers, and its blocks in rows, padded out to whole units.
struct Channel {
    id: u8,
    factors: (u8, u8),
    table: usize,
    unit: (usize, usize),
    covers: (usize, usize),
    across: usize,
    blocks: Vec<Block>,
}

/// What a file's pixels depend on.
struct Picture {
    size: (u16, u16),
    /// The marker that says what the channels are, if any.
    colour: Vec<u8>,
    tables: [[u16; 64]; 4],
    channels: Vec<Channel>,
    units: (usize, usize),
}

fn picture(input: &mut Input) -> Picture {
    let size = (1 + input.below(50) as u16, 1 + input.below(50) as u16);
    let adobe = |transform: u8| {
        let body = [b"Adobe\0\x64\0\0\0\0".as_slice(), &[transform]].concat();
        segment(0xEE, &body)
    };
    let jfif = segment(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    let (ids, colour) = match input.below(8) {
        0 => (vec![1, 2, 3], jfif),
        1 => (vec![1], jfif),
        2 => (vec![0, 1, 2], adobe(1)),
        3 => (vec![1, 2, 3], adobe(0)),
        4 => (vec![b'R', b'G', b'B'], Vec::new()),
        5 => (vec![1, 2, 3, 4], adobe(0)),
        6 => (vec![1, 2, 3, 4], adobe(2)),
        _ => (vec![7, 200, 9], Vec::new()),
    };
    let (luma, chroma) = FACTORS[input.below(FACTORS.len())];
    let tables = std::array::from_fn(|_| {
        let (base, slope) = (1 + input.below(6), input.below(3));
        let mut table =
            std::array::from_fn(|place| (base + slope * (place / 8 + place % 8)) as u16);
        if input.once_in(8) {
            table[input.below(64)] = u16::from_be_bytes([input.byte(), input.byte()]).max(1);
        }
        table
    });

    let several = ids.len() > 1;
    let most = if several { luma } else { (1, 1) };
    let most = (usize::from(most.0), usize::from(most.1));
    let (width, height) = (usize::from(size.0), usize::from(size.1));
    let units = (width.div_ceil(8 * most.0), height.div_ceil(8 * most.1));
    let channels = (ids.iter().enumerate())
        .map(|(place, &id)| {
            let factors = if matches!(place, 1 | 2) { chroma } else { luma };
            let unit = match several {
                true => (usize::from(factors.0), usize::from(factors.1)),
                false => (1, 1),
            };
            let across = units.0 * unit.0;
            Channel {
                id,
                factors,
                table: input.below(4),
                unit,
                covers: (
                    (width * unit.0).div_ceil(8 * most.0),
                    (height * unit.1).div_ceil(8 * most.1),
                ),
                across,
                blocks: (0..across * units.1 * unit.1)
                    .map(|_| block(input))
                    .collect(),
            }
        })
        .collect();
    Picture {
        size,
        colour,
        tables,
        channels,
        units,
    }
}

/// A block of a few coefficients, most of them small.
fn block(input: &mut Input) -> Block {
    let mut block = [0; 64];
    let shape = input.byte();
    if shape & 7 > 0 {
        block[0] = i32::from(input.byte() as i8);
    }
    let count = match shape >> 3 {
        31 => 63,
        some => some / 4,
    };
    for _ in 0..count {
        let place = input.byte();
        let value = i32::from(input.byte() as i8);
        block[usize::from(place & 63)] = match place >> 6 {
            3 => value,
            smaller => value >> (6 - 2 * smaller),
        };
    }
    block
}

/// A Huffman table: its DHT segment's body after the slot, and each symbol's code and length.
#[derive(Clone)]
struct Code {
    body: Vec<u8>,
    codes: Vec<(u32, u32)>,
}

/// A table with a code for each symbol under `symbols`, 16 or 256: the input chooses how many codes there are of each
/// length and which symbols get the short ones.
fn code(input: &mut Input, symbols: usize) -> Code {
    let turn = input.below(symbols);
    let ordered: Vec<usize> = (0..symbols).map(|place| place ^ turn).collect();
    let mut counts = [0u8; 16];
    let mut codes = vec![(0, 0); symbols];
    let (mut next, mut used) = (0u32, 0);
    for length in 1..=16u32 {
        next <<= 1;
        let (free, left) = ((1 << length) - next as usize, symbols - used);
        // as many as leave room for the rest at 16 bits, and the last code of all, of ones, unused
        let fits = |count: usize| (free - count) << (16 - length) > left - count;
        let most = (0..=left.min(free).min(255))
            .rev()
            .find(|&count| fits(count));
        let most = most.expect("no codes of this length, at least");
        let count = match length {
            16 => left,
            // a count is a byte, so not all 256 can wait for the last length
            15 if left == 256 => 1 + input.below(most),
            _ => input.below(most + 1),
        };
        for &symbol in &ordered[used..used + count] {
            codes[symbol] = (next, length);
            next += 1;
        }
        counts[length as usize - 1] = count as u8;
        used += count;
    }
    let body = counts
        .into_iter()
        .chain(ordered.iter().map(|&symbol| symbol as u8));
    Code {
        body: body.collect(),
        codes,
    }
}

/// A scan: the places of its channels, the coefficients it codes, and the bits it takes them from and to.
#[derive(Clone)]
struct Scan {
    channels: Vec<usize>,
    first: usize,
    last: usize,
    high: u32,
    low: u32,
}

/// The channels in groups, each of a size one scan may hold.
fn groups(input: &mut Input, picture: &Picture) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = vec![Vec::new()];
    for place in 0..picture.channels.len() {
        let blocks = |place: usize| {
            let unit = picture.channels[place].unit;
            unit.0 * unit.1
        };
        let some = input.below(8);
        let group = if some < 5 {
            groups.len() - 1
        } else {
            some % groups.len()
        };
        let held: usize = groups[group].iter().map(|&place| blocks(place)).sum();
        if input.once_in(4) || held + blocks(place) > 10 {
            groups.push(vec![place]);
        } else {
            groups[group].push(place);
        }
    }
    groups.retain(|group| !group.is_empty());
    groups
}

/// A sequential file's scans, in any order.
fn sequential(input: &mut Input, picture: &Picture) -> Vec<Scan> {
    let mut left = groups(input, picture);
    let mut scans = Vec::new();
    while !left.is_empty() {
        scans.push(Scan {
            channels: left.remove(input.below(left.len())),
            first: 0,
            last: 63,
            high: 0,
            low: 0,
        });
    }
    scans
}

/// A progressive file's scans: for each group of channels' DC, and each band of a channel's AC, a scan to some bit and
/// one for each bit after it, all in any order that has a channel's first DC scan before its AC. At most 80.
fn progressive(input: &mut Input, picture: &Picture) -> Vec<Scan> {
    let lowest = if picture.channels.len() == 1 { 14 } else { 5 };
    // each run of scans in reverse, so the next is its last
    let mut runs: Vec<Vec<Scan>> = Vec::new();
    let mut run = |channels: Vec<usize>, first: usize, last: usize, low: usize| {
        let scan = |high, low| Scan {
            channels: channels.clone(),
            first,
            last,
            high,
            low,
        };
        let later = (0..low as u32).map(|bit| scan(bit + 1, bit));
        runs.push(later.chain([scan(0, low as u32)]).collect());
    };
    for group in groups(input, picture) {
        run(group, 0, 0, input.below(lowest));
    }
    for place in 0..picture.channels.len() {
        let mut first = 1;
        for band in 0..3 {
            let last = match (band, input.below(64)) {
                (2, _) | (_, 0) => 63,
                (_, some) => first.max(some),
            };
            run(vec![place], first, last, input.below(lowest));
            first = last + 1;
            if first > 63 {
                break;
            }
        }
    }
    let mut scans: Vec<Scan> = Vec::new();
    loop {
        runs.retain(|run| !run.is_empty());
        let ready: Vec<usize> = (0..runs.len())
            .filter(|&run| {
                let next = &runs[run][runs[run].len() - 1];
                next.first == 0
                    || scans
                        .iter()
                        .any(|scan| scan.first == 0 && scan.channels.contains(&next.channels[0]))
            })
            .collect();
        if ready.is_empty() {
            return scans;
        }
        scans.extend(runs[ready[input.below(ready.len())]].pop());
    }
}

/// How many bits a value's stored form takes.
fn size(value: i32) -> u32 {
    32 - value.unsigned_abs().leading_zeros()
}

/// A scan's data as it is written: the bits, and the blocks waiting to be coded as one run, with the later bits of
/// their coefficients. `sixteens` has every sixteen zeros of a band coded as such, those that end it too, where the
/// plainest is to end the block.
struct Data {
    bits: Writer,
    sixteens: bool,
    run: u32,
    held: Vec<bool>,
}

impl Data {
    fn symbol(&mut self, code: &Code, symbol: u32) {
        let (bits, length) = code.codes[symbol as usize];
        self.bits.put(bits, length);
    }

    fn all(&mut self, bits: &mut Vec<bool>) {
        for bit in bits.drain(..) {
            self.bits.put(bit.into(), 1);
        }
    }

    /// Writes the run of blocks that is waiting, if any.
    fn end_run(&mut self, code: &Code) {
        if self.run > 0 {
            let extra = self.run.ilog2();
            self.symbol(code, extra << 4);
            self.bits.put(self.run - (1 << extra), extra);
            self.run = 0;
        }
        let mut held = std::mem::take(&mut self.held);
        self.all(&mut held);
    }

    fn dc(&mut self, code: &Code, difference: i32) {
        self.symbol(code, size(difference));
        self.bits.value(difference, size(difference));
    }

    /// A band of a block, whole or its first bits: `values` in the order of the file.
    fn ac(&mut self, code: &Code, values: &[i32], runs: bool) {
        let mut zeros = 0;
        for &value in values {
            if value == 0 {
                zeros += 1;
                continue;
            }
            self.end_run(code);
            while zeros > 15 {
                self.symbol(code, 0xF0);
                zeros -= 16;
            }
            self.symbol(code, zeros << 4 | size(value));
            self.bits.value(value, size(value));
            zeros = 0;
        }
        while self.sixteens && zeros > 15 {
            self.end_run(code);
            self.symbol(code, 0xF0);
            zeros -= 16;
        }
        if zeros > 0 {
            self.run += 1;
            if !runs {
                self.end_run(code);
            }
        }
    }

    /// One more bit of a band of a block. `values` are cut at that bit, so those of ±1 are new.
    fn ac_bit(&mut self, code: &Code, values: &[i32], runs: bool) {
        let last_new = values.iter().rposition(|value| value.abs() == 1);
        let mut zeros = 0;
        let mut later = Vec::new();
        for (place, &value) in values.iter().enumerate() {
            if value == 0 {
                zeros += 1;
                continue;
            }
            while zeros > 15 && (self.sixteens || last_new.is_some_and(|last| place <= last)) {
                self.end_run(code);
                self.symbol(code, 0xF0);
                self.all(&mut later);
                zeros -= 16;
            }
            if value.abs() > 1 {
                later.push(value & 1 == 1);
                continue;
            }
            self.end_run(code);
            self.symbol(code, zeros << 4 | 1);
            self.bits.put((value > 0).into(), 1);
            self.all(&mut later);
            zeros = 0;
        }
        while self.sixteens && zeros > 15 {
            self.end_run(code);
            self.symbol(code, 0xF0);
            self.all(&mut later);
            zeros -= 16;
        }
        if zeros > 0 || !later.is_empty() {
            self.run += 1;
            self.held.append(&mut later);
            if !runs {
                self.end_run(code);
            }
        }
    }
}

/// A coefficient cut at a bit, towards 0.
fn cut(value: i32, low: u32) -> i32 {
    value.signum() * (value.abs() >> low)
}

/// The Huffman tables in force, by class and slot.
type Codes = [[Option<Code>; 4]; 2];

/// A scan of the picture, its header and data, with the slots of each channel's DC and AC tables, and a restart marker
/// after each `interval` units.
fn scan(
    input: &mut Input,
    picture: &Picture,
    scan: &Scan,
    slots: &[(usize, usize)],
    codes: &Codes,
    interval: usize,
) -> Vec<u8> {
    let mut body = vec![scan.channels.len() as u8];
    for (&place, slots) in scan.channels.iter().zip(slots) {
        body.extend([picture.channels[place].id, (slots.0 << 4 | slots.1) as u8]);
    }
    let bits = (scan.high << 4 | scan.low) as u8;
    body.extend([scan.first as u8, scan.last as u8, bits]);
    let mut out = segment(0xDA, &body);

    let sixteens = input.once_in(4);
    let new = || Data {
        bits: Writer::default(),
        sixteens,
        run: 0,
        held: Vec::new(),
    };
    let of = |class: usize, slot: usize| codes[class][slot].as_ref();
    let ac_code = of(1, slots[0].1);
    let progressive = (scan.first, scan.last) != (0, 63);
    // one block in some ends the run it is in, so that runs are of every length
    let short_runs = input.below(4);

    let alone = scan.channels.len() == 1;
    let (across, down) = match alone {
        true => picture.channels[scan.channels[0]].covers,
        false => picture.units,
    };
    let mut data = new();
    let mut last_dc = [0; 4];
    for unit in 0..across * down {
        if interval > 0 && unit > 0 && unit % interval == 0 {
            if let Some(code) = ac_code.filter(|_| progressive) {
                data.end_run(code);
            }
            out.extend(std::mem::replace(&mut data, new()).bits.bytes());
            out.extend([0xFF, 0xD0 | ((unit / interval - 1) as u8 % 8)]);
            last_dc = [0; 4];
        }
        for (place, slots) in scan.channels.iter().zip(slots) {
            let channel = &picture.channels[*place];
            let (wide, tall) = if alone { (1, 1) } else { channel.unit };
            for index in 0..wide * tall {
                let column = unit % across * wide + index % wide;
                let row = unit / across * tall + index / wide;
                let block = &channel.blocks[row * channel.across + column];
                if scan.first == 0 {
                    // DC is cut as two's complement is, and AC towards 0
                    let dc = block[0] >> scan.low;
                    if scan.high > 0 {
                        data.bits.put((dc & 1) as u32, 1);
                    } else {
                        let code = of(0, slots.0).expect("a table for a DC scan");
                        data.dc(code, dc - last_dc[*place]);
                        last_dc[*place] = dc;
                    }
                }
                if scan.last > 0 {
                    let code = of(1, slots.1).expect("a table for an AC scan");
                    let values: Vec<i32> = ZIGZAG[scan.first.max(1)..=scan.last]
                        .iter()
                        .map(|&place| cut(block[place], scan.low))
                        .collect();
                    let runs = progressive && (short_runs == 0 || !input.once_in(1 + short_runs));
                    match scan.high {
                        0 => data.ac(code, &values, runs),
                        _ => data.ac_bit(code, &values, runs),
                    }
                }
            }
        }
    }
    if let Some(code) = ac_code.filter(|_| progressive) {
        data.end_run(code);
    }
    out.extend(data.bits.bytes());
    out
}

/// A DQT segment, of bytes where every step fits one and `wide` doesn't ask for more.
fn quant(slot: usize, table: &[u16; 64], wide: bool) -> Vec<u8> {
    let steps = ZIGZAG.iter().map(|&place| table[place]);
    let wide = wide || table.iter().any(|&step| step > 255);
    let mut body = vec![u8::from(wide) << 4 | slot as u8];
    if wide {
        body.extend(steps.flat_map(u16::to_be_bytes));
    } else {
        body.extend(steps.map(|step| step as u8));
    }
    segment(0xDB, &body)
}

/// A file that holds the picture, coded as the input chooses.
fn coded(input: &mut Input, picture: &Picture) -> Vec<u8> {
    let marker = [0xC1, 0xC2, 0xC2, 0xC2][input.below(4)];
    let scans = match marker {
        0xC2 => progressive(input, picture),
        _ => sequential(input, picture),
    };
    let channels: Vec<(u8, u8, u8, u8)> = (picture.channels.iter())
        .map(|channel| {
            let (h, v) = channel.factors;
            (channel.id, h, v, channel.table as u8)
        })
        .collect();
    let mut parts = vec![
        picture.colour.clone(),
        frame_of(marker, picture.size.0, picture.size.1, &channels),
    ];
    let mut codes: Codes = Default::default();
    let mut interval = 0;
    let mut scanned = [false; 4];
    for next in &scans {
        if input.once_in(8) {
            let length = input.below(20);
            let code = [0xFE, 0xE1, 0xE2, 0xED][input.below(4)];
            parts.push(segment(code, &vec![input.byte(); length]));
        }
        if input.once_in(4) {
            // a table no channel's first scan sees: those it is for come after it
            parts.push(quant(
                input.below(4),
                &[1 + input.below(200) as u16; 64],
                false,
            ));
        }
        for &place in &next.channels {
            if !scanned[place] {
                let table = picture.channels[place].table;
                parts.push(quant(table, &picture.tables[table], input.once_in(4)));
                scanned[place] = true;
            }
        }
        if input.once_in(4) {
            interval = input.below(40);
            parts.push(segment(0xDD, &[0, interval as u8]));
        }
        let slots: Vec<(usize, usize)> = (next.channels.iter())
            .map(|_| (input.below(4), input.below(4)))
            .collect();
        let dc = slots.iter().map(|slots| (0, slots.0));
        let ac = slots.iter().map(|slots| (1, slots.1));
        let used = dc
            .filter(|_| next.first == 0 && next.high == 0)
            .chain(ac.filter(|_| next.last > 0));
        for (class, slot) in used {
            if codes[class][slot].is_none() || input.once_in(4) {
                let code = code(input, [16, 256][class]);
                let place = (class << 4 | slot) as u8;
                parts.push(segment(0xC4, &[&[place], &code.body[..]].concat()));
                codes[class][slot] = Some(code);
            }
        }
        parts.push(scan(input, picture, next, &slots, &codes, interval));
    }
    writer::file(&parts)
}

/// The file these bytes choose, and one of the same picture coded with every choice 0: sequential, in as few scans as
/// it can be, without restarts.
pub fn file(data: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut input = Input { bytes: data };
    // the coding first, so that a short input still chooses it, and the picture from what is left
    let (coding, rest) = data.split_at(data.len().min(data.len() / 4 + 16));
    input.bytes = rest;
    let picture = picture(&mut input);
    (
        coded(&mut Input { bytes: coding }, &picture),
        coded(&mut Input { bytes: &[] }, &picture),
    )
}
