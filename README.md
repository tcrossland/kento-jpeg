# kento-jpeg

A JPEG decoder in Rust for [kento](https://github.com/tcrossland/kento): scalar, in integers, with no dependencies
and no `unsafe`. It decodes a file to exactly the 8-bit RGB pixels that libjpeg-turbo 3.2.2's `djpeg` writes with
no options, the same bytes on every platform, or refuses it with a reason.

It reads baseline, extended sequential and progressive files: grey, YCbCr, RGB, CMYK and YCCK, with chroma at
4:4:4, 4:2:2, 4:2:0 or 4:4:0. CMYK and YCCK, which libjpeg-turbo doesn't convert to RGB, follow zune-jpeg
0.5.17's arithmetic.

On an Apple M2 it takes 0.84 to 1.11 times as long as zune-jpeg 0.5.17 with its vector code off, the like-for-like
comparison, and 0.67 to 0.96 times in Wasm. On two GitHub runners' x86_64 CPUs, built for `x86-64-v2`, it takes 0.81
to 1.16 times as long, and on three at Rust's default `x86-64` up to 1.24 times (see [On x86_64](#on-x86_64)). With
zune-jpeg's vector code on, see [When to use something else](#when-to-use-something-else). `cargo run --release
--example time -- <file.jpg>...` times the two on any files.

## Why

The JPEG standard bounds a decoder's rounding and doesn't fix it, and it leaves chroma upsampling to the decoder. So
one file can decode to different pixels in two decoders, or in two releases of one: two patch releases of zune-jpeg
differ on 4–46% of pixels where chroma is stored at half resolution (18 files, measured 2026-12-21).

kento-jpeg is for programs whose output must not move: a hash of decoded pixels, a test against a stored picture, a
build that must give the same bytes on a laptop, on a server and in Wasm.

- **One answer for a file.** The pixels are libjpeg-turbo 3.2.2's, which is what most software gives. They are fixed
  as committed hashes, and the crate has no dependencies, so no release of anything else can move them.
- **The same on every platform.** Integers only, no threads, no code path chosen at run time. CI decodes 116 files to
  the same hashes on macOS aarch64, Linux aarch64, Linux x86_64 and in Wasm.
- **A refusal, never a guess.** A file that breaks the format's rules is refused, with the reason and the byte, where
  libjpeg-turbo warns or says nothing and decodes it. So is a block outside the range in which libjpeg-turbo's own
  scalar and vector code agree. No pixels are recovered from a damaged file.
- **Small enough to read.** About 2,600 lines before the tests, with `unsafe` forbidden. Counted the same way,
  zune-jpeg 0.5.17, which reads more kinds of file and has vector code, is about 18,000 lines and the zune-core
  it depends on about 3,200; zune-jpeg uses `unsafe`.
- **Written for untrusted files.** The size is checked against the caller's limits before anything proportional to
  it is allocated, and the work a file can ask for is bounded. 72 CPU-hours of fuzzing found no panic and no pixel
  that differs from a second decoder's.

## Use

It needs Rust 1.100 or later.

```toml
[dependencies]
kento-jpeg = "0.1.1"
```

`open` reads the headers and checks the picture's size against the caller's limits, and `decode` gives the
pixels:

```rust
use kento_jpeg::{Error, Limits, open};

/// A file's width, height and pixels: width × height × 3 bytes of RGB, rows from the top.
fn pixels(file: &[u8]) -> Result<(u32, u32, Vec<u8>), Error> {
    let limits = Limits { most_side: 20_000, most_pixels: 150_000_000 };
    let jpeg = open(file, limits)?;
    let (width, height) = (jpeg.width(), jpeg.height());
    Ok((width, height, jpeg.decode()?))
}
```

A refusal is an `Error`, and its `Display` says what was wrong and at which byte of the file:

```text
it uses arithmetic coding, which is not read (byte 158)
it is damaged: a Huffman table has more codes than its lengths have room for (byte 462)
```

### On x86_64

Build for `x86-64-v2` or later. Rust's default `x86-64` allows SSE2 alone, which has no instruction to multiply four
32-bit integers at once, and the inverse DCT is made of such multiplies. `x86-64-v2` adds SSE3, SSSE3, SSE4.1,
SSE4.2, POPCNT and CMPXCHG16B, and SSE4.1's `pmulld` is the multiply. On GitHub runners with an AMD EPYC 9V74 and
an Intel Xeon 8573C that took 14 to 31% off the time of sequential files and 10 to 17% off progressive ones. The
pixels are the same at every level. In the program that depends on kento-jpeg:

```toml
# .cargo/config.toml: every x86_64 target, and nothing else
[target.'cfg(target_arch = "x86_64")']
rustflags = ["-C", "target-cpu=x86-64-v2"]
```

A program built so stops with an illegal-instruction error on a CPU below `x86-64-v2`: Intel's before Nehalem
(2008) and AMD's before Bulldozer (2011).

### In Wasm

Build with `simd128` where the engine supports it. Rust's Wasm targets leave it off, and with it on the compiler turns
the decoder's loops into vector code. Under Wasmtime 51.0.2 on an Apple M2 that took 14 to 33% off the time of four
files, three progressive and one sequential. The pixels are the same either way. In the program that depends on
kento-jpeg:

```toml
# .cargo/config.toml: every Wasm target, and nothing else
[target.'cfg(target_family = "wasm")']
rustflags = ["-C", "target-feature=+simd128"]
```

An engine without SIMD refuses to compile a module built so, even if it never decodes a JPEG.

## When to use something else

- **To open whatever people send**, damaged files included: libjpeg-turbo, or zune-jpeg in Rust. kento-jpeg refuses
  files they decode.
- **For speed first:** a decoder with hand-written vector code. On an Apple M2, zune-jpeg as shipped decodes three
  sequential files in 0.74 to 0.85 of kento-jpeg's time; a progressive one takes it a sixth longer.
- **For 12-bit, lossless or arithmetic-coded files, or chroma at 4:1:1:** libjpeg-turbo reads them, and kento-jpeg
  refuses them.
- **For scaled decoding, output other than 8-bit RGB, or reading a file a piece at a time:** none is here.

## Security

kento-jpeg is written for files it has no reason to trust. [SECURITY.md](SECURITY.md) says which faults count as
vulnerabilities and how to report one in private.

What stands behind that:

- **No memory-unsafe code of its own.** `unsafe` is forbidden and there are no dependencies, so a fault in it
  can't corrupt memory, short of a bug in the compiler or `std`.
- **Bounded memory and work.** A picture's size is checked against the caller's `Limits` from the header, a file
  may have at most 100 scans, and `Jpeg::decode`'s documentation gives the memory a file takes.
- **Tested with overflow checks on.** The tests and the fuzz targets run a release build with them on. 72
  CPU-hours of fuzzing on three targets found no panic, no overflow and no pixel that differs from zune-jpeg's.

What it lacks:

- **No independent audit.** One person maintains the crate, and its first release was on 2026-12-21.
- **Overflow checks in your build.** Rust leaves them off in a release build, so an overflow the tests and the
  fuzzing missed would wrap there, not panic. Set `overflow-checks = true` in your release profile to keep them.

## More

- [`docs/brief.md`](docs/brief.md): what it reads, what it refuses and why it exists.
- [`docs/architecture.md`](docs/architecture.md): how the code is laid out, what memory a file takes, and how
  each step gives the same result everywhere.
- [`tests/corpus/`](tests/corpus/README.md): the test files and the hash each must decode to.

## Licence

`Apache-2.0 AND IJG`; see [LICENSE](LICENSE). This software is based in part on the work of the Independent
JPEG Group; see [NOTICE](NOTICE) and [licences/README.ijg](licences/README.ijg).
