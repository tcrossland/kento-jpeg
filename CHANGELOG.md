# Changelog

All notable, user-facing changes. Format: Keep a Changelog; versions follow SemVer.

## [Unreleased]

### Added

- `open` reads a JPEG's headers and gives its size, or refuses the file with an `Error` that says why and where.
- `Jpeg::decode` gives the pixels of a baseline or extended sequential file that is grey, RGB, or YCbCr at 4:4:4,
  in one scan or several, or refuses it with an `Error`. Progressive files, smaller chroma and four channels are
  refused for now.
