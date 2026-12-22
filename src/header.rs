//! A file's markers and segments, read into a checked description of the picture: its frame, its tables, its
//! colour, and each scan's header.
//!
//! Everything here reads the file's bytes and nothing proportional to the picture: the most it holds is the
//! tables, a few kilobytes. Each function is given the byte offset of what it reads, for the error it may return.

use crate::Limits;
use crate::error::{Error, cut_short, damaged, not_read, too_much_work};

/// The most scans a file may have. A progressive file's scans each visit every block of their channels, however
/// few bytes they take, so without a limit a file's work is not bounded by its length.
pub const MOST_SCANS: u32 = 100;

/// The marker codes this module names. A marker is 0xFF and then its code.
pub(crate) mod code {
    pub const TEM: u8 = 0x01;
    pub const SOF0: u8 = 0xC0;
    pub const SOF1: u8 = 0xC1;
    pub const SOF2: u8 = 0xC2;
    pub const SOF3: u8 = 0xC3;
    pub const DHT: u8 = 0xC4;
    pub const JPG: u8 = 0xC8;
    pub const DAC: u8 = 0xCC;
    pub const SOF15: u8 = 0xCF;
    pub const RST0: u8 = 0xD0;
    pub const RST7: u8 = 0xD7;
    pub const SOI: u8 = 0xD8;
    pub const EOI: u8 = 0xD9;
    pub const SOS: u8 = 0xDA;
    pub const DQT: u8 = 0xDB;
    pub const DNL: u8 = 0xDC;
    pub const DRI: u8 = 0xDD;
    pub const DHP: u8 = 0xDE;
    pub const EXP: u8 = 0xDF;
    pub const APP0: u8 = 0xE0;
    pub const APP14: u8 = 0xEE;
    pub const APP15: u8 = 0xEF;
    pub const COM: u8 = 0xFE;
}

/// A marker and what follows it up to the next: the marker's code, the byte offset of its 0xFF, the bytes after
/// its length, and the offset where the next marker should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Segment<'a> {
    pub code: u8,
    pub at: usize,
    pub body: &'a [u8],
    pub next: usize,
}

/// The segment whose marker is at byte `at` of the file. The start-of-image, end-of-image, restart and TEM
/// markers stand alone, with no length and an empty body.
pub(crate) fn segment(file: &[u8], at: usize) -> Result<Segment<'_>, Error> {
    match file.get(at) {
        None => return Err(cut_short("the file ends where a marker should be", at)),
        Some(0xFF) => {}
        Some(_) => {
            return Err(damaged(
                "there are bytes that belong to no segment where a marker should be",
                at,
            ));
        }
    }
    // any number of 0xFF bytes may fill the space before a marker's code
    let fill = file[at + 1..]
        .iter()
        .take_while(|&&byte| byte == 0xFF)
        .count();
    let code_at = at + 1 + fill;
    let Some(&code) = file.get(code_at) else {
        return Err(cut_short("the file ends inside a marker", at));
    };
    if code == 0 {
        return Err(damaged("there is a stuffed zero byte outside a scan", at));
    }
    if matches!(
        code,
        code::RST0..=code::RST7 | code::SOI | code::EOI | code::TEM
    ) {
        return Ok(Segment {
            code,
            at,
            body: &[],
            next: code_at + 1,
        });
    }
    let Some(&[high, low]) = file.get(code_at + 1..code_at + 3) else {
        return Err(cut_short("the file ends inside a segment's length", at));
    };
    let length = usize::from(u16::from_be_bytes([high, low]));
    if length < 2 {
        return Err(damaged(
            "a segment's length is under the two bytes the length itself takes",
            at,
        ));
    }
    let next = code_at + 1 + length;
    let body = file
        .get(code_at + 3..next)
        .ok_or_else(|| cut_short("the file ends inside a segment", at))?;
    Ok(Segment {
        code,
        at,
        body,
        next,
    })
}

/// A segment's body, read from its start. `name` is the segment's, for the error if the body is too short.
struct Body<'a> {
    name: &'static str,
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Body<'a> {
    fn of(name: &'static str, segment_body: &'a [u8], at: usize) -> Self {
        Self {
            name,
            bytes: segment_body,
            at,
        }
    }

    fn short(&self) -> Error {
        damaged(
            format!(
                "its {} segment is shorter than what it should hold",
                self.name
            ),
            self.at,
        )
    }

    fn u8(&mut self) -> Result<u8, Error> {
        let (&first, rest) = self.bytes.split_first().ok_or_else(|| self.short())?;
        self.bytes = rest;
        Ok(first)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_be_bytes([self.u8()?, self.u8()?]))
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], Error> {
        let (taken, rest) = self
            .bytes
            .split_at_checked(count)
            .ok_or_else(|| self.short())?;
        self.bytes = rest;
        Ok(taken)
    }

    fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Refuses a body with bytes left over.
    fn end(&self) -> Result<(), Error> {
        if self.is_empty() {
            Ok(())
        } else {
            Err(damaged(
                format!(
                    "its {} segment is longer than what it should hold",
                    self.name
                ),
                self.at,
            ))
        }
    }
}

/// One channel of the picture as the frame header gives it: its id, how many blocks of it a unit of the picture
/// holds across (`h`) and down (`v`), each 1 to 4, and which quantisation table it uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Component {
    pub id: u8,
    pub h: u8,
    pub v: u8,
    pub quant: usize,
}

/// The frame header: whether the file is progressive, the picture's size, and its channels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Frame {
    pub progressive: bool,
    pub width: u32,
    pub height: u32,
    pub components: Vec<Component>,
}

impl Frame {
    /// How many blocks of a channel a unit of the picture holds, across and down: its sampling factors, but for a
    /// single channel, which is stored a block at a time whatever its factors.
    pub(crate) fn unit(&self, channel: usize) -> (usize, usize) {
        match self.components.as_slice() {
            [_] => (1, 1),
            several => (several[channel].h.into(), several[channel].v.into()),
        }
    }

    /// The most blocks of any channel a unit holds, across and down.
    fn largest(&self) -> (usize, usize) {
        (0..self.components.len())
            .map(|channel| self.unit(channel))
            .fold((1, 1), |most, unit| {
                (most.0.max(unit.0), most.1.max(unit.1))
            })
    }

    /// How many units the picture takes, across and down.
    pub(crate) fn units(&self) -> (usize, usize) {
        let most = self.largest();
        (
            (self.width as usize).div_ceil(8 * most.0),
            (self.height as usize).div_ceil(8 * most.1),
        )
    }

    /// How many blocks of a channel whole units store, across and down.
    pub(crate) fn stored(&self, channel: usize) -> (usize, usize) {
        let (units, unit) = (self.units(), self.unit(channel));
        (units.0 * unit.0, units.1 * unit.1)
    }

    /// How many blocks of a channel the picture covers, in whole or in part, across and down. A scan of that
    /// channel alone holds these and no more.
    pub(crate) fn covers(&self, channel: usize) -> (usize, usize) {
        let (most, unit) = (self.largest(), self.unit(channel));
        (
            (self.width as usize * unit.0).div_ceil(8 * most.0),
            (self.height as usize * unit.1).div_ceil(8 * most.1),
        )
    }
}

/// How the channels after the first are stored against it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layout {
    /// 4:4:4, or a single channel: every channel at the picture's size.
    Full,
    /// 4:2:2: the chroma at half the width.
    HalfWidth,
    /// 4:4:0: the chroma at half the height.
    HalfHeight,
    /// 4:2:0: the chroma at half the width and half the height.
    HalfBoth,
}

/// What the channels are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Colour {
    Grey,
    YCbCr,
    Rgb,
    Cmyk,
    Ycck,
}

/// The frame a start-of-frame segment with marker `code` describes: baseline, extended sequential or
/// progressive, with 8-bit samples and one, three or four channels. Its layout is checked by `layout`.
fn frame(code: u8, segment_body: &[u8], at: usize) -> Result<Frame, Error> {
    let mut body = Body::of("frame header", segment_body, at);
    let precision = body.u8()?;
    if precision != 8 {
        return Err(not_read(format!("it has {precision}-bit samples"), at));
    }
    let (height, width) = (u32::from(body.u16()?), u32::from(body.u16()?));
    if height == 0 {
        return Err(not_read(
            "its height comes later in the file, in a DNL segment",
            at,
        ));
    }
    if width == 0 {
        return Err(damaged("its width is 0", at));
    }
    let count = body.u8()?;
    if !matches!(count, 1 | 3 | 4) {
        return Err(not_read(
            format!("it has {count} channels, not one, three or four"),
            at,
        ));
    }
    let mut components: Vec<Component> = Vec::with_capacity(4);
    for _ in 0..count {
        let (id, factors, quant) = (body.u8()?, body.u8()?, usize::from(body.u8()?));
        let (h, v) = (factors >> 4, factors & 15);
        if !(1..=4).contains(&h) || !(1..=4).contains(&v) {
            return Err(damaged(
                format!("channel {id}'s sampling factors are {h}x{v}, not 1 to 4 each"),
                at,
            ));
        }
        if quant > 3 {
            return Err(damaged(
                format!("channel {id} names quantisation table {quant}, past the fourth"),
                at,
            ));
        }
        if components.iter().any(|earlier| earlier.id == id) {
            return Err(damaged(format!("two channels have the id {id}"), at));
        }
        components.push(Component { id, h, v, quant });
    }
    body.end()?;
    Ok(Frame {
        progressive: code == code::SOF2,
        width,
        height,
        components,
    })
}

