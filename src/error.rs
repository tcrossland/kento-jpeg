//! Why a file was refused.

use std::fmt;

/// Why a file was refused. Its `Display` is the message for a person: what was wrong, in plain words, and the
/// byte of the file it was found at. `why` is the words and `at` the byte; `Display` joins them, and for most
/// variants adds a few words that name the kind of refusal. [`Error::NotJpeg`] gives neither: it is found at the
/// file's first byte.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The file doesn't start as a JPEG does.
    NotJpeg,
    /// A JPEG of a kind that isn't read: `why` names the kind, and `at` is the byte offset of the segment that
    /// says so.
    NotRead {
        /// The kind of JPEG it is.
        why: String,
        /// The byte offset of the segment that says so.
        at: usize,
    },
    /// The picture is over the limits the file was opened with. `at` is the byte offset of the frame header, which
    /// gives its size.
    TooLarge {
        /// The picture's width in pixels.
        width: u32,
        /// The picture's height in pixels.
        height: u32,
        /// The byte offset of the frame header.
        at: usize,
    },
    /// The file ends before the picture does, or doesn't end where the picture does. `at` is the byte offset of
    /// what the file ends inside, or the file's length.
    CutShort {
        /// How the file ends wrongly.
        why: String,
        /// The byte offset of what the file ends inside, or the file's length.
        at: usize,
    },
    /// The file breaks the format's rules, or a block of it has samples past the range that has reference pixels.
    /// `at` is the byte offset of the segment at fault. In a scan's data it is the byte holding the next unread bit
    /// when the fault was found, or the start of the block for a block out of range. In a progressive file that is
    /// the marker of the last scan of the block's channel.
    Damaged {
        /// The rule broken, or the bound a block passes.
        why: String,
        /// The byte offset of the fault.
        at: usize,
    },
    /// Decoding the file would take more work than is allowed whatever its size, or more memory than there is. `at`
    /// is the byte offset of the segment that passes the limit.
    TooMuchWork {
        /// The limit passed.
        why: String,
        /// The byte offset of the segment that passes it.
        at: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJpeg => write!(
                f,
                "it is not a JPEG: it doesn't start with a start-of-image marker"
            ),
            Self::NotRead { why, at } => write!(f, "{why}, which is not read (byte {at})"),
            Self::TooLarge { width, height, at } => {
                write!(
                    f,
                    "it is {width} × {height}, over the limits it was opened with (byte {at})"
                )
            }
            Self::CutShort { why, at } => write!(f, "{why} (byte {at})"),
            Self::Damaged { why, at } => write!(f, "it is damaged: {why} (byte {at})"),
            Self::TooMuchWork { why, at } => {
                write!(f, "it would take too much work: {why} (byte {at})")
            }
        }
    }
}

impl std::error::Error for Error {}

/// A file of a kind that isn't read.
pub(crate) fn not_read(why: impl Into<String>, at: usize) -> Error {
    Error::NotRead {
        why: why.into(),
        at,
    }
}

/// A file that ends too soon.
pub(crate) fn cut_short(why: impl Into<String>, at: usize) -> Error {
    Error::CutShort {
        why: format!("it is cut short: {}", why.into()),
        at,
    }
}

/// A file that breaks the format's rules.
pub(crate) fn damaged(why: impl Into<String>, at: usize) -> Error {
    Error::Damaged {
        why: why.into(),
        at,
    }
}

/// A file that would take too much work.
pub(crate) fn too_much_work(why: impl Into<String>, at: usize) -> Error {
    Error::TooMuchWork {
        why: why.into(),
        at,
    }
}

/// What can be wrong with a scan's data, before the byte it was found at is worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    /// The data stops, at a marker, before the scan's last block.
    Ended,
    /// The next bits are no code of the Huffman table in use.
    NoCode,
    /// An AC code this kind of scan has no use for.
    NoMeaning,
    /// A block's coefficients run past the last its scan codes: the 64th, in a sequential file.
    PastLast,
    /// The DC differences add up to more than 16 bits hold.
    Dc,
    /// An AC coefficient, its later bits still to come or not, is past what 16 bits hold.
    Ac,
    /// A run of blocks that end early goes past the last block it may count.
    Run,
    /// A coefficient, dequantised, is past what `idct` takes.
    Coefficient,
    /// A block passes what `idct` takes between its two passes.
    FirstPass,
    /// A sample is outside the range `idct` gives.
    Sample,
}

impl Fault {
    pub(crate) fn why(self) -> &'static str {
        match self {
            Self::Ended => "a scan's data ends before its last block",
            Self::NoCode => "a scan's data has a code its Huffman table doesn't",
            Self::NoMeaning => "a scan's data has a code that means nothing in its kind of scan",
            Self::PastLast => "a block has coefficients past the last its scan codes",
            Self::Dc => "a block's DC coefficient is past 16 bits",
            Self::Ac => "a block has an AC coefficient past 16 bits",
            Self::Run => "a run of blocks goes past the end of its scan or of its restart interval",
            Self::Coefficient => "a block has a coefficient past ±16,383 once it is dequantised",
            Self::FirstPass => {
                "a block's values pass ±16,383 half way through its inverse transform"
            }
            Self::Sample => "a block has a sample outside −512 to 511 before it is clamped",
        }
    }
}
