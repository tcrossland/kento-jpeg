# Plan: the decoder

2026-12-21. The brief is [../../brief.md](../../brief.md): what the crate is, the reference pixels, what is read and
refused, and the requirements. This plan is how it gets built.

**Status:** done (2026-12-22). The last item, Stage 5's long fuzz run, finished on 2026-12-22; 0.1.0 had been released
without it by the user's decision. kento's main has depended on 0.1.0 since 2026-12-21, and remaking comic-spec's traces
is left to that repository (Deviations).

## Shape

One crate, `kento-jpeg`, with no dependencies. A module a step, each a pure function of its inputs:

| Module | What it does |
| --- | --- |
| `header` | Markers and segments to a checked description of the picture: frame, tables, scans, colour |
| `bits` | The entropy-coded bytes as bits: stuffing removed, restart markers found |
| `huffman` | Tables built from a DHT segment, and symbols decoded through them |
| `scan` | A scan's coefficients, sequential or progressive, into blocks |
| `idct` | A block of coefficients to 64 samples |
| `upsample` | Chroma rows to full size |
| `colour` | Planes to RGB |
| `decode` | The scans and the segments between them, in order, to pixels |
| `lib` | The limits, the errors and the two entry points |

The public surface is small:

```rust
pub struct Limits { pub most_side: u32, pub most_pixels: u64 }

/// Reads the headers up to the first scan. Nothing proportional to the picture is allocated.
pub fn open(file: &[u8], limits: Limits) -> Result<Jpeg<'_>, Error>;

impl Jpeg<'_> {
    pub fn width(&self) -> u32;
    pub fn height(&self) -> u32;
    /// Width × height × 3 bytes of RGB, rows from the top.
    pub fn decode(self) -> Result<Vec<u8>, Error>;
}
```

`Error` is an enum (not a JPEG, not read and why, too large, cut short, damaged and where, too much work) whose
`Display` is the message a user reads. `open` then `decode` lets a caller check the size in its own words between
the two, as kento does.

## Tests, from the first stage

- **The corpus** (`tests/corpus/`): small files made with `cjpeg` and `jpegtran` from libjpeg-turbo 3.2.2, one
  for each thing read: each sampling layout, grey, RGB, CMYK and YCCK, baseline and progressive, optimised and
  standard Huffman tables, restart intervals, odd sizes (1 × 1, sides not a multiple of 8 or 16), qualities from 1
  to 100, and non-interleaved sequential scans. A README gives each file's source, licence and the command that
  made it. `tests/corpus/expected.sha256` holds the hash of `djpeg`'s output for each, made by a script that
  refuses to run against any other `djpeg` version.
- **The refusals** (`tests/refused/`): a file for each row of the brief's "Refused" column, and for each limit,
  with the message it must give.
- **The second oracle**: zune-jpeg 0.5.17, vector code off, as a dev-dependency. Every corpus file must decode
  the same through both.
- **Fuzzing** (`fuzz/`, a workspace of its own): `open_decode`, any bytes decoded or refused with no panic, from
  Stage 1; `agree`, added in Stage 5.
- **CI**: build, test, clippy and fmt on macOS aarch64, Linux aarch64, Linux x86_64 and `wasm32-wasip2` under
  Wasmtime, with overflow checks on.

## Stages

Each stage ends with its tests passing on all four platforms. Model suggestions are judgements, not from
measured runs.

### Stage 0: settle the reference and set the repository up

- [x] `git init`, `Cargo.toml` (Apache-2.0, edition 2024, Rust 1.100.0, `forbid(unsafe_code)`),
      `clippy.toml` refusing floats, CI on the four platforms, a changelog, `CLAUDE.md` with the invariants
      from the brief's requirements.
- [x] Read libjpeg-turbo's `LICENSE.md` and zune-jpeg's licence files; write the notices the crate must carry.
- [x] Build the corpus and `expected.sha256`. Confirm from `djpeg`'s output, not from memory, which layouts get
      smooth upsampling. What it does at a picture's edges is left to Stage 3 (Deviations, and Upsampling in docs/architecture.md).
- [x] Confirm zune-jpeg 0.5.17, vector code off, gives every corpus hash. Where it doesn't, the committed hash
      wins and the file is listed as one the second oracle can't check.
