# Files that must be refused

Each file here is one that `open`, or `decode` after it, must refuse, and `expected.txt` holds the whole message
for each: the file's name, a colon, and what `Error`'s `Display` gives. `KENTO_JPEG_BLESS=1 cargo test --test
open` writes it; read what changed before committing it. Other refusals no encoder will write are built from
bytes in the tests of `src/header.rs` and in `tests/decode.rs`.

`make.sh` makes the files of real encodings, all but one, with `cjpeg` from libjpeg-turbo 3.2.2, from the
corpus's sources and files (`../corpus/README.md` gives the picture and its licence), and refuses to run with
any other version. Each line of the script is a file and what made it: kinds of JPEG that aren't read
(arithmetic coding, lossless, 12-bit), chroma layouts that aren't read, files cut short or with a byte after
their end, and a file that is no JPEG.

`ycck-k-smaller.jpg` is from ImageMagick 7.1.2-38, `magick ../corpus/source/wave.ppm -colorspace CMYK
-sampling-factor 2x2 -strip ycck-k-smaller.jpg`: Adobe YCCK with its fourth channel at half resolution each way,
14,894 bytes, SHA-256 `6068572e4c017a2e9fda23e5a8a31382d3ad7f938502648637833a9f7688a5c3`.

`cargo run --example make_blocks` makes the rest, the same bytes each run, from coefficients chosen in
`examples/make_blocks.rs`:

- **`block-…`:** one grey block each, just past a bound the inverse DCT is held to: a dequantised coefficient of
  ±16,384, −16,384 after the first pass, and a sample of 512 or −513 before the level shift. `djpeg` 3.2.2 gives
  other pixels with `JSIMD_FORCENONE=1` for each but `block-half-minus-16384`.
- **`huffman-all-ones`:** a DC table whose second code is all ones. `djpeg` 3.2.2 refuses it too ("Bogus Huffman
  table definition").
