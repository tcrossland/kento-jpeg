# kento-jpeg

A JPEG decoder in Rust for [kento](https://github.com/tcrossland/kento): scalar, in integers, with no dependencies
and no `unsafe`. It decodes a file to exactly the 8-bit RGB pixels libjpeg-turbo gives, the same bytes on every
platform, or refuses it with a reason.

It reads baseline, extended sequential and progressive files: grey, YCbCr, RGB, CMYK and YCCK, with chroma at
4:4:4, 4:2:2, 4:2:0 or 4:4:0. On an Apple M2 it takes 0.87 to 1.12 times as long as zune-jpeg 0.5.17 with its
vector code off; x86_64 is not measured yet.
[`docs/brief.md`](docs/brief.md) says what it reads, what it refuses and why it exists, and
[`docs/plans/decoder.md`](docs/plans/decoder.md) is the plan. The test corpus and the hash each of its files
must decode to are in [`tests/corpus/`](tests/corpus/README.md).

```rust
let limits = kento_jpeg::Limits { most_side: 20_000, most_pixels: 150_000_000 };
let jpeg = kento_jpeg::open(&file, limits)?;
let (width, height) = (jpeg.width(), jpeg.height());
let rgb = jpeg.decode()?; // width × height × 3 bytes, rows from the top
```

## Licence

`Apache-2.0 AND IJG`; see [LICENSE](LICENSE). This software is based in part on the work of the Independent JPEG Group; see
[NOTICE](NOTICE) and [licences/README.ijg](licences/README.ijg).
