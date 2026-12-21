//! Any bytes, made into a valid file: `made::file` chooses its tables, layout, scans and coefficients by them. It must
//! decode, to zune-jpeg's pixels and to those of the same coefficients stored plainly.
//!
//! It needs no seeds: `cargo +nightly fuzz run agree_made`.
#![no_main]

use kento_jpeg_fuzz::made_agrees;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // a file refused for a block out of range has no pixels to compare
    let _ = made_agrees(data);
});