/// The layout of a frame's channels, if it is one that is read. A single channel is whole whatever its factors.
/// Otherwise the first channel has the most blocks each way, the second and third are stored alike, at the
/// first's size or half of it across, down or both, and a fourth is stored as the first is.
fn layout(frame: &Frame, at: usize) -> Result<Layout, Error> {
    let [first, second, third, rest @ ..] = frame.components.as_slice() else {
        return Ok(Layout::Full);
    };
    let factors = || {
        let each: Vec<String> = frame
            .components
            .iter()
            .map(|c| format!("{}x{}", c.h, c.v))
            .collect();
        each.join(", ")
    };
    if rest
        .iter()
        .any(|fourth| (fourth.h, fourth.v) != (first.h, first.v))
    {
        return Err(not_read(
            format!(
                "its fourth channel is not stored at its first's resolution (sampling factors {})",
                factors()
            ),
            at,
        ));
    }
    let alike = (second.h, second.v) == (third.h, third.v);
    let whole = first.h % second.h == 0 && first.v % second.v == 0;
    match (alike && whole, first.h / second.h, first.v / second.v) {
        (true, 1, 1) => Ok(Layout::Full),
        (true, 2, 1) => Ok(Layout::HalfWidth),
        (true, 1, 2) => Ok(Layout::HalfHeight),
        (true, 2, 2) => Ok(Layout::HalfBoth),
        _ => Err(not_read(
            format!(
                "its chroma is stored in a layout other than 4:4:4, 4:2:2, 4:2:0 or 4:4:0 (sampling factors {})",
                factors()
            ),
            at,
        )),
    }
}

/// What a frame's channels are, as libjpeg-turbo decides it: by the JFIF marker, then the Adobe marker's colour
/// transform, then the channels' ids. Four channels need an Adobe marker to say whether they are CMYK or YCCK.
fn colour(frame: &Frame, jfif: bool, adobe: Option<u8>, at: usize) -> Result<Colour, Error> {
    let ids: Vec<u8> = frame
        .components
        .iter()
        .map(|component| component.id)
        .collect();
    match (frame.components.len(), adobe) {
        (1, _) => Ok(Colour::Grey),
        (3, _) if jfif => Ok(Colour::YCbCr),
        (3, Some(0)) => Ok(Colour::Rgb),
        (3, Some(1)) => Ok(Colour::YCbCr),
        (3, None) if ids == *b"RGB" => Ok(Colour::Rgb),
        (3, None) => Ok(Colour::YCbCr),
        (4, Some(0)) => Ok(Colour::Cmyk),
        (4, Some(2)) => Ok(Colour::Ycck),
        (4, None) => Err(not_read(
            "it has four channels and no Adobe marker to say what they are",
            at,
        )),
        (count, Some(transform)) => Err(not_read(
            format!("its Adobe marker gives {count} channels the colour transform {transform}"),
            at,
        )),
        (count, None) => unreachable!("frame() refuses a frame of {count} channels"),
    }
}

/// A Huffman table as its segment defines it: how many codes there are of each length from 1 to 16 bits, and the
/// symbols in order of their codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Huffman {
    pub counts: [u8; 16],
    pub symbols: Vec<u8>,
}

/// The tables in force at some point in the file: up to four quantisation tables, each in the order the file
/// stores it (zigzag), up to four Huffman tables each for DC and AC coefficients, and the restart interval in
/// units of the scan, 0 for none. A later segment replaces a table an earlier one defined.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Tables {
    pub quant: [Option<[u16; 64]>; 4],
    pub dc: [Option<Huffman>; 4],
    pub ac: [Option<Huffman>; 4],
    pub restart: u16,
}

impl Tables {
    /// The tables after a segment that defines any, and `self` unchanged after any other.
    pub(crate) fn after(self, segment: &Segment<'_>) -> Result<Self, Error> {
        match segment.code {
            code::DQT => self.with_quant(segment.body, segment.at),
            code::DHT => self.with_huffman(segment.body, segment.at),
            code::DRI => self.with_restart(segment.body, segment.at),
            _ => Ok(self),
        }
    }

    /// The tables after a DQT segment, which defines any number of quantisation tables, 8-bit or 16-bit.
    fn with_quant(mut self, segment_body: &[u8], at: usize) -> Result<Self, Error> {
        let mut body = Body::of("quantisation table", segment_body, at);
        while !body.is_empty() {
            let first = body.u8()?;
            let (wide, slot) = (first >> 4, usize::from(first & 15));
            if wide > 1 {
                return Err(damaged(
                    format!("a quantisation table has the precision {wide}, not 0 or 1"),
                    at,
                ));
            }
            if slot > 3 {
                return Err(damaged(
                    format!("a quantisation table is numbered {slot}, past the fourth"),
                    at,
                ));
            }
            let mut table = [0u16; 64];
            for value in &mut table {
                *value = if wide == 1 {
                    body.u16()?
                } else {
                    u16::from(body.u8()?)
                };
            }
            self.quant[slot] = Some(table);
        }
        Ok(self)
    }

    /// The tables after a DHT segment, which defines any number of Huffman tables. A table whose codes don't fit
    /// in their lengths is refused, as is one that uses the code of all ones, which the format keeps free.
    fn with_huffman(mut self, segment_body: &[u8], at: usize) -> Result<Self, Error> {
        let mut body = Body::of("Huffman table", segment_body, at);
        while !body.is_empty() {
            let first = body.u8()?;
            let (class, slot) = (first >> 4, usize::from(first & 15));
            if class > 1 {
                return Err(damaged(
                    format!("a Huffman table has the class {class}, not 0 or 1"),
                    at,
                ));
            }
            if slot > 3 {
                return Err(damaged(
                    format!("a Huffman table is numbered {slot}, past the fourth"),
                    at,
                ));
            }
            let mut counts = [0u8; 16];
            counts.copy_from_slice(body.take(16)?);
            let total: usize = counts.iter().map(|&count| usize::from(count)).sum();
            if total > 256 {
                return Err(damaged(
                    format!("a Huffman table has {total} codes, over 256"),
                    at,
                ));
            }
            // the next free code after each length's codes, which must leave the code of all ones unused
            let longest = counts
                .iter()
                .rposition(|&count| count != 0)
                .map_or(0, |index| index + 1);
            let mut next = 0u32;
            for (index, &count) in counts.iter().take(longest).enumerate() {
                next += u32::from(count);
                if next >= 1 << (index + 1) {
                    return Err(damaged(
                        "a Huffman table has more codes than its lengths have room for",
                        at,
                    ));
                }
                next <<= 1;
            }
            let table = Huffman {
                counts,
                symbols: body.take(total)?.to_vec(),
            };
            if class == 0 {
                self.dc[slot] = Some(table);
            } else {
                self.ac[slot] = Some(table);
            }
        }
        Ok(self)
    }

    /// The tables after a DRI segment, which sets the restart interval.
    fn with_restart(mut self, segment_body: &[u8], at: usize) -> Result<Self, Error> {
        let mut body = Body::of("restart interval", segment_body, at);
        self.restart = body.u16()?;
        body.end()?;
        Ok(self)
    }
}

/// Everything before the first scan: the frame, its layout and colour, the tables defined so far, the byte
/// offsets of the frame header's marker and the first scan's, and whether that scan leaves some of the frame's channels to later scans
/// (`split`), as its first byte says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Header {
    pub frame: Frame,
    pub layout: Layout,
    pub colour: Colour,
    pub tables: Tables,
    pub frame_at: usize,
    pub scan_at: usize,
    pub split: bool,
}

