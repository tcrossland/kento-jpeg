//! kento-jpeg decodes a JPEG file to 8-bit RGB, and gives the same bytes for the same file on every platform.
//!
//! It is scalar, in integers, with no dependencies and no `unsafe`. A file decodes to exactly the reference
//! pixels, libjpeg-turbo's, or is refused with a reason.
//!
//! Nothing is built yet: `docs/plans/decoder.md` is the plan, and `tests/corpus/` holds the files it must decode
//! with the hash each must decode to.

#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]
