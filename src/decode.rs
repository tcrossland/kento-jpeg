//! A file whose headers have been read, to its pixels: its scans and the segments between them, in order.

use crate::colour;
use crate::error::{Error, cut_short, damaged, too_much_work};
use crate::header::{self, Colour, Frame, Header, Layout, Progress, code, segment, unread};
use crate::scan::{Coefficients, Samples, finished, progressive, quant, sequential};
use crate::upsample;

/// The pixels of a file, three bytes each, rows from the top.
pub(crate) fn decode(file: &[u8], header: Header) -> Result<Vec<u8>, Error> {
    let needed = header.memory();
    let Header {
        frame,
        layout,
        colour,
        mut tables,
        frame_at,
        scan_at,
        split,
    } = header;
    let too_much = || {
        let why = format!("decoding it takes {needed} bytes of memory, more than there are");
        too_much_work(why, frame_at)
    };
    // every size worked out from here on is under this one, so none is past what a usize or a Vec holds
    if isize::try_from(needed).is_err() {
        return Err(too_much());
    }

    let size = (frame.width as usize, frame.height as usize);
    let mut rgb: Vec<u8> = Vec::new();
    // the channels of a file that spreads them over several scans, each whole
    let mut planes: Vec<Samples> = Vec::new();
    rgb.try_reserve_exact(3 * size.0 * size.1)
        .map_err(|_| too_much())?;
    // a progressive file's coefficients, and for each channel the table in force at its first scan, which
    // libjpeg-turbo keeps for the rest (`latch_quant_tables` in its `src/jdinput.c`), and the byte of its last scan
    let mut store: Vec<Coefficients> = Vec::new();
    let mut quants: Vec<Option<[u16; 64]>> = vec![None; frame.components.len()];
    let mut scanned = vec![scan_at; frame.components.len()];
    if frame.progressive {
        store = (0..frame.components.len())
            .map(|channel| Coefficients::of(&frame, channel))
            .collect::<Option<_>>()
            .ok_or_else(too_much)?;
    }
    let mut progress = Progress::of(&frame);
    let mut at = scan_at;
    loop {
        let part = segment(file, at)?;
        at = part.next;
        match part.code {
            code::SOS => {
                let scan = header::scan(part.body, part.at, &frame, &tables)?;
                progress = progress.after(&scan, part.at)?;
                if frame.progressive {
                    for component in &scan.components {
                        let channel = component.index;
                        quants[channel].get_or_insert_with(|| quant(&frame, &tables, channel));
                        scanned[channel] = part.at;
                    }
                    at = progressive(file, part.next, &frame, &scan, &tables, &mut store)?;
                } else if split {
                    let first = planes.len();
                    for component in &scan.components {
                        planes.push(plane(&frame, component.index).ok_or_else(too_much)?);
                    }
                    at = sequential(file, part.next, &frame, &scan, &tables, |rows| {
                        for (plane, rows) in planes[first..].iter_mut().zip(rows) {
                            plane.stride = rows.stride;
                            plane.samples.extend_from_slice(rows.new_rows());
                        }
                    })?;
                } else {
                    at = sequential(file, part.next, &frame, &scan, &tables, |rows| {
                        pixels(layout, colour, rows, size, &mut rgb);
                    })?;
                }
            }
            code::DQT | code::DHT | code::DRI => tables = tables.after(&part)?,
            code::APP0..=code::APP15 | code::COM => {}
            code::EOI => break,
            other => return Err(unread(other, part.at)),
        }
    }
    if at != file.len() {
        return Err(Error::CutShort {
            why: "it has bytes after its end-of-image marker".into(),
            at,
        });
    }
    if !progress.finished() {
        return Err(cut_short(
            "it ends before its scans have coded every coefficient",
            at - 2,
        ));
    }
    if frame.progressive {
        let quants: Option<Vec<[u16; 64]>> = quants.into_iter().collect();
        let quants = quants.expect("every channel of a finished picture has had a scan");
        finished(&frame, &store, &quants, |rows| {
            pixels(layout, colour, rows, size, &mut rgb);
        })
        .map_err(|(channel, fault)| damaged(fault.why(), scanned[channel]))?;
    } else if split {
        // each channel is in one scan, and the scans may take the channels in any order
        planes.sort_by_key(|plane| plane.channel);
        pixels(layout, colour, &planes, size, &mut rgb);
    }
    Ok(rgb)
}

/// Room for all of a channel's samples, padded out to whole units, or `None` if there is no memory for it.
fn plane(frame: &Frame, channel: usize) -> Option<Samples> {
    let (across, down) = frame.stored(channel);
    let mut samples = Vec::new();
    samples.try_reserve_exact(64 * across * down).ok()?;
    Some(Samples {
        channel,
        stride: 0,
        top: 0,
        kept: 0,
        samples,
    })
}

/// Adds to the end of `rgb` the pixels of the rows that follow those it has, as far as the samples held go.
fn pixels(
    layout: Layout,
    colour: Colour,
    channels: &[Samples],
    size: (usize, usize),
    rgb: &mut Vec<u8>,
) {
    let (width, height) = size;
    let done = rgb.len() / (3 * width);
    // chroma is stored in whole samples, so an odd width makes one pixel too many
    let (mut blue, mut red) = (Vec::new(), Vec::new());
    if layout != Layout::Full {
        blue = vec![0; width + 1];
        red = vec![0; width + 1];
    }
    for row in done..upsample::ready(layout, channels[0].end(), height) {
        let from = rgb.len();
        rgb.resize(from + 3 * width, 0);
        let line = &mut rgb[from..];
        let first = channels[0].row(row, width);
        let [_, second, third, rest @ ..] = channels else {
            colour::grey(first, line);
            continue;
        };
        let second = upsample::row(layout, second, row, size, &mut blue);
        let third = upsample::row(layout, third, row, size, &mut red);
        let three = [first, second, third];
        match (colour, rest) {
            (Colour::Rgb, _) => colour::interleaved(three, line),
            (Colour::Cmyk, [black]) => colour::from_cmyk(three, black.row(row, width), line),
            (Colour::Ycck, [black]) => colour::from_ycck(three, black.row(row, width), line),
            _ => colour::from_ycbcr(three, line),
        }
    }
}