/// The header of a file, read up to its first scan. The picture's size is checked against `limits` as soon as
/// the frame header is read.
pub(crate) fn header(file: &[u8], limits: Limits) -> Result<Header, Error> {
    if !file.starts_with(&[0xFF, code::SOI]) {
        return Err(Error::NotJpeg);
    }
    let mut at = 2;
    let mut found: Option<(Frame, Layout, usize)> = None;
    let mut tables = Tables::default();
    let (mut jfif, mut adobe) = (false, None);
    loop {
        let part = segment(file, at)?;
        match part.code {
            code::SOF0 | code::SOF1 | code::SOF2 => {
                if found.is_some() {
                    return Err(unread(part.code, part.at));
                }
                let frame = frame(part.code, part.body, part.at)?;
                let pixels = u64::from(frame.width) * u64::from(frame.height);
                if frame.width > limits.most_side
                    || frame.height > limits.most_side
                    || pixels > limits.most_pixels
                {
                    return Err(Error::TooLarge {
                        width: frame.width,
                        height: frame.height,
                        at: part.at,
                    });
                }
                let layout = layout(&frame, part.at)?;
                found = Some((frame, layout, part.at));
            }
            code::SOS => {
                let Some((frame, layout, frame_at)) = found else {
                    return Err(damaged("it has a scan before any frame header", part.at));
                };
                let colour = colour(&frame, jfif, adobe, frame_at)?;
                let frame_channels = frame.components.len();
                return Ok(Header {
                    frame,
                    layout,
                    colour,
                    tables,
                    frame_at,
                    scan_at: part.at,
                    split: part
                        .body
                        .first()
                        .is_none_or(|&count| usize::from(count) != frame_channels),
                });
            }
            code::DQT | code::DHT | code::DRI => tables = tables.after(&part)?,
            code::APP0 => jfif |= part.body.len() >= 14 && part.body.starts_with(b"JFIF\0"),
            code::APP14 => {
                if part.body.len() >= 12 && part.body.starts_with(b"Adobe") {
                    adobe = Some(part.body[11]);
                }
            }
            code::APP0..=code::APP15 | code::COM => {}
            other => return Err(unread(other, part.at)),
        }
        at = part.next;
    }
}

/// Why a marker that is none of the ones read before a scan, or between scans, is refused.
pub(crate) fn unread(code: u8, at: usize) -> Error {
    match code {
        code::SOI => damaged("it has a second start-of-image marker", at),
        code::EOI => damaged("it ends before any scan", at),
        code::SOF0..=code::SOF2 => damaged("it has a second frame header", at),
        code::RST0..=code::RST7 => damaged("it has a restart marker outside a scan", at),
        code::TEM => damaged(
            "it has a TEM marker, which only arithmetic coding may use",
            at,
        ),
        code::SOF3 => not_read("it is a lossless JPEG", at),
        0xC5..=0xC7 | 0xCD..=code::SOF15 | code::DHP | code::EXP => {
            not_read("it is a hierarchical JPEG", at)
        }
        0xC9..=0xCB | code::DAC => not_read("it uses arithmetic coding", at),
        code::DNL => not_read(
            "its height comes after the first scan, in a DNL segment",
            at,
        ),
        code::JPG | 0xF0..=0xFD => not_read(
            format!("it has a marker (0x{code:02X}) of a JPEG extension"),
            at,
        ),
        _ => damaged(
            format!("it has a marker (0x{code:02X}) that the format keeps unused"),
            at,
        ),
    }
}

impl Header {
    /// The most bytes decoding this picture holds at once, beside the file itself and a few tables: its pixels,
    /// three bytes each; every coefficient, two bytes each, for a progressive file, or every sample, a byte each,
    /// for a sequential one whose first scan leaves channels to later scans, since neither can be turned to pixels
    /// until its last scan is read; the rows of samples held while a row of units is turned to pixels; and where
    /// chroma is stored smaller than luma, a row of each of its two channels at full size.
    pub(crate) fn memory(&self) -> u64 {
        let frame = &self.frame;
        let pixels = 3 * u64::from(frame.width) * u64::from(frame.height);
        let bytes_kept = match (frame.progressive, self.split) {
            (true, _) => 2,
            (false, true) => 1,
            (false, false) => 0,
        };
        let channels: u64 = (0..frame.components.len())
            .map(|channel| {
                let (across, down) = frame.stored(channel);
                let (across, down) = (across as u64, down as u64);
                let rows = 8 * frame.unit(channel).1 as u64 + 2;
                64 * across * down * bytes_kept + rows * 8 * across
            })
            .sum();
        let widened = match self.layout {
            Layout::Full => 0,
            _ => 2 * (u64::from(frame.width) + 1),
        };
        pixels + channels + widened
    }
}

/// One channel of a scan: its index among the frame's channels, and the DC and AC Huffman tables it uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScanComponent {
    pub index: usize,
    pub dc: usize,
    pub ac: usize,
}

/// A scan's header: its channels, in the frame's order; the first and last coefficient it codes, 0 to 63; and
/// the bit position its coefficients were cut at by an earlier scan (`high`, 0 for a first pass) and are cut at
/// by this one (`low`). A sequential file's scans code every coefficient whole: 0 to 63, with `high` and `low` 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scan {
    pub components: Vec<ScanComponent>,
    pub first: u8,
    pub last: u8,
    pub high: u8,
    pub low: u8,
}

/// The scan a start-of-scan segment describes, checked against the frame and the tables in force: its channels
/// are the frame's, in order; several channels together hold at most ten blocks a unit; the coefficients it
/// codes suit the kind of file; each quantisation and Huffman table it will use is defined; and its DC tables'
/// symbols are 0 to 15.
pub(crate) fn scan(
    segment_body: &[u8],
    at: usize,
    frame: &Frame,
    tables: &Tables,
) -> Result<Scan, Error> {
    let mut body = Body::of("scan header", segment_body, at);
    let count = usize::from(body.u8()?);
    if count == 0 || count > frame.components.len() {
        return Err(damaged(
            format!(
                "a scan has {count} channels, and the picture {}",
                frame.components.len()
            ),
            at,
        ));
    }
    let mut components: Vec<ScanComponent> = Vec::with_capacity(4);
    for _ in 0..count {
        let (id, selectors) = (body.u8()?, body.u8()?);
        let (dc, ac) = (usize::from(selectors >> 4), usize::from(selectors & 15));
        let Some(index) = frame
            .components
            .iter()
            .position(|component| component.id == id)
        else {
            return Err(damaged(
                format!("a scan names channel {id}, which the picture doesn't have"),
                at,
            ));
        };
        if components
            .last()
            .is_some_and(|earlier| earlier.index >= index)
        {
            return Err(damaged(
                "a scan's channels are not in the picture's order, each once",
                at,
            ));
        }
        if dc > 3 || ac > 3 {
            return Err(damaged(
                format!("a scan names Huffman tables {dc} and {ac}, past the fourth"),
                at,
            ));
        }
        components.push(ScanComponent { index, dc, ac });
    }
    let (first, last, bits) = (body.u8()?, body.u8()?, body.u8()?);
    let (high, low) = (bits >> 4, bits & 15);
    body.end()?;

    let blocks: u32 = components
        .iter()
        .map(|c| u32::from(frame.components[c.index].h) * u32::from(frame.components[c.index].v))
        .sum();
    if count > 1 && blocks > 10 {
        return Err(damaged(
            format!("a scan of {count} channels holds {blocks} blocks a unit, over 10"),
            at,
        ));
    }
    let spectral = format!("coefficients {first} to {last}, bit positions {high} and {low}");
    if !frame.progressive {
        if (first, last, high, low) != (0, 63, 0, 0) {
            return Err(damaged(
                format!("a scan of a sequential file codes {spectral}, not all of them whole"),
                at,
            ));
        }
    } else {
        let dc_alone = first == 0 && last == 0;
        let ac_alone = first > 0 && first <= last && last <= 63 && count == 1;
        let refines = high == 0 || high == low + 1;
        if !(dc_alone || ac_alone) || !refines || low > 13 {
            return Err(damaged(
                format!("a scan of a progressive file codes {spectral}, which no scan may"),
                at,
            ));
        }
    }
    // a scan that refines DC coefficients reads bits alone, with no table
    let needs_dc = first == 0 && high == 0;
    let needs_ac = last > 0;
    for component in &components {
        let quant = frame.components[component.index].quant;
        if tables.quant[quant].is_none() {
            return Err(damaged(
                format!("a scan's channel uses quantisation table {quant}, which isn't defined"),
                at,
            ));
        }
        if needs_dc {
            let slot = component.dc;
            let Some(table) = &tables.dc[slot] else {
                return Err(damaged(
                    format!("a scan uses DC Huffman table {slot}, which isn't defined"),
                    at,
                ));
            };
            // a DC symbol is a number of bits
            if let Some(symbol) = table.symbols.iter().find(|&&symbol| symbol > 15) {
                return Err(damaged(
                    format!(
                        "a scan uses DC Huffman table {slot}, which has the symbol {symbol}, past 15"
                    ),
                    at,
                ));
            }
        }
        if needs_ac && tables.ac[component.ac].is_none() {
            return Err(damaged(
                format!(
                    "a scan uses AC Huffman table {}, which isn't defined",
                    component.ac
                ),
                at,
            ));
        }
    }
    Ok(Scan {
        components,
        first,
        last,
        high,
        low,
    })
}

