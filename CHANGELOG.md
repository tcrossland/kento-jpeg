# Changelog

All notable, user-facing changes. Format: Keep a Changelog; versions follow SemVer.

## [Unreleased]

### Added

- `open` reads a JPEG's headers and gives its size, or refuses the file with an `Error` that says why and where.
- `Jpeg::decode` gives the pixels of a baseline, extended sequential or progressive file, or refuses it with an
  `Error`: grey, YCbCr, RGB, and Adobe CMYK and YCCK, with chroma at 4:4:4, 4:2:2, 4:2:0 or 4:4:0.
- Decoding takes 0.87 to 1.12 times as long as zune-jpeg 0.5.17's scalar code on an Apple M2 natively and
  0.72 to 1.11 in Wasm; x86_64 is not measured.
