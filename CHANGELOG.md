# Changelog

All notable, user-facing changes. Format: Keep a Changelog; versions follow SemVer.

## [Unreleased]

## [0.1.0] - 2026-12-21

### Added

- `open` reads a JPEG's headers and gives its size, or refuses the file with an `Error` that says why and where.
- `Jpeg::decode` gives the pixels of a baseline, extended sequential or progressive file, or refuses it with an
  `Error`: grey, YCbCr, RGB, and Adobe CMYK and YCCK, with chroma at 4:4:4, 4:2:2, 4:2:0 or 4:4:0.