/// How far the scans read so far have taken each coefficient of each channel: `None` for one no scan has coded,
/// else the bit position it has been coded down to, 0 when it is whole. And how many scans there have been.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Progress {
    bits: Vec<[Option<u8>; 64]>,
    scans: u32,
}

impl Progress {
    /// Before any scan of a frame.
    pub(crate) fn of(frame: &Frame) -> Self {
        Self {
            bits: vec![[None; 64]; frame.components.len()],
            scans: 0,
        }
    }

    /// The progress after one more scan, whose header is at byte `at`. The scan is refused if it is past
    /// `MOST_SCANS`, if it codes a coefficient an earlier scan already took as far, if it refines one that isn't
    /// at the bit position it refines from, or if it codes a channel's AC coefficients before its DC.
    pub(crate) fn after(mut self, scan: &Scan, at: usize) -> Result<Self, Error> {
        self.scans += 1;
        if self.scans > MOST_SCANS {
            return Err(too_much_work(
                format!("it has more than {MOST_SCANS} scans"),
                at,
            ));
        }
        for component in &scan.components {
            let bits = &mut self.bits[component.index];
            if scan.first > 0 && bits[0].is_none() {
                return Err(damaged(
                    "a scan codes a channel's AC coefficients before its DC",
                    at,
                ));
            }
            for bit in &mut bits[usize::from(scan.first)..=usize::from(scan.last)] {
                match (*bit, scan.high) {
                    (None, 0) => {}
                    (Some(reached), high) if high > 0 && reached == high => {}
                    (None, _) => {
                        return Err(damaged("a scan refines coefficients no scan has coded", at));
                    }
                    (Some(_), 0) => {
                        return Err(damaged(
                            "a scan codes coefficients an earlier scan coded",
                            at,
                        ));
                    }
                    (Some(_), _) => {
                        return Err(damaged(
                            "a scan refines coefficients from a bit they aren't at",
                            at,
                        ));
                    }
                }
                *bit = Some(scan.low);
            }
        }
        Ok(self)
    }

