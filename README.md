# kento-jpeg

A JPEG decoder in Rust for [kento](https://github.com/tcrossland/kento): scalar, in integers, with no dependencies
and no `unsafe`. It decodes a file to exactly the 8-bit RGB pixels that libjpeg-turbo 3.2.2's `djpeg` writes with
no options, the same bytes on every platform, or refuses it with a reason.

It reads baseline, extended sequential and progressive files: grey, YCbCr, RGB, CMYK and YCCK, with chroma at
4:4:4, 4:2:2, 4:2:0 or 4:4:0. CMYK and YCCK, which libjpeg-turbo doesn't convert to RGB, follow zune-jpeg
0.5.17's arithmetic.

It is stricter than libjpeg-turbo. A file that breaks the format's rules is refused, where libjpeg-turbo warns or
says nothing and decodes it, and no pixels are recovered from a damaged file.

On an Apple M2 it takes 0.84 to 1.11 times as long as zune-jpeg 0.5.17 with its vector code off, and 0.67 to
0.96 times in Wasm. On two GitHub runners' x86_64 CPUs, built for `x86-64-v2`, it takes 0.81 to 1.16 times as long,
and on three at Rust's default `x86-64` up to 1.24 times (see [On x86_64](#on-x86_64)). `cargo run --release --example
time -- <file.jpg>...` times the two on any files.

## Use

It needs Rust 1.100 or later.

```toml
[dependencies]
kento-jpeg = "0.1.0"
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

## More

- [`docs/brief.md`](docs/brief.md): what it reads, what it refuses and why it exists.
- [`docs/architecture.md`](docs/architecture.md): how the code is laid out, what memory a file takes, and how
  each step gives the same result everywhere.
- [`tests/corpus/`](tests/corpus/README.md): the test files and the hash each must decode to.

## Licence

`Apache-2.0 AND IJG`; see [LICENSE](LICENSE). This software is based in part on the work of the Independent
JPEG Group; see [NOTICE](NOTICE) and [licences/README.ijg](licences/README.ijg).
