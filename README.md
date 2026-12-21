# kento-jpeg

A JPEG decoder in Rust for [kento](https://github.com/tcrossland/kento): scalar, in integers, with no dependencies
and no `unsafe`. It decodes a file to exactly the 8-bit RGB pixels that libjpeg-turbo 3.2.2's `djpeg` writes with
no options, the same bytes on every platform, or refuses it with a reason.

It reads baseline, extended sequential and progressive files: grey, YCbCr, RGB, CMYK and YCCK, with chroma at
4:4:4, 4:2:2, 4:2:0 or 4:4:0. CMYK and YCCK, which libjpeg-turbo doesn't convert to RGB, follow zune-jpeg
0.5.17's arithmetic.

It is stricter than libjpeg-turbo. A file that breaks the format's rules is refused, where libjpeg-turbo warns or
says nothing and decodes it, and no pixels are recovered from a damaged file.

On an Apple M2 it takes 0.87 to 1.12 times as long as zune-jpeg 0.5.17 with its vector code off, and 0.72 to
1.11 times in Wasm; x86_64 is not measured yet. `cargo run --release --example time -- <file.jpg>...` times the
two on any files.

## Use

The crate is not on crates.io yet, so depend on the repository. It needs Rust 1.100 or later.

```toml
[dependencies]
kento-jpeg = { git = "https://github.com/tcrossland/kento-jpeg" }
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

## More

- [`docs/brief.md`](docs/brief.md): what it reads, what it refuses and why it exists.
- [`docs/architecture.md`](docs/architecture.md): how the code is laid out, what memory a file takes, and how
  each step gives the same result everywhere.
- [`tests/corpus/`](tests/corpus/README.md): the test files and the hash each must decode to.

## Licence

`Apache-2.0 AND IJG`; see [LICENSE](LICENSE). This software is based in part on the work of the Independent
JPEG Group; see [NOTICE](NOTICE) and [licences/README.ijg](licences/README.ijg).
