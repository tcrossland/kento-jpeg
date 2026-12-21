//! Why a file was refused.

use std::fmt;

/// Why a file was refused. Its `Display` is the message for a person: what was wrong, in plain words, and the
/// byte of the file it was found at. [`Error::NotJpeg`] gives no byte: it is found at the file's first.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The file doesn't start as a JPEG does.
    NotJpeg,
    /// A JPEG of a kind that isn't read: `why` names the kind, and `at` is the byte offset of the segment that
    /// says so.
    NotRead { why: String, at: usize },
    /// The picture is over the limits the file was opened with. `at` is the byte offset of the frame header, which
    /// gives its size.
    TooLarge { width: u32, height: u32, at: usize },
    /// The file ends before the picture does, or doesn't end where the picture does. `at` is the byte offset of
    /// what the file ends inside, or the file's length.
    CutShort { why: String, at: usize },
    /// The file breaks the format's rules. `at` is the byte offset of the segment that breaks them.
    Damaged { why: String, at: usize },
    /// Decoding the file would take more work than is allowed, whatever its size. `at` is the byte offset of the
    /// segment that passes the limit.
    TooMuchWork { why: String, at: usize },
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
