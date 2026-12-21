//! Any bytes, made into a valid file: `made::file` chooses its tables, layout, scans and coefficients by them. It must
//! decode, to zune-jpeg's pixels and to those of the same coefficients stored plainly.
//!
//! Seed it with long inputs of any bytes. From nothing, libFuzzer keeps to short ones, and those make only the plainest
//! files: a fault put into the later bits of AC coefficients went unfound for 25 s, and was found in one from seeds.
//!
//!     mkdir -p fuzz/seeds fuzz/corpus/agree_made
//!     for seed in $(seq 200); do head -c 1500 /dev/urandom > fuzz/seeds/$seed; done
//!     cargo +nightly fuzz run agree_made fuzz/corpus/agree_made fuzz/seeds -- -max_len=4096 -len_control=0
//!
//! With `-fork`, libFuzzer exits 0 even after a failure: look in `fuzz/artifacts/agree_made/`.
#![no_main]

use kento_jpeg_fuzz::made_agrees;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // a file refused for a block out of range has no pixels to compare
    let _ = made_agrees(data);
});