    /// Whether every coefficient of every channel is whole.
    pub(crate) fn finished(&self) -> bool {
        self.bits.iter().flatten().all(|&bit| bit == Some(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANY: Limits = Limits {
        most_side: u32::MAX,
        most_pixels: u64::MAX,
    };

    /// A segment: its marker, its length and its body.
    fn part(code: u8, body: &[u8]) -> Vec<u8> {
        let length = u16::try_from(body.len() + 2).unwrap().to_be_bytes();
        [&[0xFF, code], &length[..], body].concat()
    }

    /// A frame header's body, 8-bit, for channels given as (id, h, v, quantisation table).
    fn sof(width: u16, height: u16, channels: &[(u8, u8, u8, u8)]) -> Vec<u8> {
        let mut body = vec![8];
        body.extend(height.to_be_bytes());
        body.extend(width.to_be_bytes());
        body.push(channels.len() as u8);
        for &(id, h, v, quant) in channels {
            body.extend([id, h << 4 | v, quant]);
        }
        body
    }

    const YCC_420: [(u8, u8, u8, u8); 3] = [(1, 2, 2, 0), (2, 1, 1, 1), (3, 1, 1, 1)];

    /// A file of these segments between a start-of-image marker and a scan marker.
    fn file(parts: &[Vec<u8>]) -> Vec<u8> {
        [
            vec![0xFF, code::SOI],
            parts.concat(),
            part(code::SOS, &[]),
            vec![0xFF, code::EOI],
        ]
        .concat()
    }

    /// A file whose frame has these channels, with a JFIF marker.
    fn with_channels(channels: &[(u8, u8, u8, u8)]) -> Result<Header, Error> {
        let jfif = part(code::APP0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
        header(
            &file(&[jfif, part(code::SOF0, &sof(16, 16, channels))]),
            ANY,
        )
    }

    /// The message of the error a result holds.
    fn refusal<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
        result.unwrap_err().to_string()
    }

    #[test]
    fn a_header_is_read_up_to_its_first_scan() {
        let bytes = file(&[
            part(code::COM, b"a comment"),
            part(code::SOF2, &sof(640, 480, &YCC_420)),
        ]);
        let header = header(&bytes, ANY).unwrap();
        assert!(header.frame.progressive);
        assert_eq!((header.frame.width, header.frame.height), (640, 480));
        assert_eq!(header.layout, Layout::HalfBoth);
        assert_eq!(header.colour, Colour::YCbCr);
        assert_eq!(
            &bytes[header.scan_at..header.scan_at + 2],
            [0xFF, code::SOS]
        );
    }

    #[test]
    fn a_file_that_doesnt_start_as_a_jpeg_is_not_one() {
        for bytes in [&b""[..], &[0xFF], &[0xFF, 0xD9, 0xFF, 0xD8], b"\x89PNG\r\n"] {
            assert_eq!(header(bytes, ANY), Err(Error::NotJpeg));
        }
    }

    #[test]
    fn a_file_that_ends_inside_its_header_is_cut_short() {
        let whole = file(&[part(code::SOF0, &sof(16, 16, &YCC_420))]);
        for length in 2..whole.len() - 6 {
            let cut = header(&whole[..length], ANY);
            assert!(
                matches!(cut, Err(Error::CutShort { .. })),
                "{length}: {cut:?}"
            );
        }
    }

    #[test]
    fn bytes_between_segments_are_refused_and_fill_bytes_are_not() {
        let frame = part(code::SOF0, &sof(16, 16, &YCC_420));
        let stray = [vec![0xFF, code::SOI, 0x00], frame.clone()].concat();
        assert_eq!(
            refusal(header(&stray, ANY)),
            "it is damaged: there are bytes that belong to no segment where a marker should be (byte 2)"
        );
        let filled = file(&[vec![0xFF, 0xFF, 0xFF], frame]);
        assert!(header(&filled, ANY).is_ok());
        let stuffed = [vec![0xFF, code::SOI, 0xFF, 0x00], part(code::SOS, &[])].concat();
        assert_eq!(
            refusal(header(&stuffed, ANY)),
            "it is damaged: there is a stuffed zero byte outside a scan (byte 2)"
        );
        let no_length = [vec![0xFF, code::SOI, 0xFF, code::COM, 0, 1]].concat();
        assert!(
            refusal(header(&no_length, ANY))
                .contains("under the two bytes the length itself takes")
        );
    }

    #[test]
    fn markers_out_of_place_are_refused() {
        let frame = part(code::SOF0, &sof(16, 16, &YCC_420));
        let cases: [(Vec<u8>, &str); 5] = [
            (
                file(&[]),
                "it is damaged: it has a scan before any frame header (byte 2)",
            ),
            (
                file(&[frame.clone(), frame.clone()]),
                "it is damaged: it has a second frame header (byte 21)",
            ),
            (
                file(&[vec![0xFF, code::SOI]]),
                "it is damaged: it has a second start-of-image marker (byte 2)",
            ),
            (
                file(&[vec![0xFF, code::EOI]]),
                "it is damaged: it ends before any scan (byte 2)",
            ),
            (
                file(&[vec![0xFF, code::RST0]]),
                "it is damaged: it has a restart marker outside a scan (byte 2)",
            ),
        ];
        for (bytes, message) in cases {
            assert_eq!(refusal(header(&bytes, ANY)), message);
        }
    }

    #[test]
    fn kinds_of_jpeg_that_are_not_read_are_named() {
        let cases = [
            (
                code::SOF3,
                "it is a lossless JPEG, which is not read (byte 2)",
            ),
            (
                0xC5,
                "it is a hierarchical JPEG, which is not read (byte 2)",
            ),
            (
                0xC9,
                "it uses arithmetic coding, which is not read (byte 2)",
            ),
            (
                0xCA,
                "it uses arithmetic coding, which is not read (byte 2)",
            ),
            (
                code::DAC,
                "it uses arithmetic coding, which is not read (byte 2)",
            ),
            (
                code::DHP,
                "it is a hierarchical JPEG, which is not read (byte 2)",
            ),
            (
                code::DNL,
                "its height comes after the first scan, in a DNL segment, which is not read (byte 2)",
            ),
            (
                0xF7,
                "it has a marker (0xF7) of a JPEG extension, which is not read (byte 2)",
            ),
        ];
        for (code, message) in cases {
            assert_eq!(
                refusal(header(&file(&[part(code, &sof(16, 16, &YCC_420))]), ANY)),
                message
            );
        }
        let unused = file(&[part(0x4F, &[])]);
        assert_eq!(
            refusal(header(&unused, ANY)),
            "it is damaged: it has a marker (0x4F) that the format keeps unused (byte 2)"
        );
    }

    #[test]
    fn a_frame_that_is_not_read_says_why() {
        let with_body = |body: Vec<u8>| refusal(header(&file(&[part(code::SOF0, &body)]), ANY));
        let mut twelve = sof(16, 16, &YCC_420);
        twelve[0] = 12;
        assert_eq!(
            with_body(twelve),
            "it has 12-bit samples, which is not read (byte 2)"
        );
        assert!(with_body(sof(16, 0, &YCC_420)).starts_with("its height comes later in the file"));
        assert_eq!(
            with_body(sof(0, 16, &YCC_420)),
            "it is damaged: its width is 0 (byte 2)"
        );
        assert!(
            with_body(sof(16, 16, &[(1, 1, 1, 0), (2, 1, 1, 0)]))
                .starts_with("it has 2 channels, not one")
        );
        assert!(with_body(sof(16, 16, &[])).starts_with("it has 0 channels"));
        assert!(
            with_body(sof(16, 16, &[(1, 0, 1, 0)]))
                .contains("channel 1's sampling factors are 0x1")
        );
        assert!(
            with_body(sof(16, 16, &[(1, 5, 1, 0)]))
                .contains("channel 1's sampling factors are 5x1")
        );
        assert!(
            with_body(sof(16, 16, &[(7, 1, 1, 4)]))
                .contains("channel 7 names quantisation table 4")
        );
        assert!(
            with_body(sof(16, 16, &[(1, 2, 2, 0), (1, 1, 1, 0), (3, 1, 1, 0)]))
                .contains("two channels have the id 1")
        );
        let mut long = sof(16, 16, &YCC_420);
        long.push(0);
        assert!(
            with_body(long).contains("its frame header segment is longer than what it should hold")
        );
        let mut short = sof(16, 16, &YCC_420);
        short.pop();
        assert!(
            with_body(short)
                .contains("its frame header segment is shorter than what it should hold")
        );
    }

    #[test]
    fn a_picture_over_the_limits_is_refused_from_its_frame_header() {
        // nothing after the frame header is read: the file ends there
        let bytes = [
            vec![0xFF, code::SOI],
            part(code::SOF0, &sof(20_000, 10, &YCC_420)),
        ]
        .concat();
        let too_large = Err(Error::TooLarge {
            width: 20_000,
            height: 10,
            at: 2,
        });
        assert_eq!(
            header(
                &bytes,
                Limits {
                    most_side: 16_384,
                    most_pixels: u64::MAX
                }
            ),
            too_large
        );
        assert_eq!(
            header(
                &bytes,
                Limits {
                    most_side: 20_000,
                    most_pixels: 199_999
                }
            ),
            too_large
        );
        let within = header(
            &bytes,
            Limits {
                most_side: 20_000,
                most_pixels: 200_000,
            },
        );
        assert!(matches!(within, Err(Error::CutShort { .. })), "{within:?}");
        assert_eq!(
            Error::TooLarge {
                width: 20_000,
                height: 10,
                at: 2
            }
            .to_string(),
            "it is 20000 × 10, over the limits it was opened with (byte 2)"
        );
    }

    #[test]
    fn the_layouts_read_are_the_four_by_ratio() {
        let layout_of =
            |channels: &[(u8, u8, u8, u8)]| with_channels(channels).map(|header| header.layout);
        let ycc = |first: (u8, u8), rest: (u8, u8)| {
            layout_of(&[
                (1, first.0, first.1, 0),
                (2, rest.0, rest.1, 1),
                (3, rest.0, rest.1, 1),
            ])
        };
        assert_eq!(ycc((1, 1), (1, 1)), Ok(Layout::Full));
        assert_eq!(ycc((2, 1), (2, 1)), Ok(Layout::Full));
        assert_eq!(ycc((2, 1), (1, 1)), Ok(Layout::HalfWidth));
        assert_eq!(ycc((2, 2), (1, 2)), Ok(Layout::HalfWidth));
        assert_eq!(ycc((4, 1), (2, 1)), Ok(Layout::HalfWidth));
        assert_eq!(ycc((1, 2), (1, 1)), Ok(Layout::HalfHeight));
        assert_eq!(ycc((2, 2), (2, 1)), Ok(Layout::HalfHeight));
        assert_eq!(ycc((2, 2), (1, 1)), Ok(Layout::HalfBoth));
        assert_eq!(ycc((4, 4), (2, 2)), Ok(Layout::HalfBoth));
        // a single channel is whole, whatever its factors
        assert_eq!(layout_of(&[(1, 3, 2, 0)]), Ok(Layout::Full));
        let other = "its chroma is stored in a layout other than 4:4:4, 4:2:2, 4:2:0 or 4:4:0";
        for (first, rest) in [
            ((4, 1), (1, 1)),
            ((1, 1), (2, 2)),
            ((3, 1), (2, 1)),
            ((2, 4), (1, 1)),
            ((3, 3), (1, 1)),
        ] {
            assert!(
                refusal(ycc(first, rest)).starts_with(other),
                "{first:?} {rest:?}"
            );
        }
        let unlike = layout_of(&[(1, 2, 2, 0), (2, 1, 1, 1), (3, 2, 1, 1)]);
        assert_eq!(
            refusal(unlike),
            format!("{other} (sampling factors 2x2, 1x1, 2x1), which is not read (byte 20)")
        );
    }

    #[test]
    fn a_fourth_channel_is_stored_as_the_first_is() {
        let adobe = |transform: u8| {
            part(
                code::APP14,
                &[b"Adobe\0\x64\0\0\0\0".as_slice(), &[transform]].concat(),
            )
        };
        let four = |k: (u8, u8)| {
            let channels = [(1, 2, 2, 0), (2, 1, 1, 0), (3, 1, 1, 0), (4, k.0, k.1, 0)];
            header(
                &file(&[adobe(2), part(code::SOF0, &sof(16, 16, &channels))]),
                ANY,
            )
        };
        assert_eq!(
            four((2, 2)).map(|header| (header.layout, header.colour)),
            Ok((Layout::HalfBoth, Colour::Ycck))
        );
        assert_eq!(
            refusal(four((1, 1))),
            "its fourth channel is not stored at its first's resolution (sampling factors 2x2, 1x1, 1x1, 1x1), \
             which is not read (byte 18)"
        );
    }

    #[test]
    fn the_colour_is_decided_as_libjpeg_turbo_decides_it() {
        let jfif = part(code::APP0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
        let adobe = |transform: u8| {
            part(
                code::APP14,
                &[b"Adobe\0\x64\0\0\0\0".as_slice(), &[transform]].concat(),
            )
        };
        let colour_of = |markers: &[Vec<u8>], ids: &[u8]| {
            let channels: Vec<(u8, u8, u8, u8)> = ids.iter().map(|&id| (id, 1, 1, 0)).collect();
            let frame = part(code::SOF0, &sof(16, 16, &channels));
            header(&file(&[markers.concat(), frame]), ANY).map(|header| header.colour)
        };
        assert_eq!(colour_of(&[], &[1]), Ok(Colour::Grey));
        assert_eq!(colour_of(&[adobe(0)], &[1]), Ok(Colour::Grey));
        assert_eq!(
            colour_of(std::slice::from_ref(&jfif), &[1, 2, 3]),
            Ok(Colour::YCbCr)
        );
        // JFIF wins over Adobe, and over the ids
        assert_eq!(
            colour_of(&[jfif.clone(), adobe(0)], b"RGB"),
            Ok(Colour::YCbCr)
        );
        assert_eq!(colour_of(&[adobe(0)], &[1, 2, 3]), Ok(Colour::Rgb));
        assert_eq!(colour_of(&[adobe(1)], b"RGB"), Ok(Colour::YCbCr));
        assert_eq!(colour_of(&[], b"RGB"), Ok(Colour::Rgb));
        assert_eq!(colour_of(&[], &[1, 2, 3]), Ok(Colour::YCbCr));
        assert_eq!(colour_of(&[], &[0, 1, 2]), Ok(Colour::YCbCr));
        assert_eq!(colour_of(&[adobe(0)], &[1, 2, 3, 4]), Ok(Colour::Cmyk));
        assert_eq!(
            colour_of(&[jfif.clone(), adobe(2)], &[1, 2, 3, 4]),
            Ok(Colour::Ycck)
        );
        // the last Adobe marker is the one that counts, and one too short to hold a transform is none
        assert_eq!(
            colour_of(&[adobe(0), adobe(2)], &[1, 2, 3, 4]),
            Ok(Colour::Ycck)
        );
        assert_eq!(
            colour_of(&[part(code::APP14, b"Adobe\0\x64\0\0\0\0")], &[1, 2, 3]),
            Ok(Colour::YCbCr)
        );
        assert_eq!(
            refusal(colour_of(&[jfif], &[1, 2, 3, 4])),
            "it has four channels and no Adobe marker to say what they are, which is not read (byte 20)"
        );
        assert!(
            refusal(colour_of(&[adobe(2)], &[1, 2, 3]))
                .starts_with("its Adobe marker gives 3 channels the colour transform 2")
        );
        assert!(
            refusal(colour_of(&[adobe(1)], &[1, 2, 3, 4]))
                .starts_with("its Adobe marker gives 4 channels the colour transform 1")
        );
        // a transform no file should have, which zune-jpeg refuses anywhere, so the fuzz targets can't check it
        for ids in [[1, 2, 3].as_slice(), &[1, 2, 3, 4]] {
            assert!(
                refusal(colour_of(&[adobe(255)], ids))
                    .contains("channels the colour transform 255")
            );
        }
    }

    #[test]
    fn quantisation_tables_are_read_narrow_and_wide() {
        let narrow: Vec<u8> = (1..=64).collect();
        let wide: Vec<u8> = (1..=64u16)
            .flat_map(|value| (value * 300).to_be_bytes())
            .collect();
        let body = [&[0x00][..], &narrow, &[0x13], &wide].concat();
        let tables = Tables::default().with_quant(&body, 7).unwrap();
        assert_eq!(tables.quant[0].unwrap()[..3], [1, 2, 3]);
        assert_eq!(tables.quant[3].unwrap()[61..], [18_600, 18_900, 19_200]);
        assert!(tables.quant[1].is_none() && tables.quant[2].is_none());
        // a later table replaces an earlier one
        let again = tables
            .with_quant(&[&[0x00][..], &[9; 64]].concat(), 7)
            .unwrap();
        assert_eq!(again.quant[0].unwrap(), [9; 64]);

        let refused = |body: &[u8]| refusal(Tables::default().with_quant(body, 7));
        assert_eq!(
            refused(&[0x20]),
            "it is damaged: a quantisation table has the precision 2, not 0 or 1 (byte 7)"
        );
        assert_eq!(
            refused(&[0x04]),
            "it is damaged: a quantisation table is numbered 4, past the fourth (byte 7)"
        );
        assert!(
            refused(&[&[0x00][..], &narrow[..63]].concat())
                .contains("its quantisation table segment is shorter")
        );
        assert!(
            refused(&[&[0x10][..], &narrow].concat())
                .contains("its quantisation table segment is shorter")
        );
    }

    /// A Huffman table's bytes: its class and number, its counts, and as many symbols as the counts say.
    fn dht(first: u8, counts: [u8; 16]) -> Vec<u8> {
        let total: usize = counts.iter().map(|&count| usize::from(count)).sum();
        [&[first][..], &counts, &vec![0; total]].concat()
    }

    #[test]
    fn huffman_tables_are_read_and_their_codes_checked() {
        let mut counts = [0; 16];
        counts[1] = 3; // three codes of two bits, leaving 11 free
        let tables = Tables::default()
            .with_huffman(&[dht(0x00, counts), dht(0x13, counts)].concat(), 7)
            .unwrap();
        assert_eq!(tables.dc[0].as_ref().unwrap().symbols.len(), 3);
        assert_eq!(tables.ac[3].as_ref().unwrap().counts, counts);
        assert!(tables.dc[3].is_none() && tables.ac[0].is_none());

        let refused = |body: &[u8]| refusal(Tables::default().with_huffman(body, 7));
        assert_eq!(
            refused(&dht(0x20, counts)),
            "it is damaged: a Huffman table has the class 2, not 0 or 1 (byte 7)"
        );
        assert_eq!(
            refused(&dht(0x04, counts)),
            "it is damaged: a Huffman table is numbered 4, past the fourth (byte 7)"
        );
        let room =
            "it is damaged: a Huffman table has more codes than its lengths have room for (byte 7)";
        counts[1] = 4; // all four codes of two bits, the code of all ones among them
        assert_eq!(refused(&dht(0x00, counts)), room);
        counts[1] = 5;
        assert_eq!(refused(&dht(0x00, counts)), room);
        // two codes of one bit use the code 1
        let mut full = [0; 16];
        full[0] = 2;
        assert_eq!(refused(&dht(0x00, full)), room);
        // one code of one bit and two of two: 0, 10, 11
        full = [0; 16];
        (full[0], full[1]) = (1, 2);
        assert_eq!(refused(&dht(0x00, full)), room);
        // every length full but for the last code: 255 of 16 bits is the most a table can hold after none shorter
        let mut many = [0; 16];
        many[15] = 255;
        assert!(Tables::default().with_huffman(&dht(0x00, many), 7).is_ok());
        let mut over = [0; 16];
        (over[14], over[15]) = (255, 2);
        assert_eq!(
            refused(&dht(0x00, over)),
            "it is damaged: a Huffman table has 257 codes, over 256 (byte 7)"
        );
        let short = dht(0x00, counts);
        assert!(refused(&short[..10]).contains("its Huffman table segment is shorter"));
        counts[1] = 3;
        let short = dht(0x00, counts);
        assert!(
            refused(&short[..short.len() - 1]).contains("its Huffman table segment is shorter")
        );
    }

    #[test]
    fn the_restart_interval_is_two_bytes() {
        assert_eq!(
            Tables::default()
                .with_restart(&[0x01, 0x02], 7)
                .unwrap()
                .restart,
            258
        );
        assert!(
            refusal(Tables::default().with_restart(&[1], 7))
                .contains("its restart interval segment is shorter")
        );
        assert!(
            refusal(Tables::default().with_restart(&[0, 1, 2], 7))
                .contains("its restart interval segment is longer")
        );
    }

    fn a_frame(progressive: bool, channels: &[(u8, u8, u8, u8)]) -> Frame {
        let code = if progressive { code::SOF2 } else { code::SOF0 };
        frame(code, &sof(64, 64, channels), 0).unwrap()
    }

    /// Tables with DC and AC Huffman tables 0 and 1 defined.
    fn some_tables() -> Tables {
        let mut counts = [0; 16];
        counts[1] = 3;
        let both = [
            dht(0x00, counts),
            dht(0x01, counts),
            dht(0x10, counts),
            dht(0x11, counts),
        ]
        .concat();
        // and 8-bit quantisation tables 0 and 1
        let quant = [vec![0], vec![1; 64], vec![1], vec![1; 64]].concat();
        Tables::default()
            .with_huffman(&both, 0)
            .unwrap()
            .with_quant(&quant, 0)
            .unwrap()
    }

    #[test]
    fn a_scan_needs_its_channels_quantisation_tables() {
        // the frame's chroma names table 1, and only table 0 is defined
        let mut tables = some_tables();
        tables.quant[1] = None;
        let frame = a_frame(false, &YCC_420);
        assert!(scan(&sos(&[(1, 0, 0)], 0, 63, 0, 0), 9, &frame, &tables).is_ok());
        assert_eq!(
            refusal(scan(&sos(&ALL, 0, 63, 0, 0), 9, &frame, &tables)),
            "it is damaged: a scan's channel uses quantisation table 1, which isn't defined (byte 9)"
        );
    }

    /// A scan header's body, for channels given as (id, DC table, AC table).
    fn sos(channels: &[(u8, u8, u8)], first: u8, last: u8, high: u8, low: u8) -> Vec<u8> {
        let mut body = vec![channels.len() as u8];
        for &(id, dc, ac) in channels {
            body.extend([id, dc << 4 | ac]);
        }
        body.extend([first, last, high << 4 | low]);
        body
    }

    const ALL: [(u8, u8, u8); 3] = [(1, 0, 0), (2, 1, 1), (3, 1, 1)];

    #[test]
    fn a_sequential_scan_is_read() {
        let frame = a_frame(false, &YCC_420);
        let read = scan(&sos(&ALL, 0, 63, 0, 0), 9, &frame, &some_tables()).unwrap();
        assert_eq!(read.components.len(), 3);
        assert_eq!(
            read.components[1],
            ScanComponent {
                index: 1,
                dc: 1,
                ac: 1
            }
        );
        assert_eq!((read.first, read.last, read.high, read.low), (0, 63, 0, 0));
        let one = scan(&sos(&[(3, 0, 1)], 0, 63, 0, 0), 9, &frame, &some_tables()).unwrap();
        assert_eq!(
            one.components,
            [ScanComponent {
                index: 2,
                dc: 0,
                ac: 1
            }]
        );
    }

    #[test]
    fn a_scan_that_breaks_the_rules_is_refused() {
        let tables = some_tables();
        let sequential = a_frame(false, &YCC_420);
        let refused = |frame: &Frame, body: Vec<u8>| refusal(scan(&body, 9, frame, &tables));
        let cases: [(Vec<u8>, &str); 9] = [
            (
                sos(&[], 0, 63, 0, 0),
                "a scan has 0 channels, and the picture 3",
            ),
            (
                sos(&[(1, 0, 0), (2, 0, 0), (3, 0, 0), (4, 0, 0)], 0, 63, 0, 0),
                "a scan has 4 channels, and the picture 3",
            ),
            (
                sos(&[(9, 0, 0)], 0, 63, 0, 0),
                "a scan names channel 9, which the picture doesn't have",
            ),
            (
                sos(&[(2, 0, 0), (1, 0, 0)], 0, 63, 0, 0),
                "a scan's channels are not in the picture's order, each once",
            ),
            (
                sos(&[(1, 0, 0), (1, 0, 0)], 0, 63, 0, 0),
                "a scan's channels are not in the picture's order, each once",
            ),
            (
                sos(&[(1, 4, 0)], 0, 63, 0, 0),
                "a scan names Huffman tables 4 and 0, past the fourth",
            ),
            (
                sos(&[(1, 2, 0)], 0, 63, 0, 0),
                "a scan uses DC Huffman table 2, which isn't defined",
            ),
            (
                sos(&[(1, 0, 3)], 0, 63, 0, 0),
                "a scan uses AC Huffman table 3, which isn't defined",
            ),
            (
                sos(&ALL, 0, 62, 0, 0),
                "a scan of a sequential file codes coefficients 0 to 62, bit positions 0 and 0, not all of them whole",
            ),
        ];
        for (body, message) in cases {
            assert_eq!(
                refused(&sequential, body),
                format!("it is damaged: {message} (byte 9)")
            );
        }
        let mut long = sos(&ALL, 0, 63, 0, 0);
        long.push(0);
        assert!(refused(&sequential, long).contains("its scan header segment is longer"));
        assert!(refused(&sequential, vec![1, 1]).contains("its scan header segment is shorter"));
        // 4:2:0 with every factor doubled: 16 + 4 + 4 blocks a unit when the channels are together
        let large = a_frame(false, &[(1, 4, 4, 0), (2, 2, 2, 0), (3, 2, 2, 0)]);
        assert!(
            refused(&large, sos(&ALL, 0, 63, 0, 0))
                .contains("a scan of 3 channels holds 24 blocks a unit, over 10")
        );
        assert!(scan(&sos(&[(1, 0, 0)], 0, 63, 0, 0), 9, &large, &tables).is_ok());
    }

    #[test]
    fn a_progressive_scan_codes_dc_alone_or_one_channels_ac() {
        let (frame, tables) = (a_frame(true, &YCC_420), some_tables());
        let read = |body: Vec<u8>| scan(&body, 9, &frame, &tables);
        assert!(read(sos(&ALL, 0, 0, 0, 1)).is_ok());
        assert!(read(sos(&ALL, 0, 0, 1, 0)).is_ok());
        assert!(read(sos(&[(2, 1, 1)], 1, 5, 0, 2)).is_ok());
        assert!(read(sos(&[(2, 1, 1)], 6, 63, 2, 1)).is_ok());
        assert!(read(sos(&[(1, 0, 0)], 63, 63, 0, 13)).is_ok());
        for body in [
            sos(&ALL, 0, 63, 0, 0),         // DC and AC together
            sos(&ALL, 1, 5, 0, 0),          // AC of several channels
            sos(&[(1, 0, 0)], 5, 4, 0, 0),  // a band that ends before it starts
            sos(&[(1, 0, 0)], 1, 64, 0, 0), // past the last coefficient
            sos(&[(1, 0, 0)], 1, 5, 3, 1),  // refines by two bits
            sos(&[(1, 0, 0)], 1, 5, 1, 1),  // refines by none
            sos(&[(1, 0, 0)], 1, 5, 0, 14), // cut too high
        ] {
            let message = refusal(read(body.clone()));
            assert!(
                message.contains("a scan of a progressive file codes")
                    && message.ends_with("which no scan may (byte 9)"),
                "{body:?}: {message}"
            );
        }
        // a scan that refines DC reads no table; a first DC scan needs its DC table, and an AC scan its AC table
        assert!(read(sos(&[(1, 3, 3)], 0, 0, 1, 0)).is_ok());
        assert!(
            refusal(read(sos(&[(1, 3, 0)], 0, 0, 0, 0)))
                .contains("DC Huffman table 3, which isn't defined")
        );
        assert!(read(sos(&[(1, 0, 3)], 0, 0, 0, 0)).is_ok());
        assert!(
            refusal(read(sos(&[(1, 0, 3)], 1, 5, 1, 0)))
                .contains("AC Huffman table 3, which isn't defined")
        );
    }

    /// A scan as the tests give one: its channels as (id, DC table, AC table), then first, last, high and low.
    type Pass<'a> = (&'a [(u8, u8, u8)], u8, u8, u8, u8);

    /// The progress after scans.
    fn progress(frame: &Frame, scans: &[Pass<'_>]) -> Result<Progress, Error> {
        let tables = some_tables();
        scans.iter().try_fold(
            Progress::of(frame),
            |so_far, &(channels, first, last, high, low)| {
                so_far.after(
                    &scan(&sos(channels, first, last, high, low), 9, frame, &tables)?,
                    9,
                )
            },
        )
    }

    const Y: [(u8, u8, u8); 1] = [(1, 0, 0)];
    const CB: [(u8, u8, u8); 1] = [(2, 1, 1)];
    const CR: [(u8, u8, u8); 1] = [(3, 1, 1)];

    #[test]
    fn scans_finish_a_picture_when_every_coefficient_is_whole() {
        let sequential = a_frame(false, &YCC_420);
        assert!(!Progress::of(&sequential).finished());
        assert!(
            progress(&sequential, &[(&ALL, 0, 63, 0, 0)])
                .unwrap()
                .finished()
        );
        let two = progress(
            &sequential,
            &[(&Y, 0, 63, 0, 0), (&[CB[0], CR[0]], 0, 63, 0, 0)],
        )
        .unwrap();
        assert!(two.finished());
        assert!(
            !progress(&sequential, &[(&Y, 0, 63, 0, 0), (&CB, 0, 63, 0, 0)])
                .unwrap()
                .finished()
        );

        let progressive = a_frame(true, &YCC_420);
        let scans: [Pass<'_>; 10] = [
            (&ALL, 0, 0, 0, 1),
            (&Y, 1, 5, 0, 2),
            (&CR, 1, 63, 0, 1),
            (&CB, 1, 63, 0, 1),
            (&Y, 6, 63, 0, 2),
            (&Y, 1, 63, 2, 1),
            (&ALL, 0, 0, 1, 0),
            (&CR, 1, 63, 1, 0),
            (&CB, 1, 63, 1, 0),
            (&Y, 1, 63, 1, 0),
        ];
        assert!(progress(&progressive, &scans).unwrap().finished());
        for count in 0..scans.len() {
            assert!(
                !progress(&progressive, &scans[..count]).unwrap().finished(),
                "{count} scans"
            );
        }
    }

    #[test]
    fn scans_out_of_order_are_refused() {
        let sequential = a_frame(false, &YCC_420);
        let twice = progress(&sequential, &[(&Y, 0, 63, 0, 0), (&Y, 0, 63, 0, 0)]);
        assert_eq!(
            refusal(twice),
            "it is damaged: a scan codes coefficients an earlier scan coded (byte 9)"
        );

        let progressive = a_frame(true, &YCC_420);
        let refused = |scans: &[Pass<'_>]| refusal(progress(&progressive, scans));
        assert_eq!(
            refused(&[(&Y, 1, 5, 0, 0)]),
            "it is damaged: a scan codes a channel's AC coefficients before its DC (byte 9)"
        );
        assert_eq!(
            refused(&[(&ALL, 0, 0, 1, 0)]),
            "it is damaged: a scan refines coefficients no scan has coded (byte 9)"
        );
        assert_eq!(
            refused(&[(&ALL, 0, 0, 0, 0), (&Y, 1, 5, 0, 1), (&Y, 3, 9, 0, 1)]),
            "it is damaged: a scan codes coefficients an earlier scan coded (byte 9)"
        );
        assert_eq!(
            refused(&[(&ALL, 0, 0, 0, 2), (&ALL, 0, 0, 1, 0)]),
            "it is damaged: a scan refines coefficients from a bit they aren't at (byte 9)"
        );
        // a band refined where only part of it has been coded
        assert_eq!(
            refused(&[(&ALL, 0, 0, 0, 0), (&Y, 1, 5, 0, 1), (&Y, 1, 9, 1, 0)]),
            "it is damaged: a scan refines coefficients no scan has coded (byte 9)"
        );
    }

    #[test]
    fn scans_past_the_limit_are_too_much_work() {
        // the count is set by hand: a file with this many scans that each pass the other checks takes a long script
        let frame = a_frame(false, &[(1, 1, 1, 0)]);
        let one = scan(&sos(&Y, 0, 63, 0, 0), 9, &frame, &some_tables()).unwrap();
        let mut so_far = Progress::of(&frame).after(&one, 9).unwrap();
        so_far.scans = MOST_SCANS;
        assert_eq!(
            refusal(so_far.after(&one, 9)),
            "it would take too much work: it has more than 100 scans (byte 9)"
        );
    }

    #[test]
    fn the_memory_a_picture_needs_comes_from_its_frame() {
        // a file whose first scan holds `first_scan` of its channels
        let of =
            |code: u8, width: u16, height: u16, channels: &[(u8, u8, u8, u8)], first_scan: u8| {
                let bytes = [
                    vec![0xFF, code::SOI],
                    // four channels need an Adobe marker to say what they are
                    match channels.len() {
                        4 => part(code::APP14, b"Adobe\0\x64\0\0\0\0\x02"),
                        _ => Vec::new(),
                    },
                    part(code, &sof(width, height, channels)),
                    part(code::SOS, &[first_scan]),
                    vec![0xFF, code::EOI],
                ]
                .concat();
                header(&bytes, ANY).unwrap()
            };
        let memory = |progressive: bool, width: u16, height: u16, channels: &[(u8, u8, u8, u8)]| {
            let code = if progressive { code::SOF2 } else { code::SOF0 };
            of(code, width, height, channels, channels.len() as u8).memory()
        };
        let grey = [(1, 1, 1, 0)];
        let full = [(1, 1, 1, 0), (2, 1, 1, 1), (3, 1, 1, 1)];
        // 17 × 9 grey: 3 blocks by 2; 459 bytes of pixels, and 10 rows of 24 samples
        assert_eq!(memory(false, 17, 9, &grey), 459 + 240);
        assert_eq!(memory(true, 17, 9, &grey), 459 + 240 + 6 * 128);
        // a single channel is stored a block at a time whatever its factors
        assert_eq!(memory(false, 17, 9, &[(1, 2, 2, 0)]), 459 + 240);
        // 4:2:0 at 17 × 9: units of 16 × 16, so 2 by 1 of them; luma 4 blocks by 2, each chroma 2 by 1
        // and two rows of 18 at full width
        assert_eq!(
            memory(false, 17, 9, &YCC_420),
            459 + 18 * 32 + 2 * 10 * 16 + 36
        );
        assert_eq!(
            memory(true, 17, 9, &YCC_420),
            459 + 18 * 32 + 2 * 10 * 16 + 36 + (8 + 2 + 2) * 128
        );
        // a sequential file whose first scan leaves channels to later scans holds its samples
        let split = of(code::SOF0, 17, 9, &YCC_420, 1);
        assert!(split.split);
        assert_eq!(
            split.memory(),
            459 + 18 * 32 + 2 * 10 * 16 + 36 + (8 + 2 + 2) * 64
        );
        assert!(!of(code::SOF0, 17, 9, &YCC_420, 3).split);
        // the most a progressive file may ask for at the size limits a caller might give: 150 megapixels
        let most = memory(true, 12_000, 12_500, &full);
        assert_eq!(
            most,
            450_000_000 + 3 * (1500 * 1563 * 128) + 3 * 10 * 12_000
        );
        assert_eq!(most, 1_350_648_000);
        // and the most any file may: 65,535 a side, four channels
        let four = [(1, 1, 1, 0), (2, 1, 1, 0), (3, 1, 1, 0), (4, 1, 1, 0)];
        assert_eq!(
            memory(true, u16::MAX, u16::MAX, &four),
            3 * 65_535 * 65_535 + 4 * (8192 * 8192 * 128) + 4 * 10 * 65_536
        );
        // the rows are the most with every channel's factors at 4: 34 rows of 65,536 samples each, under 9 MB
        let tall = [(1, 4, 4, 0), (2, 4, 4, 0), (3, 4, 4, 0), (4, 4, 4, 0)];
        assert_eq!(
            memory(false, u16::MAX, u16::MAX, &tall),
            3 * 65_535 * 65_535 + 4 * 34 * 65_536
        );
    }

    #[test]
    fn the_blocks_a_picture_covers_are_fewer_than_its_units_store() {
        // 17 × 9 at 4:2:0: 2 units by 1, and luma 3 blocks by 2 of the 4 by 2 they store
        let frame = |channels: &[(u8, u8, u8, u8)]| {
            let body = sof(17, 9, channels);
            super::frame(code::SOF0, &body, 0).unwrap()
        };
        let colour = frame(&YCC_420);
        assert_eq!(colour.units(), (2, 1));
        assert_eq!((colour.stored(0), colour.covers(0)), ((4, 2), (3, 2)));
        assert_eq!((colour.stored(1), colour.covers(1)), ((2, 1), (2, 1)));
        // a single channel's factors change nothing
        let grey = frame(&[(1, 2, 2, 0)]);
        assert_eq!((grey.units(), grey.unit(0)), ((3, 2), (1, 1)));
        assert_eq!((grey.stored(0), grey.covers(0)), ((3, 2), (3, 2)));
        // every channel's doubled: a unit is 16 pixels across, and holds two of each
        let doubled = frame(&[(1, 2, 1, 0), (2, 2, 1, 0), (3, 2, 1, 0)]);
        assert_eq!((doubled.stored(1), doubled.covers(1)), ((4, 2), (3, 2)));
    }

    #[test]
    fn a_dc_tables_symbols_are_numbers_of_bits() {
        let frame = a_frame(false, &YCC_420);
        let mut tables = some_tables();
        let set = |tables: &mut Tables, symbol: u8| {
            tables.dc[1].as_mut().unwrap().symbols[2] = symbol;
        };
        set(&mut tables, 15);
        assert!(scan(&sos(&ALL, 0, 63, 0, 0), 9, &frame, &tables).is_ok());
        set(&mut tables, 16);
        assert_eq!(
            refusal(scan(&sos(&ALL, 0, 63, 0, 0), 9, &frame, &tables)),
            "it is damaged: a scan uses DC Huffman table 1, which has the symbol 16, past 15 (byte 9)"
        );
        // a scan that doesn't use the table is read
        assert!(scan(&sos(&[(1, 0, 0)], 0, 63, 0, 0), 9, &frame, &tables).is_ok());
    }

    #[test]
    fn a_tem_marker_stands_alone_and_is_refused() {
        // no length follows it: the refusal is of the marker, not of a segment the file ends inside
        assert_eq!(
            refusal(header(&[0xFF, code::SOI, 0xFF, code::TEM], ANY)),
            "it is damaged: it has a TEM marker, which only arithmetic coding may use (byte 2)"
        );
    }

    #[test]
    fn the_corpus_files_have_the_layout_and_colour_their_names_give() {
        // the published crate leaves the corpus out, and this test has nothing to read there
        if !std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/corpus")).is_dir() {
            return;
        }
        let read = |name: &str| {
            let path = format!("{}/tests/corpus/{name}.jpg", env!("CARGO_MANIFEST_DIR"));
            let header = header(&std::fs::read(path).unwrap(), ANY).unwrap();
            (header.layout, header.colour)
        };
        for (name, layout, colour) in [
            ("444", Layout::Full, Colour::YCbCr),
            ("422", Layout::HalfWidth, Colour::YCbCr),
            ("440", Layout::HalfHeight, Colour::YCbCr),
            ("420", Layout::HalfBoth, Colour::YCbCr),
            ("444-doubled", Layout::Full, Colour::YCbCr),
            ("422-doubled", Layout::HalfWidth, Colour::YCbCr),
            ("440-doubled", Layout::HalfHeight, Colour::YCbCr),
            ("422-doubled-progressive", Layout::HalfWidth, Colour::YCbCr),
            ("grey", Layout::Full, Colour::Grey),
            ("grey-doubled", Layout::Full, Colour::Grey),
            ("rgb", Layout::Full, Colour::Rgb),
            ("cmyk", Layout::Full, Colour::Cmyk),
            ("ycck", Layout::Full, Colour::Ycck),
            ("ycck-420", Layout::HalfBoth, Colour::Ycck),
            ("great-wave", Layout::HalfBoth, Colour::YCbCr),
        ] {
            assert_eq!(read(name), (layout, colour), "{name}");
        }
        // and the scans that leave channels to later ones are seen from the first
        let split = |name: &str| {
            let path = format!("{}/tests/corpus/{name}.jpg", env!("CARGO_MANIFEST_DIR"));
            header(&std::fs::read(path).unwrap(), ANY).unwrap().split
        };
        assert!(!split("420"));
        assert!(split("420-separate"));
        assert!(split("420-mixed"));
    }
}
