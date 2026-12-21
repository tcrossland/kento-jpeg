# kento-jpeg

A JPEG decoder in Rust for [kento](https://github.com/tcrossland/kento): scalar, in integers, with no dependencies
and no `unsafe`. It decodes a file to exactly the 8-bit RGB pixels libjpeg-turbo gives, the same bytes on every
platform, or refuses it with a reason.

**It doesn't decode every file yet.** So far it decodes sequential files, baseline and extended, that are grey,
RGB, or YCbCr with the chroma at full size (4:4:4). `open` reads the headers of the rest, and `decode` refuses
them: progressive files, chroma at 4:2:2, 4:2:0 and 4:4:0, and four channels. [`docs/brief.md`](docs/brief.md) says what it will read and why it exists, and
[`docs/plans/decoder.md`](docs/plans/decoder.md) is the plan. The test corpus and the hash each of its files must
decode to are in [`tests/corpus/`](tests/corpus/README.md).

```rust
let limits = kento_jpeg::Limits { most_side: 20_000, most_pixels: 150_000_000 };
let jpeg = kento_jpeg::open(&file, limits)?;
let (width, height) = (jpeg.width(), jpeg.height());
let rgb = jpeg.decode()?; // width × height × 3 bytes, rows from the top
```

## Licence

`Apache-2.0 AND IJG`; see [LICENSE](LICENSE). This software is based in part on the work of the Independent JPEG Group; see
[NOTICE](NOTICE) and [licences/README.ijg](licences/README.ijg).
