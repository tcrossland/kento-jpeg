//! kento-jpeg decodes a JPEG file to 8-bit RGB, and gives the same bytes for the same file on every platform.
//!
//! It is scalar, in integers, with no dependencies and no `unsafe`. A file decodes to exactly the reference
//! pixels, those libjpeg-turbo 3.2.2's `djpeg` writes with no options, or is refused with a reason. CMYK and YCCK
//! files, which libjpeg-turbo doesn't convert to RGB, follow zune-jpeg 0.5.17's arithmetic.
//!
//! [`open`] checks a file's headers and gives the picture's size, and [`Jpeg::decode`] gives its pixels.
//!
//! ```
//! use kento_jpeg::{Error, Limits, open};
//!
//! /// A file's width, height and pixels: width × height × 3 bytes of RGB, rows from the top.
//! fn pixels(file: &[u8]) -> Result<(u32, u32, Vec<u8>), Error> {
//!     let limits = Limits { most_side: 20_000, most_pixels: 150_000_000 };
//!     let jpeg = open(file, limits)?;
//!     let (width, height) = (jpeg.width(), jpeg.height());
//!     Ok((width, height, jpeg.decode()?))
//! }
//!
//! // A refusal says why.
//! let refused = pixels(b"not a JPEG").unwrap_err();
//! assert_eq!(refused, Error::NotJpeg);
//! assert_eq!(refused.to_string(), "it is not a JPEG: it doesn't start with a start-of-image marker");
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]

mod bits;
mod colour;
mod decode;
mod error;
mod header;
mod huffman;
mod idct;
mod scan;
mod upsample;

pub use error::Error;
pub use header::MOST_SCANS;

/// The largest picture a caller will take: the most pixels a side, and the most in all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The most pixels a side: a width or height of this many is taken.
    pub most_side: u32,
    /// The most pixels in all, width × height: a picture of this many is taken.
    pub most_pixels: u64,
}

/// A JPEG file whose headers have been read and checked, up to its first scan.
#[derive(Debug, Clone)]
pub struct Jpeg<'a> {
    file: &'a [u8],
    header: header::Header,
}

/// Reads a file's headers, up to its first scan. Nothing proportional to the picture's size is allocated, so a
/// caller can read the size and refuse it in its own words before decoding.
///
/// The file must be a baseline, extended sequential or progressive JPEG with 8-bit samples: grey, YCbCr, RGB, or
/// CMYK or YCCK with an Adobe marker; its chroma stored at 4:4:4, 4:2:2, 4:2:0 or 4:4:0, and a fourth channel
/// stored as the first is.
///
/// # Errors
///
/// - [`Error::NotJpeg`] if the file doesn't start with a start-of-image marker.
/// - [`Error::NotRead`] if it is a JPEG of another kind: lossless, hierarchical, arithmetic-coded, with samples
///   that aren't 8-bit, with two channels or more than four, with its height in a DNL segment, in another chroma
///   layout, with a fourth channel not stored as the first is, with four channels and no Adobe marker, with an
///   Adobe colour transform its channels don't have, or with a marker of a JPEG extension.
/// - [`Error::TooLarge`] if the picture is over `limits` a side or in all. This is found from the frame header,
///   before anything after it is read.
/// - [`Error::CutShort`] if the file ends inside its headers, or its last two bytes aren't an end-of-image marker.
/// - [`Error::Damaged`] if the headers break the format's rules: bytes between segments, a stuffed zero byte
///   outside a scan, a segment's length under two, a segment too short or too long for what it holds, a marker
///   out of place or one the format keeps unused, a second frame header, a width of 0, sampling factors outside
///   1 to 4, two channels with one id, a table numbered past the fourth, a quantisation table that is neither
///   8-bit nor 16-bit, a Huffman table that is neither DC nor AC, or a Huffman table with over 256 codes or more
///   codes than its lengths have room for.
pub fn open(file: &[u8], limits: Limits) -> Result<Jpeg<'_>, Error> {
    let header = header::header(file, limits)?;
    if !file.ends_with(&[0xFF, 0xD9]) {
        return Err(Error::CutShort {
            why: "it stops early or has bytes after its end: its last two bytes aren't an end-of-image marker"
                .into(),
            at: file.len(),
        });
    }
    Ok(Jpeg { file, header })
}

impl Jpeg<'_> {
    /// The picture's width in pixels, at least 1.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.header.frame.width
    }

    /// The picture's height in pixels, at least 1.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.header.frame.height
    }

    /// The picture's pixels: width × height × 3 bytes of RGB, rows from the top. No colour profile and no
    /// orientation the file asks for is applied.
    ///
    /// # Memory
    ///
    /// Beside the file, decoding holds the pixels and a few megabytes of rows: 3 bytes a pixel for a sequential
    /// file with its channels in one scan. A sequential file in several scans also holds its samples, 4.5 to 7
    /// bytes a pixel in all. A progressive file also holds its coefficients, 5 bytes a pixel in all for grey, 6
    /// to 9 for three channels and 11 for four. `most_pixels` in [`Limits`] is what bounds it.
    ///
    /// # Errors
    ///
    /// - [`Error::NotRead`] if a marker after its first scan is one [`open`] doesn't read.
    /// - [`Error::CutShort`] if the file ends inside a segment, if it has bytes after its end-of-image marker, or if
    ///   it ends before its scans have coded every coefficient of every channel.
    /// - [`Error::Damaged`] if the rest of the file breaks the format's rules:
    ///   - a segment after the first scan is one [`open`] would refuse as damaged before it;
    ///   - a scan's header names a channel the picture doesn't have or a table that isn't defined, has its channels
    ///     out of order or over ten blocks of them a unit, has a DC table with a symbol past 15, or codes
    ///     coefficients that its kind of file may not or that an earlier scan coded;
    ///   - a scan's data ends before its last block or goes on after it, has a restart marker missing or out of
    ///     order, or has a code that isn't in its table or means nothing;
    ///   - a block has coefficients past the last its scan codes, or one past 16 bits;
    ///   - a progressive scan's run of blocks goes past the end of the scan or of a restart interval.
    /// - [`Error::Damaged`] too if a block leaves the range in which libjpeg-turbo's own decoders agree, so there are
    ///   no reference pixels for it: a dequantised coefficient or a value between the inverse transform's passes
    ///   past ±16,383, or a sample outside −512 to 511 before it is centred and clamped.
    /// - [`Error::TooMuchWork`] if the file has more than [`MOST_SCANS`] scans, or if decoding it takes more memory
    ///   than there is.
    pub fn decode(self) -> Result<Vec<u8>, Error> {
        decode::decode(self.file, self.header)
    }
}
