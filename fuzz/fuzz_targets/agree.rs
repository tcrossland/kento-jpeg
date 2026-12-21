//! Any bytes: a file kento-jpeg decodes, zune-jpeg 0.5.17 must accept in its strict mode and decode to the same
//! pixels. `kento_jpeg_fuzz::checkable` says which files are left out.
//!
//! Few mutated files decode, since a changed bit mostly breaks a scan's codes; `agree_made` makes files that do.
//!
//! Seed it with the test files: `cargo +nightly fuzz run agree fuzz/corpus/agree tests/corpus --
//! -dict=fuzz/open_decode.dict`.
#![no_main]

use kento_jpeg_fuzz::{agree, pixels};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(ours) = pixels(data) {
        agree(data, &ours);
    }
});