- [x] Time decoding inside a kento trace on the bench's originals: decode's share of the run, and zune-jpeg's
      time with vector code on and off, on aarch64 and x86_64. These are the figures Stage 6 is held to.
      Done on aarch64 (Stage 0's results). On x86_64 decoding was timed alone, in Stage 6, and its share of a trace
      was not measured (Deviations).
- [x] Settle the open decisions below and record them in the brief.

**Model:** Fable 5.2. The stage is small, but its decisions fix what every later stage is checked against. The
scaffolding alone would suit Sonnet 5.5.

### Stage 1: headers and limits

- [x] `header`: SOI, APP0 (JFIF), APP14 (Adobe), DQT, DHT, DRI, SOF0–2, SOS, COM and other APPn skipped by
      length, EOI. Every length checked against the bytes left; every index (table, component) checked where it
      is read.
- [x] The frame checked whole: 8-bit, 1, 3 or 4 components, sampling factors one of the layouts read, a scan's
      components and tables defined, a progressive scan's spectral and approximation fields valid and in an order
      that finishes each coefficient once.
- [x] The colour rule (grey, YCbCr, RGB, CMYK, YCCK from the component count, the Adobe transform flag and the
      component ids), as libjpeg-turbo decides it.
- [x] `Limits`, the scan limit, and the memory a picture needs worked out from the frame, with the bound for a
      progressive file derived and written into the docs.
- [x] Decide whether progressive files get a lower pixel limit: one limit for all files (decision 6).
- [x] `open` and the `open_decode` fuzz target, which at this stage only parses.

**Model:** Opus 5.5. The design is settled, but a parser of untrusted bytes has many places to get subtly wrong.
Sonnet 5.5 if the refusal files are written first and each check has a test.

### Stage 2: baseline, at full resolution

- [x] `bits`: a 64-bit buffer refilled several bytes at a time, byte stuffing, a marker in the data stops the
      refill, and reading past the scan's end is an error, never zeros.
- [x] `huffman`: tables built and validated (code lengths that overflow the code space refused), a one-lookup
      table for short codes with the slow path for long ones, and a combined lookup for an AC symbol's run, size
      and value.
- [x] `scan`, sequential: DC prediction, AC run-lengths, a coefficient index past 63 refused, restart intervals
      with the marker's number checked.
- [x] The fuzz target reaches `header::scan`, `header::Progress` and `Header::memory` through `decode`: until
      then only unit tests reach them (owed from Stage 1's review).
- [x] A channel is dequantised with the table in force at its first scan, whatever a later DQT says:
      `latch_quant_tables` in libjpeg-turbo's `src/jdinput.c` copies it there. A file built from bytes with a
      DQT between scans holds decoding to it.
- [x] Licence: for each part translated from a libjpeg-turbo file and not written from the standard
      (`src/jidctint.c` for the IDCT, `src/jdcolor.c` for the colour), name the file and its copyright holders
      in `NOTICE`, and correct `NOTICE`'s sentence that the code was written for this crate.
- [x] `idct`: libjpeg-turbo's accurate integer IDCT step for step, dequantising as it goes, with its exact
      shortcut for a column of zero AC coefficients. Unit tests on single-block files against `djpeg`.
- [x] `idct` refuses a block out of range (decision 9): a dequantised coefficient or first-pass result past
      ±16,383, or a sample before the level shift outside −512 to 511, each computed without wrapping. Files in
      `tests/refused/` at each bound and corpus files just inside, their hashes the same from `djpeg` with and
      without `JSIMD_FORCENONE=1`. `expect.sh` hashes every file on both paths and fails if they differ.
- [x] `colour`: grey to RGB, YCbCr to RGB in libjpeg-turbo's fixed point, RGB copied.
- [x] Grey, 4:4:4 and RGB corpus files, baseline, match their hashes.

**Model:** Opus 5.5. Each part is well specified and the hash says pass or fail, but a failing hash doesn't say
which part is wrong; the single-block IDCT tests are what make Sonnet 5.5 plausible here.

### Stage 3: chroma upsampling and four components

- [x] `upsample`: the smooth filters for 4:2:2, 4:2:0 and 4:4:0, a row at a time, with libjpeg-turbo's rounding
      (the alternating bias) and its edge rule. A baseline file keeps only the rows of samples the filter needs.
- [x] Non-interleaved sequential scans, and pictures whose sides aren't a multiple of the block size. Stage 2
      built both for channels at full size; what is left is their chroma at half size.
- [x] CMYK and YCCK to RGB with the arithmetic the brief gives.
- [x] Licence: as in Stage 2, for `upsample` if it is translated from `src/jdsample.c`, and for the CMYK
      arithmetic, which follows zune-jpeg.
- [x] Every baseline corpus file matches its hash.

**Model:** Sonnet 5.5. One place to change and a hash to match. Move to Opus 5.5 if the edges of odd-sized
pictures won't match.

### Stage 4: progressive

- [x] The coefficient store for a whole picture, allocated only after the memory check.
- [x] DC first and refinement scans; AC first scans with end-of-band runs; AC refinement scans, with their
      correction bits and the zero-run counting that skips coefficients already nonzero.
- [x] End-of-band runs across restart intervals and at a scan's end; a run left over is an error.
- [x] The whole-file check that every coefficient of every component was finished, else the file is refused.
- [x] Every corpus file matches its hash, with scan scripts from `cjpeg`'s default, `jpegtran -scans` with a
      hand-written script, and one scan per coefficient band.

**Model:** Opus 5.5, moving to Fable 5.2 if AC refinement won't match after a first attempt. It is the part of
the standard most often got wrong, and the errors are small and far from their cause.

### Stage 5: hardening

- [x] The `agree` fuzz target: whenever `kento-jpeg` accepts a file, zune-jpeg 0.5.17 in strict mode must accept
      it and give the same pixels, but where luma is four blocks tall in a unit (Stage 3's results). A block refused as out of range (decision 9) is no disagreement, and without
      that rule the target would find one at once. If zune-jpeg differs inside the bounds, the target's claim
      narrows and the difference is recorded. Seeded from the corpus. If mutation alone rarely yields accepted files, add a
      small test-only writer in the fuzz crate that turns fuzz input into a valid file (tables, layout, scan
      script and coefficients chosen by the input).
- [x] Limits under test: a file at each limit is read and one past it refused, from the header where the brief
      says so. The scan limit's worst case timed and recorded.
- [x] A run of each of the three targets for an agreed time (proposed: 24 CPU-hours each), and a scheduled fuzz job in CI.
      Each has had its 24 CPU-hours, with no fault found in the decoder (Stage 5's results). The job is written, and
      its first scheduled run is still to come.
- [x] Every `Error` message read through once for plain words; every public item documented with its `# Errors`.

**Model:** Opus 5.5. The fuzz targets are simple; judging what a disagreement means is not.

### Stage 6: speed

- [x] A bench (`benches/` or an example) over kento's originals, a progressive set and a 100-megapixel file,
      against zune-jpeg 0.5.17 with vector code off, on aarch64 and x86_64. `examples/time.rs` is it;
      `.github/workflows/time.yml`, started by hand, runs it on an x86_64 runner.
- [x] Profile, then tune what the profile names. Candidates: the Huffman tables' widths, the IDCT's sparse
      shortcuts, colour conversion by table or by multiply, bounds checks the compiler can't remove from the
      inner loops (fixed-size arrays and chunked iteration, never `unsafe`).
- [x] Every corpus hash unchanged after each change, and the fuzz targets run again at the end.
- [x] The result against the 1.2× target recorded here; a shortfall is the user's to accept or not. Recorded in
      Stage 6's results: none on aarch64, in Wasm or on x86_64 at `x86-64-v2`. At Rust's default `x86-64` the
      sequential files miss it, and the user accepted that on 2026-12-21, with the README telling x86_64 callers
      to build for `x86-64-v2`.

**Model:** Fable 5.2. It is a trial with no fixed answer, and each change must keep the pixels exact.

### Stage 7: kento takes it up

Work in kento's repository, under a plan of its own there, since it changes the decoding exception in kento's
invariants.

- [x] `kento-jpeg` published (the user cuts the release), and kento depends on it in place of zune-jpeg, which
      stays as a dev-dependency for comparison.
- [x] `src/decode.rs`: `jpeg` calls `open`, `within`, `decode`; the end-of-image check and the `Simd` switch go,
      with the test that compares vector code on and off.
- [x] Stage hashes and expected traces made again and looked at; the changelog says every trace of a JPEG
      changes and why.
- Left to comic-spec: its committed traces remade, when it moves to the kento release that carries this (Deviations).
- [x] kento's `CLAUDE.md`, architecture and fuzz target updated: the decoding exception is PNG alone.

Merged in kento as [PR 85](https://github.com/tcrossland/kento/pull/85), `df610ec`; its plan,
`docs/plans/archive/jpeg-decoder.md` there, has the results.

**Model:** Sonnet 5.5 for the swap, which is mechanical. Opus 5.5 to look at what the remade traces changed.

## Decisions

Settled by the user on 2026-12-21, and written into the brief.

1. **Unfinished progressive files** are refused. libjpeg-turbo's smoothing of them is not repeated.
2. **Bytes after the end-of-image marker** are refused, as kento refuses them now.
3. **4:1:1 and every layout but 4:4:4, 4:2:2, 4:2:0 and 4:4:0** are refused. libjpeg-turbo doesn't smooth them
   (Stage 0's results), so reading them would take a second upsampling path.
4. **CMYK and YCCK** are read, with zune-jpeg 0.5.17's arithmetic, since libjpeg-turbo gives no RGB for them.
5. **The scan limit** is 100.
6. **Progressive memory:** one pixel limit for all files, settled by the user on 2026-12-21 with Stage 1's
   results. A progressive file takes no more memory than kento 0.7.0 takes for it today.
7. **kento's pin** stays at zune-jpeg 0.5.15 until Stage 7, so its traces change once, at the swap.
8. **A four-channel file** is read only where K is stored at luma's resolution, as in `ycck.jpg` and
   `ycck-420.jpg`. One whose K is stored smaller is refused.
9. **Samples out of range** are refused, a block at a time: a dequantised coefficient or first-pass result past
   ±16,383, or a sample before the level shift outside −512 to 511. Settled on 2026-12-21, knowing that
   `cjpeg -quality 1` with 16-bit tables can leave the range on synthetic two-level noise.
10. **The licence expression** is `Apache-2.0 AND IJG`, settled on 2026-12-21.

## Stage 0's results

Measured 2026-12-21 on an Apple M2 (macOS aarch64), with libjpeg-turbo 3.2.2 and Rust 1.100.0.

**Licences, each read from its own file.**

- libjpeg-turbo 3.2.2 (`LICENSE.md` and `README.ijg`): the IJG licence covers the libjpeg library and so the
  arithmetic the decoder repeats; the 3-clause BSD licence covers the TurboJPEG API and the build system, none
  of which the decoder draws on. Both are permissive. The IJG licence's terms apply to "any software derived
  from or based on the IJG code": source must be accompanied by `README.ijg` unaltered, and documentation must say
  the software is based in part on the work of the Independent JPEG Group. The crate carries both
  (`licences/README.ijg`, `NOTICE`, the README), taking the cautious reading that matching the arithmetic makes
  it based on that code.
- zune-jpeg 0.5.17: MIT OR Apache-2.0 OR Zlib. sha2 0.11.3: MIT OR Apache-2.0. Both are dev-dependencies only.

**The corpus.** 70 files: 66 made by `cjpeg` in `make.sh`, `great-wave.jpg` from kento, and three four-channel
files. `expected.sha256` has 67 hashes from `djpeg -rgb -ppm`; `expected-four.sha256` has the other three, from
zune-jpeg 0.5.17, since `djpeg` refuses to give RGB for a four-channel file ("Unsupported color conversion
request").

**Smooth upsampling.** `djpeg` against `djpeg -nosmooth`, on the 201 × 135 source encoded at each layout
`cjpeg -sample` accepts:

| Layout (`-sample`) | Pixels that differ, of 27,135 | Smooth upsampling |
| --- | --- | --- |
| 1x1 (4:4:4) | 0 | none needed |
| 2x1 (4:2:2) | 13,106 | yes |
| 1x2 (4:4:0) | 14,842 | yes |
| 2x2 (4:2:0) | 16,628 | yes |
| 4x1 (4:1:1), 1x4, 4x2, 2x4, 3x1, 1x3 | 0 | no: plain replication |

So the three layouts the brief reads are the three libjpeg-turbo smooths, and a file in any other layout would
need a second, unsmoothed path.

**The second oracle.** zune-jpeg 0.5.17 with its vector code off gives all 67 `djpeg` hashes, natively and in
`wasm32-wasip2` under Wasmtime 51.0.2. No file is listed as one it can't check. Files that differ only in how
the same coefficients are coded (tables, restarts, scans, progressive or not) share a hash, as they should.

**Timings.** Best of five decodes by `examples/oracle_time.rs`, in milliseconds; kento 0.7.0's trace at the
bench's medium level, best of three. kento decodes with zune-jpeg 0.5.15 and its vector code on, so decode's
share is that column over the trace.

| Original | Megapixels | Kind | 0.5.15 vector | 0.5.17 vector | 0.5.17 scalar | Trace | Decode's share |
| --- | --- | --- | --- | --- | --- | --- | --- |
| mona-lisa | 5 | 4:2:0 | 25 | 20 | 24 | 846 | 3% |
| madame-x | 9 | 4:4:4 | 30 | 22 | 31 | 1,088 | 3% |
| mada-primavesi | 11 | 4:2:0 | 44 | 35 | 42 | 1,012 | 4% |
| young-woman | 13 | 4:2:0 | 41 | 34 | 41 | 842 | 5% |
| red-fuji | 10 | 4:2:0 | 37 | 30 | 36 | 693 | 5% |
| great-wave | 10 | 4:4:4 | 37 | 29 | 40 | 666 | 6% |
| harvesters | 10 | 4:2:0 | 37 | 29 | 36 | 660 | 6% |
| grande-jatte-study | 2 | 4:2:0 | 20 | 17 | 18 | 315 | 6% |
| takiyasha (three) | 7 | 4:2:0 | 28 | 22 | 26 | 385–431 | 6–7% |
| dance-class | 14 | 4:4:4 | 72 | 56 | 76 | 920 | 8% |
| glittering-sea | 55 | 4:4:4 | 252 | 196 | 274 | 2,237 | 11% |
| rhinoceros | 11 | 4:2:0 | 40 | 32 | 39 | 350 | 11% |
| sailing-boats-evening | 125 | 4:2:0 | 336 | 268 | 334 | 2,919 | 12% |
| sailing-boats-mist | 127 | 4:2:0 | 359 | 286 | 352 | 2,786 | 13% |
| sailing-boats-night | 125 | 4:2:0 | 388 | 306 | 379 | 2,898 | 13% |
| sudden-shower | 2 | 4:4:4 progressive | 64 | 71 | 73 | 397 | 16% |
| wheat-field | 12 | 4:4:4 | 86 | 70 | 83 | 522 | 16% |

- Decoding is 3–16% of a trace.
- zune-jpeg 0.5.17's scalar code takes 1.03–1.40 times its vector code, most at 4:4:4, and is within 9% either
  way of 0.5.15's vector code, which is what kento runs today.
- A decoder at the brief's target, 1.2 times 0.5.17's scalar time, would make these traces 1–6% slower than
  kento 0.7.0's, the progressive file the worst.
- x86_64 is not measured. CI's runners can show a ratio but not a steady time; a run on an x86_64 machine is
  owed before Stage 6 is judged.

## Stage 1's results

**What `open` reads.** The segments up to the first scan, the frame's size against the limits, and that the
file's last two bytes are an end-of-image marker. The scans' own headers (`header::scan`) and the order of
scans (`header::Progress`) are written and tested, and wait for decoding to call them as it reaches each scan.

**Layouts are read by ratio.** `djpeg` gives the same pixels for `-sample 2x2,1x2,1x2` as for 4:2:2 written
`2x1`, and likewise for 4:4:0 and 4:4:4 with doubled factors, so a layout is the first channel's factors over
the chroma's, not the factors themselves. Five corpus files hold it to that. Several channels in one scan may
hold at most ten blocks a unit, as the standard says.

**Progressive memory, for decision 6.** Two bytes a coefficient: 9 bytes a pixel in all for 4:4:4 and 6 for
4:2:0, against 3 for a baseline file in one scan (docs/architecture.md has the derivation). At 150 megapixels that is
1.35 GB for 4:4:4, and 1.65 GB for a four-channel file with every channel full. zune-jpeg, which kento decodes
with today, holds the same: its measured peaks on two large progressive files are within 2% of the formula. So
kento-jpeg would take no more memory for a progressive file than kento 0.7.0 does, and the recommendation is one
pixel limit for all files, with no lower one for progressive.

**Fuzzing.** `open_decode` ran 23.5 million inputs in 61 s on an Apple M2, seeded with the corpus and the
refusal files, with no panic; and 25.7 million in 61 s on `260969d`, after the review's fixes, with none.

## Stage 2's results

**What decodes.** 31 of the corpus's 100 files: the sequential ones that are grey, RGB or 4:4:4, at every size,
with restarts, in one scan or several. All match their hashes. `decode` refuses the other 69 as `NotRead`, and
`tests/corpus.rs` fails when one of them starts to decode, so each later stage takes its files off that list.

**The arithmetic against `djpeg`.** On macOS aarch64, a grey picture of 40,000 random blocks, all in range, of 1
to 64 coefficients up to 4,200 each, came out the same as `djpeg` 3.2.2's in all 7,680,000 bytes, with its
vector code and without. The corpus keeps 256 blocks made the same way (`blocks.jpg`).

**The IDCT's form.** Two forms of the 8-point transform were compared: libjpeg-turbo's, which shares products (12
multiplications a line), and a plain 8 × 8 matrix (64), its entries the exact sums of the same rounded constants.
Both give the same samples. Each was timed a line at a time and eight lines together. Whole decodes of
`great-wave.jpg` made again at 4:4:4, 1200 × 806, in milliseconds, best of 60, on an Apple M2 and under Wasmtime
51.0.2, whose build has no vector instructions:

| Form | Quality 75 | Quality 95 | Wasm, 75 | Wasm, 95 |
| --- | --- | --- | --- | --- |
| Shared products, a line at a time | 6.9 | 8.4 | 14.9 | 16.9 |
| Shared products, eight lines together | 5.8 | 7.1 | 15.9 | 17.8 |
| Matrix, eight lines together | 7.8–8.1 | 9.3–9.5 | 24.4 | 26.3 |

The layout is what lets the compiler use vector code, for either form, and the matrix then only has more to do.
The crate keeps the shared products, eight lines together: 16% faster than a line at a time on the M2, and 5–7%
slower in Wasm. The matrix stays in `src/idct.rs`'s tests, as a check on the other. x86_64 is not measured; its
baseline vector instructions have no 32-bit multiply that keeps the low half, so Stage 6 should time both there.

**Fuzzing.** `open_decode`, now decoding, ran 564,924 inputs in 61 s and then 534,788 in 51 s on an Apple M2, on
the source of `6c999d4`, seeded with the corpus and the refusal files, with no panic. That is about a fortieth
of Stage 1's rate, since an input that opens is now decoded.

## Stage 3's results

**What decodes.** Every sequential file of the corpus, 82 of 103. `decode` refuses the other 21, all progressive.

**Against `djpeg`.** 3,368 pictures from `cjpeg` 3.2.2, half of noise and half of ramps, came out as `djpeg` gives
them, with its vector code and without, with overflow checks on: every size from 1 to 19 a side and 60 larger, each
in eight ways of writing 4:2:2, 4:2:0 and 4:4:0, with YCbCr and RGB, restarts, and scans in several orders. 1,848
four-channel files from ImageMagick, of noise, as YCCK and with the Adobe marker changed to say CMYK, came out as
zune-jpeg 0.5.17 gives them, at 1 to 47 wide and 1 to 33 tall, with the middle two channels in each of the four layouts.

**The second oracle's gap.** Where luma is four blocks tall in a unit (`1x4,1x2,1x2` and `4x4,2x2,2x2`), zune-jpeg
0.5.17 refuses the file or gives other pixels than `djpeg` for 778 of the 842 pictures. It agreed on all the rest.
Stage 5's `agree` target must leave such files out.

**Timings.** Best of 15 on an Apple M2, against zune-jpeg 0.5.17 with its vector code off. The large files are
`great-wave.jpg` at three times its size, 3600 × 2418, encoded by `cjpeg` at quality 85. Stage 6's target is 1.2.

| File | kento-jpeg, ms | zune-jpeg, ms | Ratio |
| --- | --- | --- | --- |
| `great-wave.jpg`, 4:2:0 | 3.8 | 3.2 | 1.19 |
| large, 4:2:0 | 28.0 | 21.6 | 1.29 |
| large, 4:2:2 | 33.7 | 24.8 | 1.36 |
| large, 4:4:0 | 33.6 | 25.3 | 1.33 |
| large, 4:4:4 | 44.6 | 30.1 | 1.48 |

**Fuzzing.** `open_decode` ran 236,957 inputs in 46 s with no panic, on the source of `34edce8` but for comments.

## Stage 4's results

**What decodes.** Every file of the corpus, 104. The 21 progressive files it had matched their hashes at the first
attempt.

**Against `djpeg`.** 3,899 progressive pictures from `cjpeg` 3.2.2, each with a scan script of its own made at random
(bands cut in up to 21, up to five later bits, DC and AC scans of the channels in any order, up to 100 scans), came
out as `djpeg` gives them, with its vector code and without, with overflow checks on. They are 1 to 200 a side, grey,
YCbCr and RGB, in six ways of writing the layouts, 40% of them with restarts. 308 four-channel files that `jpegtran`
made progressive came out as zune-jpeg 0.5.17 gives them. Of 200 with other quantisation tables put after the first
scan, 190 matched `djpeg`; the other ten are refused as out of range, and `djpeg`'s two paths differ on each.

**A bug the corpus missed.** The random scripts found it: a progressive file whose first scan leaves a channel out
panicked, since it was also taken for a sequential file in several scans. `420-dc-separate.jpg` holds it now.

**Damaged files.** Of 3,500 of those pictures with one to four bytes changed, 3,331 are refused and the rest decode as
the reference does. `open_decode` ran 284,255 inputs in 46 s on `c82f232`. No panic in either.

**The second oracle** differs on the 546 pictures whose luma is four blocks tall in a unit, and on no other.

**Timings**, as in Stage 3's results: large, progressive, 4:4:4, 76.1 ms against zune-jpeg's 72.1 (1.06); 4:2:0, 51.5
against 52.0 (0.99). Both are inside Stage 6's target. Sequential files are as they were.

## Stage 5's results

**Two targets, not one.** `agree` takes any bytes. Few mutated files decode, so `agree_made` turns the bytes into a
valid file (`fuzz/src/made.rs`): its size, layout, colour, tables, scan script, restarts and coefficients. It also
holds the file to the same coefficients stored in the plainest way, which checks the layouts zune-jpeg can't.

**Where zune-jpeg 0.5.17 differs.** Beside luma four blocks tall in a unit, it refuses an interleaved scan of later DC
bits that names a DC table never defined. Such a scan uses no table, and `djpeg` decodes the file, so `agree` leaves
out that refusal. The long run found two more, left out since (Deviations). Nothing else differed.

**Against `djpeg`.** Of 6,000 made files, 4,568 decode and the rest are out of range. `djpeg` gives the same pixels
for the 4,215 it can convert to RGB, with its vector code and without, the four-block layouts among them. After the
review widened what is made, 6,000 more: 4,534 decode, and `djpeg` equals the 4,191 it can convert.

**What the targets catch.** Four faults put into a copy, one at a time, each failed the test of 3,000 made files:
Stage 4's panic, a sign lost in a later AC bit, the last quantisation table used in place of the first, and a DC
prediction kept over a restart.

**Limits.** Each has a test at it and one past it: the side and the pixels from the frame header, 100 scans and 101,
and the memory a 32-bit machine can address. Times and peak memory at 150 megapixels are in `docs/architecture.md`; the worst, a
0.9 MB file of 100 scans, takes 4.1 s.

**Fuzzing so far.** On 2026-12-21, on `0bbc2a9`, two workers each for nine minutes: `open_decode` 3,398,846
inputs, `agree` 1,959,922 and `agree_made` 847,570, from its short inputs. From long seeds, as the job makes them,
`agree_made` ran 288,358 more in eight minutes with one worker. The review ran some 990,000 of `agree_made` and 2.4
million of `agree`. No panic and no disagreement. That is under an hour of CPU time a target, against the 24 CPU-hours
proposed.

**The long run.** On 2026-12-21, on `ad8b696`, from 21:09 to 22:16 with pauses, on an Apple M2: libFuzzer `-fork=4`,
each target in turn in rounds of up to 30 minutes, from the saved inputs of the earlier runs and the main checkout's,
with `fuzz/open_decode.dict` for the first two and `-max_len=4096 -len_control=0` for `agree_made`. CPU time, from
`getrusage` over finished rounds and so a little short of the true figure: `open_decode` 2.6 hours, `agree` 1.4 and
`agree_made` 0.1, 4.1 in all, against the 72 proposed. The user stopped it there. Each round's log replaced the last,
so execution counts are known only for the last round of each: `agree` ran 12,103,439 inputs in 21 minutes,
`open_decode` 2,679,248 in 2.3 and `agree_made` 147,885 in one. No panic, no disagreement, no timeout and no
out-of-memory; nothing was left in `fuzz/artifacts/`. The saved inputs grew to 4,810 for `open_decode`, 2,254 for
`agree` and 4,203 for `agree_made`. `agree_made` had a single one-minute round, so it is the least tested.

**The long run, finished.** It went on from there late on 2026-12-21 and ended at 10:11 on 2026-12-22, on the same Mac
with seven workers, on `3301b0e`, `cfb624f` and `823975d`, between which the decoder didn't change, only a test in
`src/`. CPU time in all, counted as before: `open_decode` 24.1 hours, `agree` 24.0 and `agree_made` 24.1. The first 4.1
of the 72 were on `ad8b696`, before Stage 6's last changes to the decoder; the other 68.1 were on the decoder as it is.
No panic, no wrong pixel, no timeout and no out-of-memory. `agree` stopped twice, each time on a file that zune-jpeg
refuses and `djpeg` decodes as kento-jpeg does (Deviations).

## Stage 6's results

Measured 2026-12-21 on an Apple M2 with `examples/time.rs`, on `ee885c3`: the best of nine decodes by each decoder,
taken in turn, against zune-jpeg 0.5.17 with its vector code off. The bench stops if the two give different pixels,
and they gave the same for every file.

**What the profile named.** On `main` the IDCT took twice the time zune-jpeg's did and colour conversion about
twice; Huffman decoding was level. zune-jpeg has shortcuts for a block of DC alone and one in a 4 × 4 corner.

**What changed.** `scan` multiplies each coefficient by its quantisation step as it reads it and notes the last row
and column it filled; `idct` transforms that corner alone, in one of six sizes (1 × 1, 2 × 2, 4 × 4, 8 × 4, 4 × 8,
8 × 8), does its second pass a row at a time, checks its ranges with a running maximum, and writes its rows
straight into the plane. No corpus hash moved, and a unit test holds each corner to the whole transform, refusals
included.

**Native, milliseconds.** The first three sequential rows are 4:4:4, the three sailing boats 125 to 127 megapixels.

| File | Megapixels | kento-jpeg | zune-jpeg | Ratio | Ratio on `main` |
| --- | --- | --- | --- | --- | --- |
| dance-class | 14.8 | 77.1 | 76.9 | 1.00 | 1.24 |
| glittering-sea | 55.6 | 277.7 | 281.8 | 0.98 | 1.20 |
| great-wave | 10.0 | 40.8 | 41.8 | 0.97 | 1.37 |
| madame-x | 9.3 | 33.6 | 32.6 | 1.03 | 1.54 |
| wheat-field | 12.7 | 90.9 | 86.5 | 1.04 | 1.16 |
| grande-jatte-study | 2.6 | 19.5 | 19.0 | 1.02 | 1.01 |
| harvesters | 10.7 | 40.7 | 37.4 | 1.09 | 1.18 |
| mada-primavesi | 11.1 | 47.1 | 44.0 | 1.06 | 1.14 |
| mona-lisa | 5.4 | 26.0 | 24.8 | 1.04 | 1.10 |
| red-fuji | 10.3 | 40.2 | 37.6 | 1.06 | 1.16 |
| rhinoceros | 11.6 | 43.7 | 40.2 | 1.08 | 1.18 |
| takiyasha | 7.7 | 29.8 | 26.9 | 1.10 | 1.25 |
| young-woman | 13.3 | 46.1 | 42.6 | 1.08 | 1.21 |
| sailing-boats-evening | 125.8 | 382.3 | 340.9 | 1.12 | 1.31 |
| sailing-boats-mist | 127.2 | 402.2 | 359.7 | 1.11 | 1.31 |
| sailing-boats-night | 125.3 | 428.9 | 384.8 | 1.11 | 1.27 |
| sudden-shower, progressive | 2.5 | 65.7 | 75.0 | 0.87 | 0.85 |
| great-wave, made progressive | 10.0 | 104.1 | 107.3 | 0.97 | 0.99 |
| mona-lisa, made progressive | 5.4 | 70.1 | 79.6 | 0.88 | 0.86 |
| glittering-sea, made progressive | 55.6 | 702.9 | 749.0 | 0.93 | 0.91 |

Every file is inside the target of 1.2, the worst at 1.12. The three made progressive are `jpegtran -progressive`
of the originals.

**Wasm**, `wasm32-wasip2` under Wasmtime 51.0.2, best of seven, as built by default and with `simd128`, which only
lets the compiler use vector registers for the same loops:

| File | Default: kento-jpeg / zune-jpeg, ms | Ratio | On `main` | `simd128`: kento-jpeg / zune-jpeg, ms | Ratio |
| --- | --- | --- | --- | --- | --- |
| great-wave | 105.3 / 102.2 | 1.03 | 1.79 | 70.1 / 64.4 | 1.08 |
| harvesters | 115.8 / 107.9 | 1.07 | 1.32 | 68.8 / 61.5 | 1.11 |
| madame-x | 85.2 / 85.2 | 1.00 | 1.91 | 56.8 / 51.3 | 1.10 |
| mona-lisa | 70.2 / 65.4 | 1.07 | 1.27 | 47.4 / 42.6 | 1.11 |
| young-woman | 134.7 / 128.4 | 1.04 | 1.34 | 78.3 / 72.1 | 1.08 |
| great-wave, made progressive | 193.5 / 260.4 | 0.74 | 0.91 | 151.9 / 208.2 | 0.72 |

**Tried and left out**, each measured on the M2 and no faster:

- Colour conversion through tables of the products: three times the time of the multiplies, which the compiler
  already turns into vector code. Sixteen pixels at a time with a loop a channel: slower too.
- The second pass over all eight rows together, with the block turned about between the passes, three ways: by
  indexed loops, by interleaving steps, and by whole-word steps on 16-bit values. None beat a row at a time.
- The second pass as a sum of each value times fixed weights: no faster.
- A 6 × 6 corner: as slow as the whole transform.
- The first pass's results narrowed to 16 bits: 3 to 8% slower. The second pass with every product one of two
  16-bit numbers as well: 5 to 16% slower natively and 7 to 16% in Wasm as built by default; with `simd128`,
  from 2% faster to 8% slower. Its gain, if any, would be on x86_64, which wasn't measured.
- Dequantising in the decoder without the corner noted, and writing into the plane alone: each 2 to 5% slower
  than before. Together with the corner they are what is kept.

**Fuzzing.** On `ee885c3` but for comments, two workers for three minutes each: `open_decode` 1,732,828 inputs,
`agree` 948,830 and `agree_made` 295,086. No panic and no disagreement.

**x86_64**, measured 2026-12-21 by the Time workflow (`.github/workflows/time.yml`) on GitHub's `ubuntu-26.04`
runners, each an AMD EPYC 7763 with 4 CPUs, over the same 20 files, each timed twice in the run. Milliseconds are
the better of the two passes, built for `x86-64-v2` (run 50894024504). The last column is the same files built at
Rust's default `x86-64` (run 50891357020).

| File | Megapixels | kento-jpeg | zune-jpeg | Ratio, two passes | Ratio at `x86-64` |
| --- | --- | --- | --- | --- | --- |
| dance-class | 14.8 | 123.5 | 116.7 | 1.07 / 1.05 | 1.37 / 1.38 |
| glittering-sea | 55.6 | 451.0 | 422.1 | 1.05 / 1.06 | 1.40 / 1.41 |
| great-wave | 10.0 | 58.1 | 55.5 | 1.04 / 1.04 | 1.26 / 1.27 |
| madame-x | 9.3 | 48.0 | 43.5 | 1.10 / 1.10 | 1.40 / 1.41 |
| wheat-field | 12.7 | 125.3 | 136.1 | 0.92 / 0.90 | 1.23 / 1.23 |
| grande-jatte-study | 2.6 | 26.7 | 27.5 | 0.97 / 0.97 | 1.07 / 1.08 |
| harvesters | 10.7 | 58.4 | 55.6 | 1.05 / 1.05 | 1.30 / 1.31 |
| mada-primavesi | 11.1 | 66.7 | 64.4 | 1.03 / 1.03 | 1.26 / 1.27 |
| mona-lisa | 5.4 | 36.8 | 36.2 | 1.01 / 1.01 | 1.22 / 1.22 |
| red-fuji | 10.3 | 57.4 | 56.0 | 1.02 / 1.02 | 1.27 / 1.27 |
| rhinoceros | 11.6 | 63.0 | 72.2 | 0.86 / 0.87 | 1.12 / 1.12 |
| takiyasha | 7.7 | 43.0 | 40.0 | 1.07 / 1.06 | 1.29 / 1.29 |
| young-woman | 13.3 | 66.5 | 77.6 | 0.85 / 0.85 | 1.09 / 1.09 |
| sailing-boats-evening | 125.8 | 693.9 | 651.4 | 1.06 / 1.06 | 1.26 / 1.27 |
| sailing-boats-mist | 127.2 | 720.2 | 683.4 | 1.05 / 1.05 | 1.23 / 1.23 |
| sailing-boats-night | 125.3 | 754.4 | 709.5 | 1.06 / 1.06 | 1.24 / 1.23 |
| sudden-shower, progressive | 2.5 | 92.5 | 112.4 | 0.82 / 0.82 | 0.86 / 0.85 |
| great-wave, made progressive | 10.0 | 182.4 | 192.1 | 0.95 / 0.94 | 0.99 / 0.99 |
| mona-lisa, made progressive | 5.4 | 98.3 | 120.5 | 0.80 / 0.81 | 0.86 / 0.87 |
| glittering-sea, made progressive | 55.6 | 1286.6 | 1415.7 | 0.91 / 0.90 | 0.98 / 0.99 |

At `x86-64-v2` every file is inside the target, the worst at 1.10. At `x86-64` thirteen of the sixteen sequential files
miss it, by up to 1.41. As rustc 1.100.0's `--emit asm` shows, built for `x86-64` the inverse DCT does its 32-bit
multiplies with SSE2's `pmuludq`, two multiplies and the shuffles between them for four lanes, 130 in all, and is 3,121
instructions long; for `x86-64-v2` it uses SSE4.1's `pmulld`, 78 in all, and is 1,693. `x86-64-v3` (run 50894029380) was
no faster than `x86-64-v2`, its ratios 0.78 to 1.10. A fourth run at `x86-64` landed on an AMD EPYC 9V74 and gave 1.05
to 1.32 on the sequential files, so the shortfall isn't one CPU's. The two passes of a run agree within 0.02 but on the
sailing boats at `x86-64-v3`, whose first pass read 0.95 to 0.96 and second 1.06 to 1.07.

**Timed again, 2026-12-22**, on `f25f4eb`, after the three speed changes that followed 0.1.0 (Deviations), for the
README's figures. `examples/time.rs` as above, every set timed twice, the pixels equal throughout. Milliseconds are the
better of the two passes.

Native, on the Apple M2, best of nine:

| File | Megapixels | kento-jpeg | zune-jpeg | Ratio, two passes |
| --- | --- | --- | --- | --- |
| dance-class | 14.8 | 73.8 | 76.0 | 0.97 / 0.97 |
| glittering-sea | 55.6 | 266.0 | 281.0 | 0.94 / 0.94 |
| great-wave | 10.0 | 39.7 | 41.9 | 0.94 / 0.94 |
| madame-x | 9.3 | 32.6 | 32.6 | 0.99 / 1.00 |
| wheat-field | 12.7 | 87.7 | 86.4 | 1.01 / 1.01 |
| grande-jatte-study | 2.6 | 19.1 | 19.0 | 1.00 / 1.00 |
| harvesters | 10.7 | 39.8 | 37.3 | 1.06 / 1.06 |
| mada-primavesi | 11.1 | 45.9 | 44.0 | 1.04 / 1.04 |
| mona-lisa | 5.4 | 25.5 | 24.9 | 1.02 / 1.02 |
| red-fuji | 10.3 | 39.2 | 37.8 | 1.03 / 1.03 |
| rhinoceros | 11.6 | 42.2 | 40.3 | 1.08 / 1.04 |
| takiyasha | 7.7 | 29.0 | 27.0 | 1.07 / 1.07 |
| young-woman | 13.3 | 44.7 | 42.4 | 1.05 / 1.05 |
| sailing-boats-evening | 125.8 | 377.3 | 341.2 | 1.10 / 1.10 |
| sailing-boats-mist | 127.2 | 395.8 | 358.8 | 1.11 / 1.10 |
| sailing-boats-night | 125.3 | 418.5 | 383.1 | 1.09 / 1.09 |
| sudden-shower, progressive | 2.5 | 63.0 | 74.6 | 0.84 / 0.84 |
| great-wave, made progressive | 10.0 | 94.2 | 107.2 | 0.87 / 0.87 |
| mona-lisa, made progressive | 5.4 | 67.9 | 79.6 | 0.86 / 0.85 |
| glittering-sea, made progressive | 55.6 | 634.3 | 743.7 | 0.85 / 0.85 |

Wasm, `wasm32-wasip2` under Wasmtime 51.0.2, best of seven:

| File | Default: kento-jpeg / zune-jpeg, ms | Ratio, two passes | `simd128`: kento-jpeg / zune-jpeg, ms | Ratio, two passes |
| --- | --- | --- | --- | --- |
| great-wave | 88.9 / 100.5 | 0.87 / 0.88 | 60.4 / 64.5 | 0.93 / 0.92 |
| harvesters | 96.3 / 107.2 | 0.89 / 0.89 | 55.8 / 61.2 | 0.90 / 0.91 |
| madame-x | 74.0 / 84.6 | 0.87 / 0.87 | 49.4 / 51.1 | 0.96 / 0.96 |
| mona-lisa | 56.3 / 65.2 | 0.86 / 0.86 | 35.4 / 41.2 | 0.86 / 0.86 |
| young-woman | 113.4 / 127.7 | 0.88 / 0.88 | 63.3 / 69.9 | 0.89 / 0.90 |
| great-wave, made progressive | 176.7 / 260.9 | 0.67 / 0.67 | 145.6 / 202.7 | 0.72 / 0.71 |

x86_64, by the Time workflow on GitHub's `ubuntu-26.04` runners, best of nine. The ratio of each pass, built for
`x86-64-v2` (runs 51091627474 and 51091636191) and for Rust's default `x86-64` (runs 51092871754, 51092863400 and
51092854307):

| File | EPYC 9V74, `x86-64-v2` | EPYC 9V74, `x86-64` | Xeon 8573C, `x86-64-v2` | Xeon 8573C, `x86-64` | Xeon 6975P-C, `x86-64` |
| --- | --- | --- | --- | --- | --- |
| dance-class | 1.02 / 1.02 | 1.11 / 1.12 | 1.13 / 1.12 | 1.22 / 1.22 | 1.21 / 1.21 |
| glittering-sea | 1.02 / 1.01 | 1.11 / 1.12 | 1.12 / 1.11 | 1.22 / 1.21 | 1.21 / 1.22 |
| great-wave | 1.01 / 1.00 | 1.12 / 1.12 | 1.08 / 1.09 | 1.20 / 1.18 | 1.18 / 1.17 |
| madame-x | 1.07 / 1.06 | 1.16 / 1.16 | 1.13 / 1.12 | 1.22 / 1.22 | 1.20 / 1.20 |
| wheat-field | 0.88 / 0.89 | 0.99 / 1.00 | 0.98 / 0.98 | 1.09 / 1.09 | 1.09 / 1.08 |
| grande-jatte-study | 0.98 / 0.99 | 1.09 / 1.09 | 1.05 / 1.04 | 1.13 / 1.13 | 1.12 / 1.12 |
| harvesters | 1.04 / 1.03 | 1.17 / 1.17 | 1.11 / 1.11 | 1.23 / 1.22 | 1.20 / 1.20 |
| mada-primavesi | 1.03 / 1.03 | 1.16 / 1.16 | 1.10 / 1.09 | 1.20 / 1.20 | 1.18 / 1.18 |
| mona-lisa | 1.02 / 1.01 | 1.13 / 1.13 | 1.07 / 1.07 | 1.20 / 1.18 | 1.15 / 1.16 |
| red-fuji | 1.01 / 1.01 | 1.14 / 1.14 | 1.09 / 1.08 | 1.20 / 1.19 | 1.17 / 1.18 |
| rhinoceros | 0.84 / 0.84 | 0.99 / 0.98 | 0.97 / 0.97 | 1.09 / 1.09 | 1.09 / 1.08 |
| takiyasha | 1.05 / 1.05 | 1.16 / 1.17 | 1.15 / 1.14 | 1.21 / 1.23 | 1.21 / 1.20 |
| young-woman | 0.82 / 0.83 | 0.98 / 0.99 | 0.95 / 0.95 | 1.07 / 1.07 | 1.07 / 1.07 |
| sailing-boats-evening | 1.03 / 1.04 | 1.16 / 1.16 | 1.15 / 1.15 | 1.24 / 1.24 | 1.21 / 1.21 |
| sailing-boats-mist | 1.04 / 1.04 | 1.15 / 1.16 | 1.15 / 1.15 | 1.24 / 1.24 | 1.20 / 1.20 |
| sailing-boats-night | 1.04 / 1.04 | 1.17 / 1.17 | 1.15 / 1.16 | 1.24 / 1.24 | 1.21 / 1.21 |
| sudden-shower, progressive | 0.83 / 0.83 | 0.91 / 0.93 | 0.82 / 0.82 | 0.90 / 0.90 | 0.89 / 0.88 |
| great-wave, made progressive | 0.91 / 0.92 | 0.98 / 0.99 | 0.88 / 0.88 | 0.98 / 0.98 | 0.96 / 0.96 |
| mona-lisa, made progressive | 0.83 / 0.82 | 0.92 / 0.92 | 0.81 / 0.81 | 0.90 / 0.90 | 0.89 / 0.89 |
| glittering-sea, made progressive | 0.89 / 0.88 | 0.95 / 0.95 | 0.86 / 0.86 | 0.94 / 0.95 | 0.94 / 0.93 |

On the M2 every file is inside the target of 1.2, at 0.84 to 1.11, and in Wasm every file is under 1, at 0.67 to
0.96. At `x86-64-v2` the ratios are 0.82 to 1.07 on the EPYC 9V74 and 0.81 to 1.16 on the Xeon 8573C. At `x86-64`
they are 0.91 to 1.17 and 0.90 to 1.24 on those two and 0.88 to 1.22 on the Xeon 6975P-C, where 0, 8 and 5 of the 20
files miss the target. No run landed on an EPYC 7763, the CPU of the figures above, so those are not timed again. The
M2 was not idle: two of macOS's storage processes held more than a core between them. Its two passes agree within 0.04.

## Deviations

- **The end of the long run, and the plan closed, review.** Standard, on `9f06f72..6fa1306`. `/code-review` (medium)
  found no important issue. The reviewer (Sonnet, at medium effort) found no Critical finding or Warning. Its two
  Suggestions, a wrong aside in a comment and the date in `docs/architecture.md`, are taken, with no re-run.
- **The plan closed, checks run.** On the commit that archives this plan: `cargo build --release`, `cargo test --locked`
  (86 passed), `cargo clippy --locked --all-targets -- -D warnings` and `cargo fmt --check`, and the last three in
  `fuzz/` (5 passed), all clean.
- **The long run stopped on a DC table no scan uses.** On 2026-12-22, on `cfb624f`, `agree` made a file with a second
  set of Huffman tables after its scan, whose DC table has the symbol 64. zune-jpeg refuses such a table wherever it is;
  kento-jpeg refuses it only when a scan uses it, and so does `djpeg`, which gives the same pixels for the file with
  that symbol mended or the tables cut off. A DC table with that symbol, before the scans or after them, changes no
  pixel `djpeg` gives for a 4:2:0, a progressive and a grey file. `agree` now leaves out that refusal. No decoder
  change. CPU-hours when it stopped: `open_decode` 15.6, `agree` 10.2, `agree_made` 12.9. Checked on `9f06f72` plus
  this change: `cargo build --release`, `cargo test --locked` (86 passed), `cargo clippy --all-targets -- -D warnings`
  and `cargo fmt --check`, and the last three in `fuzz/` (5 passed), all clean; the file that stopped the run passes.
- **Two items settled without being done as written.** The user agreed both on 2026-12-22. Stage 0 asked for decoding's
  share of a kento trace on x86_64, as a guide to Stage 6. Stage 6 is finished, with decoding itself timed on x86_64 and
  the result accepted, so the share would decide nothing. Stage 7 asked for comic-spec's traces to be remade. That waits
  on a kento release with kento-jpeg in it (0.7.0 has none) and on comic-spec moving to it from 0.3.0, neither of them
  work in this repository. The item for comic-spec's backlog is on its `docs/backlog-kento-jpeg` branch, not yet merged.
  Review: light, on `dd2ff50..f25cca5`. The reviewer (Sonnet, at low effort) found no Critical finding and one Warning,
  that this plan had the item in that backlog already; the wording is mended as it suggested, with no re-run. CI passed
  on all four platforms on `dd2ff50`, and only this plan has changed since.
- **The fuzz crate's tests in the Definition of Done, review.** Light, on `72bda3b..21a6eb1`, with no `/code-review`
  before it. The reviewer (Sonnet, at low effort) found nothing above a Suggestion: to name them in `CLAUDE.md`'s
  commands too. That is done, and its review, light, on `6149664..1e7f433`, found nothing.
- **zune-jpeg's refusals of Adobe segments, review.** Standard, on `59d6c15..cfb624f`. `/code-review` (medium) found no
  important issue. The reviewer (Sonnet, at medium effort, 4 min, 57,000 tokens) found no Critical finding or Warning.
  It put Adobe segments of five transforms, short and long, in three places in the corpus files under 200 KB: all 4,570
  that decode pass `agree`, and `djpeg` gives the same pixels for those it can convert. Its three Suggestions are
  taken: a test that kento-jpeg refuses a transform of 255 where it settles the colours, and two corrections to a
  comment.
- **The long run stopped on an Adobe segment.** On 2026-12-22, on `3301b0e`, `agree` made a four-channel file with an
  Adobe segment after its scan, whose colour transform is 255. zune-jpeg refuses it; kento-jpeg had settled the colours
  and passes over it. `djpeg` does too: the same segment in 4:2:0 and grey files, sequential and progressive, before a
  scan where a JFIF segment or one channel settles the colours and after it, changes no pixel and brings no warning,
  and nor does one too short to hold a transform, which zune-jpeg also refuses. `agree` now leaves out both refusals.
  No decoder change. CPU-hours when it stopped: `open_decode` 5.4, `agree` 2.9, `agree_made` 3.1. Checked on `59d6c15`
  plus this and the change below: `cargo test --locked` (86 passed), `cargo clippy --all-targets -- -D warnings` and
  `cargo fmt --check`, and the same three in `fuzz/` (4 passed), all clean; the file that stopped the run passes.
- **The new corpus files broke a fuzz crate test on main.** Three of the photographs are past the fuzz targets' limit of
  2^20 pixels, which `the_corpus_agrees_but_where_the_oracle_cant_check` read the corpus with, so CI failed on
  `59d6c15`. The fuzz crate's tests hadn't been run on that branch. The test now has limits of its own.
- **Files from other encoders in the corpus, review.** Light, on `b456092..e7e5bca`, with no `/code-review` before it.
  The reviewer (Sonnet, at low effort) found nothing.
- **Files from other encoders in the corpus.** Six more, two from Apple's ImageIO and four from FFmpeg's `mjpeg`, since
  nearly every file was from `cjpeg`. No decoder change was needed, no earlier hash moved, and zune-jpeg gives the
  same pixels for each. Checked on `b456092` plus the change: `cargo test`, and `cargo test --target wasm32-wasip2
  --profile checked` under Wasmtime 51.0.2 (86 passed each). No Rust source changed. Then four photographs from
  Wikimedia Commons, all CC0: a Panasonic camera's, a Nokia phone's, Photoshop CS5's and Lightroom Classic 13's, with
  the same result and the same checks. Of eight downloaded, three had been saved again by another program and one
  showed a recognisable child, so those were left out.
- **CI tests Wasm with `simd128` on too, review.** Light, on `1fba77c..c625d01`, with no `/code-review` before it. The
  reviewer (Sonnet, at low effort) found nothing.
- **CI tests Wasm with `simd128` on too.** A step in the `wasm` job, since the README advises the flag. Checked on
  `1fba77c` plus the change, with the step's command and flag, under Wasmtime 51.0.2: 86 passed, and with Wasmtime's
  SIMD turned off the module is refused, so the flag takes effect. No Rust source changed.
- **`simd128` advised for Wasm callers, review.** Light, on `3301b0e..e8dc70c`, with no `/code-review` before it. The
  reviewer (Sonnet, at low effort, 18 s, 36,000 tokens) found nothing.
- **`simd128` advised for Wasm callers.** The README's "In Wasm" gives the flag, with the saving from the table below
  (14–33% over its four files, the after columns). Checked on `3301b0e` with the flag set as the README sets it:
  `cargo test --target wasm32-wasip2 --profile checked` under Wasmtime 51.0.2 (86 passed, the corpus hashes among
  them), and `examples/time.rs` built so is refused by Wasmtime with SIMD turned off. CI tests Wasm without the flag.
- **Progressive blocks dequantised in the transform, review.** Thorough, on `a1f520a..c3cd2f7`. `/code-review` (high)
  found no important issue. The reviewer (Sonnet, at high effort, 6 min, 62,000 tokens) found no Critical finding or
  Warning. It re-ran the native build, tests, clippy and fmt; decoded 150,000 mutated progressive corpus files with
  `a1f520a` and the branch, identical pixels or refusals on every one, 25,618 of them refused for a coefficient; and
  found two edits that `cargo test` missed: `stored` without its check for a block of DC alone or a 2 × 2 corner. Both
  Suggestions are taken: the test's quantisation table no longer has a step of 0 at the DC, its sizes include 2 × 2,
  and both edits now fail it (checked); and the IDCT bullet in `docs/architecture.md` is rewrapped. `cargo test
  --release` and `--profile checked` (86 passed each), `cargo clippy` and `cargo fmt --check` were clean after.
- **Progressive blocks dequantised in the transform.** From the private backlog's item on progressive files, the
  widest gap. `sample` on the Met's progressive great-wave put 20% of kento-jpeg's time in `idct::prepared`, which
  multiplied all 64 stored coefficients into a new array before the transform. Now `idct::stored` finds the corner
  from the stored coefficients and `corner` dequantises and checks only that corner as it copies it, through a
  loader; sequential blocks pass a plain one and no check. A step of 0 can make the corner larger than the products
  need, which changes no sample. On a progressive file with successive approximation, 58% of the time was in
  `ac_bit` and `correct`; a `& 63` on each zigzag place drops a bounds check there. A one-bit read in `correct`, and
  the mask in `ac_band`, gained nothing and are left out. `examples/time.rs`, alternating `a1f520a` and the branch
  twice, best of 5 natively and of 3 in Wasm, nothing else running:

  | File | Native before (ms) | after | Wasm before | after | Wasm `simd128` before | after |
  | --- | --- | --- | --- | --- | --- | --- |
  | Met great-wave, progressive | 55.2 | 50.9 | 123.8 | 113.1 | 88.3 | 79.2 |
  | great-wave, successive approximation | 104.3 | 95.6 | 188.8 | 178.1 | 159.7 | 146.6 |
  | sudden-shower, progressive | 65.0 | 63.4 | 97.2 | 97.4 | 86.6 | 83.5 |
  | great-wave, sequential | 40.0 | 39.8 | 88.0 | 89.4 | 59.7 | 60.3 |

  `corner` is always inlined, so each loader has its own six copies: the module of one function around the decoder
  that the comparison measures, for `wasm32-unknown-unknown`, grows from 89.9 KB to 105.4. Sharing the transform
  behind an uninlined function cut that to 97.4 KB but was about 1% slower on progressive files and 1.5–3% on the
  sequential one, so it was not kept. Against `f16f69b`, before today's three changes, in one run: progressive files
  take 7–17% less time in Wasm and 7–16% less natively, sequential ones 14–15% less in Wasm and 2–4% less
  natively, so the changelog folds them into one line. Checks on `a1f520a` plus the change, before committing:
  `cargo build --release`, `cargo test --release` (86 passed), `cargo test --profile checked` natively and for
  `wasm32-wasip2` under Wasmtime 51.0.2 (86 passed each), `cargo clippy --all-targets -- -D warnings` natively and
  for `wasm32-wasip2`, `cargo fmt --check`, and in `fuzz/` `cargo fmt --check`, `cargo test` (3 passed) and `cargo
  clippy --all-targets -- -D warnings`, all clean. The three fuzz targets, with debug assertions on, two workers for
  three minutes each from the long run's corpus and seeds: `open_decode` 1,336,531 runs, `agree` 702,448,
  `agree_made` 202,646; nothing found.
- **The inverse DCT's range checks made where their values are made.** Found 2026-12-21 while looking for why
  plain Wasm is slower than plain C: `idct::corner` read a block's coefficients and the first pass's results a second
  time to check them against ±16,383, loops that native builds turn into vector code and Wasm runs one value at a
  time. Now `scan::block` keeps the furthest coefficient as it dequantises a sequential block, `idct::prepared`
  dequantises a progressive block, finds its extent and checks it in one loop, and `idct::pass` keeps the furthest
  result as it writes. The refusals, their order within a block and their bytes are unchanged; `corner` keeps the
  coefficient check as a `debug_assert!`. A variant that checked a progressive block's 64 coefficients in a loop of
  their own was slower (128.8–129.6 ms against 122.7–124.4 on the Met file made progressive). `examples/time.rs`,
  best of five in Wasm and of nine natively, alternating `657ab97` and the branch twice, nothing else running; the
  progressive file is a 2.36 MB copy of great-wave, not the one timed for `AcTable::next` above:

  | File | Wasm before (ms) | Wasm after | Native before | Native after |
  | --- | --- | --- | --- | --- |
  | great-wave | 97.4 | 88.1 | 40.7 | 40.0 |
  | young-woman | 124.3 | 111.5 | 46.2 | 45.5 |
  | harvesters | 106.2 | 95.4 | 40.6 | 40.2 |
  | madame-x | 80.1 | 73.0 | 33.8 | 33.2 |
  | great-wave, progressive copy | 126.7 | 122.5 | 56.6 | 54.8 |

  Checks on `657ab97` plus the change, before committing: `cargo build --release`, `cargo test --release` (86 passed),
  `cargo test --profile checked` natively and for `wasm32-wasip2` under Wasmtime 51.0.2 (86 passed each), `cargo
  clippy --all-targets -- -D warnings` natively and for `wasm32-wasip2`, `cargo fmt --check`, and in `fuzz/` `cargo
  fmt --check`, `cargo test` (3 passed) and `cargo clippy --all-targets -- -D warnings`, all clean. The three fuzz
  targets, with debug assertions on, two workers for three minutes each from the long run's corpus: `open_decode`
  1,611,010 runs, `agree` 782,478, `agree_made` 266,668; nothing found. Against `f16f69b`, before `AcTable::next` was
  inlined, in one Wasm run as above, the two changes together take 14–18% off the sequential files (great-wave 104.9
  to 88.0 ms, young-woman 134.2 to 111.6, harvesters 115.7 to 95.0, madame-x 85.3 to 73.0) and 10% off the progressive
  copy (136.1 to 122.5), so the changelog gives them one line.
- **The inverse DCT's range checks, review.** Thorough, on `657ab97..bd72b44`. `/code-review` (high) found no
  important issue. The reviewer (Sonnet, at high effort, 11 min, 66,000 tokens) found no Critical finding or Warning.
  It re-ran the native build, tests, clippy and fmt; decoded 159,000 mutated corpus files with `657ab97` and the
  branch, identical pixels and refusals at the same bytes on every one; and found that each of 11 edits to the new
  checks fails `cargo test`. Of its two Suggestions, the one to say that the decode time saved in Wasm is a sequential
  file's is taken in `docs/architecture.md`; the other, to name the callers' check in the module comment, is left, as
  `samples`'s doc already says it.
- **The corpus README on `440-tall`.** It said zune-jpeg 0.5.17 gives other pixels for `440-tall`; it refuses it, as it
  does `420-tall` ("Invalid component dimensions, would panic"), with the corpus test's options (strict, vector code
  off), checked 2026-12-21. `ORACLE_DIFFERS` covers both either way. Light review on `6ece156..a130f30`: no Critical
  finding or Warning; its Suggestion to say the same in `docs/architecture.md` was taken.
- **`AcTable::next` always inlined.** Found 2026-12-21 while looking for why plain Wasm is slower than plain C: LLVM
  inlines it into `scan::block` on aarch64 but leaves it a call for each coefficient in `wasm32`, at the same
  `#[inline]`. `#[inline(always)]` is exact. `examples/time.rs` in Wasm, best of seven, alternating `main` and the
  branch twice with the fuzz run paused: great-wave 104.4 to 97.4 ms, young-woman 133.8 to 124.3, harvesters 115.4
  to 106.4, madame-x 85.3 to 80.0, great-wave made progressive 193.4 to 191.1. The bench driver natively gave 40.6
  and 40.4 ms on great-wave before and after. Checks on `f16f69b` plus the change, before committing: `cargo build
  --release`, `cargo test --release` (85 passed), `cargo test --profile checked` natively and for `wasm32-wasip2`
  under Wasmtime 51.0.2 (85 passed each), `cargo test --release --target wasm32-wasip2` (85 passed), `cargo clippy
  --all-targets -- -D warnings` and `cargo fmt --check`, all clean.
- **`AcTable::next` always inlined, review.** Standard, on `f16f69b..451aab3`. `/code-review` (medium) found no
  important issue. The reviewer (Sonnet) found no Critical finding, Warning or Suggestion.
- **Stage 6 on x86_64, accepted at `x86-64-v2`.** The user chose on 2026-12-21 to document `x86-64-v2` rather than
  change the arithmetic for x86_64. The README tells x86_64 callers to build for it, with a `.cargo/config.toml` for
  every x86_64 target and nothing else, which `cargo build -v` showed passing `-C target-cpu=x86-64-v2` for
  `x86_64-unknown-linux-gnu` and nothing for `aarch64-apple-darwin`; the brief says the target on x86_64 is for that
  level. The Time workflow builds for it unless given other `rustflags`, and its `perf` step is gone: on the runner
  it gave addresses with no names. The 16-bit inverse DCT that `pmaddwd` would suit stays untried; it would serve
  callers who keep Rust's default.
- **Stage 6 on x86_64, review.** Light, on `159bf0f..e11beaf`. The reviewer (Sonnet, 22 s, 28,000 tokens) found no
  Critical finding and one Warning: the docs equated `x86-64-v2` with SSE4.1, though it also needs SSE4.2, POPCNT and
  more, so a Penryn, which has SSE4.1, would fault too. Fixed in the README, brief and changelog. Of its Suggestions,
  two are taken: the README's figures say they are a GitHub runner's, and the plan says the instruction counts are
  from `--emit asm`.
- **Stage 6 on x86_64, re-run.** Light, on `e11beaf..187733d`, the Warning's fix. The reviewer (Sonnet) found no
  Critical finding and no Warning.
- **The Time workflow.** For Stage 6's owed x86_64 figure. `examples/time_files.py` takes the originals through kento's
  `bench/originals.py` at a pinned commit, which checks each file's SHA-256. Where a museum serves another file of the
  same picture, it rebuilds the recorded one with `jpegtran` if it can, and marks the row if not: the Met's great-wave
  is now progressive with metadata, and `jpegtran -copy none -optimize`, less the JFIF segment it adds, gives back the
  recorded `cbb9988f…` exactly. The three progressive files are the runner's `jpegtran -progressive`, whose bytes may
  differ from those timed on the M2 but whose coefficients don't. The run's summary holds the runner's image, `lscpu`
  and `free`, `jpegtran`'s version, the start of each file's SHA-256 and its source, and the two passes. Every step runs
  under `bash -eo pipefail`, so a failure piped into the summary still fails the run. The fetch step and the timing
  example were run on the M2 against kento's cached originals, and the rebuild against the Met's current file; the
  museums have not been fetched from a runner yet. Checks on the commit that adds it, macOS aarch64: `cargo build
  --release`, `cargo test` (84 passed, and 1 doc-test), `cargo clippy --all-targets -- -D warnings` and `cargo fmt
  --check`, all clean; no Rust changed. The reviewer also ran the fetch with the three cached Met files deleted, so the
  Met was fetched live, and all three were rebuilt to their recorded hashes.
- **The Time workflow, review.** Thorough, on `ad8b696..d52faad`. `/code-review` at high found two issues it graded
  important: the Met's newer files would have been timed in place of the recorded ones, and `apt-get` installed without
  `apt-get update`. Both are fixed in that range. The reviewer (Sonnet, 2 min 23 s, 60,000 tokens) found no Critical
  finding and one Warning: steps piped into `tee` would pass on a failure, since a `run:` with no `shell:` gets no
  pipefail. Fixed with `shell: bash` for the job. Of its four Suggestions, two are taken: `jpegtran`'s version in the
  summary, and the plan's wording on the hashes. Left: a note in the workflow that its first run waits for main,
  since GitHub dispatches a new workflow only from the default branch; and nothing to add on museums refusing a runner,
  which now fails the run.
- **The Time workflow, re-run.** Thorough, on `d52faad..613f109`, the Warning's fix. The reviewer (Sonnet, 59 s, 38,000
  tokens) found no Critical finding and no Warning: a failure in the middle of a group or loop piped into `tee` now
  fails the step. It made three optional Suggestions, none taken.
- **After 0.1.0, the corpus grew by two.** `420-no-jfif.jpg` and `420-progressive-no-jfif.jpg` are `420` and
  `420-progressive` less their JFIF segment. Until them, the corpus's one YCbCr file without that segment was
  `444-dqt-between.jpg`, which is made of chosen blocks, extended sequential and 4:4:4. `djpeg`, kento-jpeg and
  zune-jpeg 0.5.17 give both new files the pixels of `420`. `make.sh` gave the bytes of every other file again.
- **The no-JFIF files, checks run.** On the commit that adds them, before its last changes to this plan, the corpus's
  README and the reviewer's notes, macOS aarch64: `cargo build --release`, `cargo test`, `cargo test --target
  wasm32-wasip2 --profile checked` under Wasmtime 51.0.2 (84 passed and 1 doc-test each), `cargo clippy --all-targets
  -- -D warnings` and `cargo fmt --check`, all clean.
- **The no-JFIF files, review.** Thorough, on the whole branch from `69bdc48`, since it changes a script, and before
  its commits were squashed into one. `/code-review` at high found nothing it graded important. The reviewer (Sonnet,
  1 min 11 s, 46,000 tokens) found no Critical finding and no Warning, and made two Suggestions. One is taken: the
  corpus's README names the new files among those that share a hash. Left: listing them in the unit test of the
  corpus's layouts and colours, since their hashes already hold them to YCbCr.
- **0.1.0, checks run.** On `ed4ce51`, macOS aarch64: `cargo build --release`, `cargo test`, `cargo test --profile
  checked` and `cargo test --target wasm32-wasip2 --profile checked` under Wasmtime 51.0.2 (84 passed and 1 doc-test
  each), `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `cargo doc --no-deps` with warnings denied
  and `cargo publish --dry-run`, all clean. CI passed on Linux aarch64, Linux x86_64 and in Wasm on `e11223f`,
  whose code is the same, and on macOS aarch64 too on `6013290`, from which only comments and layout in `src/` differ.
- **0.1.0, review.** Light, on `e11223f..0d6b3db`, with no `/code-review` before it. The reviewer (Sonnet, 13 s,
  24,000 tokens) found no Critical finding and no Warning, and made three Suggestions. One is taken: the entry above
  says which commit CI ran on.
- **The rest of the documentation audit, checks and review.** On `3d9b133`, macOS aarch64: `cargo build
  --release`, `cargo test` (84 passed, and 1 doc-test), `cargo clippy --all-targets -- -D warnings`, `cargo fmt
  --check` and `cargo doc --no-deps` with warnings and missing documentation denied, all clean. Review: light, on
  `6013290..3d9b133`, with no `/code-review` before it. The reviewer (Sonnet, 15 s, 29,000 tokens) found no
  Critical finding and no Warning, and made three Suggestions, none taken. After it, the brief's count of the
  code's lines was corrected from about 2,550 to about 2,600: 2,576 before each file's tests, counted on this
  branch.
- **Documentation outside the stages, checks and review.** On `0f13e69`, macOS aarch64: `cargo build --release`,
  `cargo test` (84 passed, and 1 doc-test), `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and
  `cargo doc --no-deps` with warnings denied, all clean. Review: light, on `2341f9f..0f13e69`, with no
  `/code-review` before it. The reviewer (Sonnet, 13 s, 26,000 tokens) found no Critical finding and no Warning,
  and made three Suggestions, none taken yet.
- **Stage 6, checks run.** On `ee885c3`, macOS aarch64: `cargo build --release`, `cargo test` (83 passed),
  `cargo test --profile checked` (83 passed), `cargo test --target wasm32-wasip2 --profile checked` under Wasmtime
  51.0.2 (83 passed), `cargo clippy --all-targets -- -D warnings` natively and for `wasm32-wasip2`, the same for
  `fuzz/`, and `cargo fmt --check`, all clean. CI has not run: the repository has no remote.
- **Stage 6, review.** Thorough, on `25ea2bb..5b4248c`. `/code-review high` found nothing it graded important. The
  reviewer (Sonnet, 5 min 36 s, 76,000 tokens) found no Critical finding, one Warning and three Suggestions. Against
  `25ea2bb` it decoded 618,000 damaged corpus files with both, and every picture and every refusal was the same. The
  Warning, that the changelog gave the native range for Wasm too, is fixed in its suggested words. Two Suggestions
  are taken: a test of a first pass out of range in its last row alone, which no test had, and three lines of the
  architecture document. One is left: `examples/time.rs` panics on `--best` with no count.
- **Stage 6, checks after the review.** On `cdb87c6`, macOS aarch64: `cargo build --release`,
  `cargo test` and `cargo test --profile checked` (84 passed each), `cargo clippy --all-targets -- -D warnings` and
  `cargo fmt --check`, all clean.
- **Stage 6, the model.** Done on Fable 5.2, as the plan suggests. Dequantising in the decoder and writing into
  the plane were the user's suggestions.
- **Stage 5, review.** Thorough, on `95c941f..a972255`. `/code-review high` found one important fault, that GitHub
  would drop the fuzz job's saved inputs between weekly runs, fixed by running twice a week. The reviewer (Sonnet,
  14 min 17 s, 120,000 tokens) found no Critical finding and three Warnings, all fixed: no test had a band end in a code
  for sixteen zeros, which made files now do in first and later scans; none had a run of 1,024 empty blocks or more,
  which a test in `tests/decode.rs` now has; and CI ran the fuzz crate's tests without overflow checks. Its
  Suggestions on comments and counts were taken. One was left: the fuzz job's saved inputs grow, as nothing thins them
  out. Six faults put into a copy, one at a time, in the places it named, each fail a test. With the fixes in, the
  build, the three test runs (81 passed each), `fuzz/`'s three tests, clippy natively, for `wasm32-wasip2` and for
  `fuzz/`, and both `cargo fmt --check` are clean. A second run on the fixes, `a972255..90846f0`, standard,
  with `/code-review medium` before it, found nothing.
- **Stage 5, checks run.** On `0bbc2a9`, macOS aarch64: `cargo build --release`, `cargo test`, `cargo test --profile
  checked` and `cargo test --target wasm32-wasip2 --profile checked` under Wasmtime (80 passed each), `cargo clippy
  --all-targets -- -D warnings` natively and for `wasm32-wasip2`, the same for `fuzz/`, `fuzz/`'s three tests, and
  `cargo fmt --check`, all clean. `cargo publish --dry-run`, and `fuzz/`'s clippy and format again, on the commit
  before this record, clean.
- **Stage 5, the fuzz job.** libFuzzer from no seeds kept to inputs of under 40 bytes and missed a planted fault that
  long seeds find in a second, so the job makes long ones. With `-fork` it exits 0 after a failure, since its status is
  77 × 256, so the job fails if an input was left in `fuzz/artifacts/`.
- **Stage 5, messages.** All were read through. One changed: a scan's "bits 0 and 0" are now "bit positions 0 and 0".
- **Stage 4, review.** Thorough, on `a98def4..2a73bce`. `/code-review high` found nothing it graded important. The
  reviewer (Sonnet, 10 min 5 s, 133,000 tokens) found no Critical finding and no Warning, and made three Suggestions,
  all taken: the doc of `Error::Damaged`, the architecture's list of what is changed in place, and long lines. It
  matched 1,240 more progressive files and some 1,500 damaged ones that decode to `djpeg`, and named a gap in the
  tests, a run of blocks in a refining scan, which now has one. With those changes in, the build, the three test
  runs (79 passed each), clippy natively and for `wasm32-wasip2`, and `cargo fmt --check` are clean.
- **Stage 4, checks run.** On `c82f232`, macOS aarch64: `cargo build --release`, `cargo test`, `cargo test --profile
  checked` and `cargo test --target wasm32-wasip2 --profile checked` under Wasmtime (78 passed each), `cargo clippy
  --all-targets -- -D warnings` natively and for `wasm32-wasip2`, the same for `fuzz/`, `cargo fmt --check` and
  `cargo publish --dry-run`, all clean.
- **Stage 4, stricter than `djpeg` inside a progressive scan.** Refused here: a run of blocks past the end of its scan
  or restart interval, coefficients past the band, a new coefficient of more than one bit in a scan of later bits, and
  a coefficient past 16 bits. The brief lists them.
- **Stage 4, where a block out of range is placed.** A progressive file's blocks are transformed once every scan is
  read, so the byte given is that of the last scan of the block's channel.
- **Stage 4, `NOTICE`** lists the progressive passes, which follow libjpeg-turbo's `src/jdphuff.c`.
- **Stage 3, pre-merge review.** `3e8f76f..4030dda`, thorough. `/code-review` at high found nothing it graded
  important. The reviewer (Sonnet) found no Critical finding and no Warning, and made three Suggestions. 832 more
  `cjpeg` files and the 1,826 damaged corpus files that decoded and have a reference all matched `djpeg`, and none
  of 3,877 damaged files panicked. Two Suggestions, of wording, are taken. Left for Stage 6: `pixels` allocates its
  two chroma rows once for each row of units.
- **Stage 3, checks run.** On `34edce8`, macOS aarch64: `cargo build --release`, `cargo test`, `cargo test --profile
  checked` and `cargo test --target wasm32-wasip2 --profile checked` under Wasmtime (74 passed each), `cargo clippy
  --all-targets -- -D warnings` natively and for `wasm32-wasip2`, the same for `fuzz/`, `cargo fmt --check` and
  `cargo publish --dry-run`, all clean.
- **Stage 3, the corpus grew** by three files, to 103: `rgb-420`, and `440-tall` and `420-tall`, whose luma is four
  blocks tall in a unit. The last two are listed in `ORACLE_DIFFERS`.
- **Stage 3, the memory figure** counts two rows more, of the chroma at full width, where chroma is half size.
- **Stage 2, pre-merge review.** `409e280..2f53c16`, thorough. `/code-review` at high found nothing it graded
  important. The reviewer (Sonnet) found no Critical finding, two Warnings and three Suggestions. It ran 14,102
  damaged corpus files and 182 more from `cjpeg`: no panic, and every file that decoded matched `djpeg`. Fixed
  since: this record for `2f53c16`, what the docs say of where an error in a scan's data is placed, and two long
  lines. No re-run: the fixes are to prose, in the wording the finding gave. Left: the message for a missing
  restart marker, which says the data goes on after its last block.
- **Stage 2, checks run on `2f53c16`**, after the IDCT changed: the commands below but `cargo package`, all clean,
  with 67 tests passed each way. `open_decode` ran 645,275 inputs in 46 s with no panic.
- **Stage 2, checks run.** On `e0fe4fe`, macOS aarch64: `cargo build --release`, `cargo test` (66 passed), `cargo
  test --profile checked` (66 passed), `cargo test --target wasm32-wasip2 --profile checked` under Wasmtime 51.0.2
  (66 passed), `cargo clippy --all-targets -- -D warnings` natively and for `wasm32-wasip2`, the same for `fuzz/`,
  `cargo fmt --check` for both, and `cargo package`, all clean. Linux and x86_64 have not run: the repository has
  no remote, so no CI.
- **Stage 2, no shortcut for a column of zero AC coefficients.** The plan asked for libjpeg-turbo's. It was
  built, and dropped when the transform went to eight lines at a time, which leaves no column to skip. A test
  holds the full transform to the shortcut's result for every DC value in range.
- **Stage 2, the bounds.** The bound on a dequantised coefficient never decides alone: a block with one at 16,383
  passes the first pass's bound, so there is no corpus file just inside it. Nor does +16,383 after the first
  pass, which gives a sample of 512. The corpus holds a block at −16,383, one with a sample of 511 and one of
  −512, and `tests/refused/` one past each and both signs of the coefficient. `djpeg`'s two paths differ on four
  of those five; on the block at −16,384 they agree, so that bound is a step stricter than it need be there.
- **Stage 2, a block off the picture** is read and not transformed, so it isn't refused for its range. It has no
  pixel, and `decompress_onepass` in libjpeg-turbo's `src/jdcoefct.c` skips it.
- **Stage 2, a sequential file in several scans holds samples**, a byte each, not coefficients, and
  `Header::memory` says so. `decode` refuses a file whose figure is past what the machine can address, or that
  there is no memory for, as `TooMuchWork`.
- **Stage 2, the all-ones code.** `djpeg` 3.2.2 refuses `tests/refused/huffman-all-ones.jpg`: "Bogus Huffman table
  definition".
- **Stage 2, stricter than `djpeg` inside a scan.** The brief lists what is refused here and decoded there, and
  docs/architecture.md which of it `djpeg` warns of. Not in this plan before: an AC symbol of no meaning in a
  sequential file, data after the last block, and a DC coefficient past 16 bits.
- **Stage 2, a module more.** `decode` runs the steps in order, so `lib` holds the public surface alone.
- **Stage 2, progressive files** have their scans' headers and order checked before they are refused, which is
  how the fuzz target reaches all of `header::scan` and `header::Progress`.
- **Stage 1, the corpus grew.** 25 files joined it, 95 in all: five with doubled sampling factors; sizes 3, 4
  and 5 pixels a side in each layout, since libjpeg-turbo smooths 4:2:2 and 4:2:0 chroma only where it is stored
  more than two samples wide (`jinit_upsampler` in its `src/jdsample.c`); and 4:4:0 files 1 and 2 pixels wide,
  since that test doesn't apply to 4:4:0. zune-jpeg 0.5.17 gives all 92 `djpeg` hashes.
- **Stage 1, the refusals are bytes in tests as well as files.** `tests/refused/` holds 13 files a real encoder
  made, with the message for each in `expected.txt`. Refusals no encoder will write (a table numbered past the
  fourth, scans out of order) are built from bytes in `src/header.rs`'s unit tests.
- **Stage 1, Huffman tables.** A table that uses the code of all ones is refused, as libjpeg-turbo refuses it:
  `jpeg_make_d_derived_tbl` in its `src/jdhuff.c` refuses a table whose next code after a length doesn't fit in
  that length. Not yet run against `djpeg`; Stage 2 does when tables are built.
- **Stage 1, a sequential file in several scans holds its coefficients.** Its first scan can't be turned to
  pixels until the others are read, so `Header::memory` charges it as a progressive file, from the channel count
  in the first scan's header. This is no more than a progressive file takes, so decision 6 stands. Stage 2 may
  hold less (a byte a sample) and must not hold more.
- **Stage 1, stricter than `djpeg` in five places the brief names.** Refused here and decoded by `djpeg`:
  bytes between segments and a sequential scan with other spectral fields than 0 to 63 whole, on which it
  warns; a TEM marker, a restart marker before the first scan, and a DAC segment in a Huffman file, which it
  passes over in silence. A marker the format keeps unused is refused by both (`read_markers` in
  `src/jdmarker.c`); an earlier version of the brief said `djpeg` decoded it.
- **Stage 1, libjpeg-turbo's source.** Claims about what libjpeg-turbo does are now read from its source at
  tag 3.2.2 (commit `1c00544`), cloned outside this repository, and cite the file and function.
- **Stage 1, 4:4:0 is smoothed at any width.** The plan had said chroma is smoothed only where stored more than
  two samples wide. `jinit_upsampler` applies that test to 4:2:2 and 4:2:0 alone. `1x16-440.jpg` and
  `2x16-440.jpg` hold Stage 3 to it: `djpeg -nosmooth` changes 39 and 67 bytes of their output.
- **Stage 1, samples out of range.** libjpeg-turbo's C IDCT (`jpeg_idct_islow` in
  `src/jidctint.c`) looks its result up through `RANGE_MASK`, which clamps a sample only while it is within
  −512 to 511 before the level shift and wraps beyond; the vector IDCTs saturate. On this Mac (aarch64, NEON),
  a noise picture at quality 100 with every quantisation value overwritten decodes differently with
  `JSIMD_FORCENONE=1` from a value of 5 up (449 of 12,288 bytes, then more), with no warning. A model of the C
  arithmetic matched `djpeg` with the vector code off on every file tried, and every block the two paths
  differed on was outside the range. All 92 corpus files decode the same on both paths. `cjpeg -quality 1`
  without `-baseline` reached −527 and 513 on three of 150 synthetic two-level pictures, and `djpeg`'s two
  paths differ on those files; with 8-bit tables the widest of 4,500 files was 460. Decision 9 is the
  rule, and docs/architecture.md has its derivation.
- **Stage 1, the licence expression.** `Cargo.toml` says `Apache-2.0 AND IJG` (decision 10). cargo packages and
  dry-run publishes the crate with it, and `IJG` is in the SPDX list; a publish to crates.io is untested.
- **Stage 1, pre-merge review, re-run.** `18657cd..260969d`, thorough. `/code-review` at high found nothing it
  graded important. The reviewer (Sonnet, 3 min 18 s, 87,000 tokens) found no Critical finding, three Warnings
  and four Suggestions. Fixed since: the brief's and architecture's account of what `djpeg` does with each
  marker, the restart marker missing from that list, and a unit test that needed the corpus in the published
  crate. Left: the wording of the DAC and DNL refusals. The Layout line in `CLAUDE.md`, left by both runs, was
  corrected afterwards.
- **Stage 1, the memory figure is not public.** `Header::memory` is internal until kento's integration says
  whether a caller needs it.
- **Stage 1, checks run.** On `3614483`, macOS aarch64: `cargo build --release`, `cargo test` (31 passed),
  `cargo test --profile checked` (31 passed), `cargo test --target wasm32-wasip2 --profile checked` under
  Wasmtime 51.0.2 (31 passed), `cargo clippy --all-targets -- -D warnings` natively and for `wasm32-wasip2`,
  the same for `fuzz/`, and `cargo fmt --check`, all clean. The same commands were clean on `18657cd`, with 28
  tests, before the review. They were clean again on `30a0463`, with 31 tests, after the re-run's fixes and
  the two 4:4:0 files.
- **Stage 1, pre-merge review.** `a536103..18657cd`, thorough. `/code-review` at high found nothing it graded
  important. The reviewer (Sonnet, 6 min 25 s, 136,000 tokens) found no Critical finding, eight Warnings and
  eight Suggestions. Fixed in `3614483`: the memory of a sequential file in several scans, an undefined
  quantisation table, the TEM marker, `TooLarge`'s byte, the `# Errors` section, the rows' bound, the brief's
  list of refusals, and five of the Suggestions. Left: a sweep of every spectral field through `scan` and `Progress`, which the fuzz
  target covers in Stage 2.
- **Stage 0, the reference command.** The hashes are of `djpeg -rgb -ppm`, not `djpeg` with no options: `-rgb`
  makes a grey file's output three channels, which the decoder's output always is, and changes nothing else.
- **Stage 0, the edges.** What libjpeg-turbo's upsampling does at a picture's edges wasn't read in Stage 0. It
  is in `h2v1_fancy_upsample`, `h2v2_fancy_upsample` and `h1v2_fancy_upsample` in `src/jdsample.c`, with the
  rows of context `src/jdmainct.c` gives them. The corpus has odd-sized files in every layout, down to 1 × 1,
  which hold Stage 3 to it.
- **Stage 0, floats.** `clippy.toml` refuses the types `f32` and `f64` and `src/lib.rs` denies float arithmetic,
  in place of a list of float methods: the decoder has no use for a float at all.
- **Stage 0, checks run.** On the tree of the commit that adds the corpus, macOS aarch64: `cargo build --release`,
  `cargo test` (3 passed), `cargo test --profile checked` (3 passed), `cargo test --target wasm32-wasip2` under
  Wasmtime 51.0.2 (3 passed), `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check`, all clean.
  CI has not run: the repository has no remote.

## Corrections

- 2026-12-22 — retro: 1 escaped of 3 fixes since 484f20a
