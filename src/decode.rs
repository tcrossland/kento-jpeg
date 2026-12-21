//! A file whose headers have been read, to its pixels: its scans and the segments between them, in order.

use crate::bits;
use crate::colour;
use crate::error::{Error, cut_short, not_read, too_much_work};
use crate::header::{self, Colour, Frame, Header, Layout, Progress, code, segment, unread};
use crate::scan::{Samples, sequential};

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
    if !frame.progressive {
        built(layout, colour, frame_at)?;
    }

    let (width, height) = (frame.width as usize, frame.height as usize);
    let mut rgb: Vec<u8> = Vec::new();
    // the channels of a file that spreads them over several scans, each whole
    let mut planes: Vec<Samples> = Vec::new();
    if !frame.progressive {
        rgb.try_reserve_exact(3 * width * height)
            .map_err(|_| too_much())?;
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
                    // its order and its scans' headers are checked, and its data not yet read
                    at = bits::past(file, part.next);
                } else if split {
                    let first = planes.len();
                    for component in &scan.components {
                        planes.push(plane(&frame, component.index).ok_or_else(too_much)?);
                    }
                    at = sequential(file, part.next, &frame, &scan, &tables, |rows| {
                        for (plane, rows) in planes[first..].iter_mut().zip(rows) {
                            plane.stride = rows.stride;
                            plane.samples.extend_from_slice(&rows.samples);
                        }
                    })?;
                } else {
                    at = sequential(file, part.next, &frame, &scan, &tables, |rows| {
                        pixels(colour, rows, width, height, &mut rgb);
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
        return Err(not_read("it is a progressive JPEG", frame_at));
    }
    if split {
        // each channel is in one scan, and the scans may take the channels in any order
        planes.sort_by_key(|plane| plane.channel);
        pixels(colour, &planes, width, height, &mut rgb);
    }
    Ok(rgb)
}

/// Refuses the sequential files there is no decoding for yet: docs/plans/decoder.md's Stage 3 builds it.
fn built(layout: Layout, colour: Colour, frame_at: usize) -> Result<(), Error> {
    if matches!(colour, Colour::Cmyk | Colour::Ycck) {
        return Err(not_read("it has four channels", frame_at));
    }
    if layout != Layout::Full {
        return Err(not_read(
            "its chroma is stored at a lower resolution than its luma",
            frame_at,
        ));
    }
    Ok(())
}

/// Room for all of a channel's samples, padded out to whole units, or `None` if there is no memory for it.
fn plane(frame: &Frame, channel: usize) -> Option<Samples> {
    let (across, down) = frame.stored(channel);
    let mut samples = Vec::new();
    samples.try_reserve_exact(64 * across * down).ok()?;
    Some(Samples {
        channel,
        stride: 0,
        samples,
    })
}

/// Adds the pixels of some rows of samples, every channel at the picture's size, to the end of `rgb`, up to the
/// picture's last row.
fn pixels(colour: Colour, channels: &[Samples], width: usize, height: usize, rgb: &mut Vec<u8>) {
    let done = rgb.len() / (3 * width);
    let held = channels[0].samples.len() / channels[0].stride;
    for row in 0..held.min(height - done) {
        let from = rgb.len();
        rgb.resize(from + 3 * width, 0);
        let line = &mut rgb[from..];
        match channels {
            [grey] => colour::grey(grey.row(row, width), line),
            [first, second, third, ..] => {
                let rows = [first, second, third].map(|channel| channel.row(row, width));
                match colour {
                    Colour::Rgb => colour::interleaved(rows, line),
                    _ => colour::from_ycbcr(rows, line),
                }
            }
            _ => unreachable!("a frame has one, three or four channels"),
        }
    }
}
