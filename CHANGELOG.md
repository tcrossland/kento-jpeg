# Changelog

All notable, user-facing changes. Format: Keep a Changelog; versions follow SemVer.

## [Unreleased]

### Added

- The README's "On x86_64": build for `x86-64-v2` (SSE4.2 and POPCNT, Nehalem and Bulldozer on), which took
  10–31% off the time of the 20 files measured on two of GitHub's runners.
- The README's "In Wasm": build with `simd128` where the engine supports it, which took 14–33% off the time of the four
  files measured.
- The README's "Why" and "When to use something else": what the crate is for, and where another decoder serves
  better.
- `SECURITY.md`: which faults count as vulnerabilities, and how to report one in private.
- The README's "Security": what the crate's safety rests on, and what it lacks.

### Changed

- On an Apple M2, sequential files decode in 14–18% less time in Wasm (`wasm32-wasip2`) and 2–4% less natively,
  progressive ones in 7–17% less in Wasm and 7–16% less natively; the pixels and refusals are unchanged.

## [0.1.0] - 2026-12-21

### Added

- `open` reads a JPEG's headers and gives its size, or refuses the file with an `Error` that says why and where.
- `Jpeg::decode` gives the pixels of a baseline, extended sequential or progressive file, or refuses it with an
  `Error`: grey, YCbCr, RGB, and Adobe CMYK and YCCK, with chroma at 4:4:4, 4:2:2, 4:2:0 or 4:4:0.
