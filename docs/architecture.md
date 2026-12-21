# Architecture

kento-jpeg decodes a JPEG file to 8-bit RGB, and gives the same bytes for the same file on every platform. This
page describes how the code is laid out and how each step keeps its output the same. What the crate reads and
refuses, and why it exists, is in the [brief](brief.md). The rules every change must keep are under Invariants in
[`CLAUDE.md`](../CLAUDE.md). The reasons behind the larger choices are in the [design decisions](design/README.md).

Last updated 2026-12-21, with the headers read and checked (`open`) and decoding not yet built. This page gives
the design the [plan](plans/decoder.md) works to, and each section says which stage fills it in. A section marked
*to come* has nothing to describe until then.

## From file to pixels

```text
file bytes
   │  header     markers and segments → frame, tables, scans, colour      (checked against Limits)
   ▼
 Jpeg            the size is known; nothing proportional to it allocated
   │  bits       entropy-coded bytes → bits, stuffing removed, restart markers found
   │  huffman    bits → symbols
   │  scan       symbols → blocks of coefficients
   │  idct       a block of coefficients → 64 samples
   │  upsample   chroma rows → full size
   │  colour     planes → RGB
   ▼
width × height × 3 bytes of RGB, rows from the top
```

A baseline file goes through a row of blocks at a time: each row's coefficients are decoded, transformed,
upsampled and converted before the next is read, and only the rows of samples the upsampling filter needs are
kept. A progressive file's scans each refine the same coefficients, so all of them are held until the last scan,
then transformed and converted as a baseline file's rows are.

## Entry points

```rust
pub struct Limits { pub most_side: u32, pub most_pixels: u64 }

pub fn open(file: &[u8], limits: Limits) -> Result<Jpeg<'_>, Error>;

impl Jpeg<'_> {
    pub fn width(&self) -> u32;
    pub fn height(&self) -> u32;
    pub fn decode(self) -> Result<Vec<u8>, Error>;
}
```

`open` reads the headers up to the first scan and refuses a picture over the caller's limits. `decode` does the
rest. A caller that wants to refuse a size in its own words reads `width` and `height` between the two.

## Modules

| Module | What it does | Stage |
| --- | --- | --- |
| `lib.rs` | `Limits`, `open` and `Jpeg` | 1 |
| `error.rs` | `Error` and its messages | 1 |
| `header.rs` | Markers and segments to a checked description of the picture: frame, tables, colour, each scan's header, and how far the scans have taken each coefficient | 1 |
| `bits.rs` | The entropy-coded bytes as bits | 2 |
| `huffman.rs` | Tables built from a DHT segment, and symbols decoded through them | 2 |
| `scan.rs` | A scan's coefficients into blocks, sequential (Stage 2) and progressive (Stage 4) | 2, 4 |
| `idct.rs` | A block of coefficients to 64 samples | 2 |
| `colour.rs` | Planes to RGB; CMYK and YCCK in Stage 3 | 2, 3 |
| `upsample.rs` | Chroma rows to full size | 3 |

Each module's function is pure: it takes its inputs and returns its result or an `Error`, and holds no state
between calls.

## Errors

`Error` is an enum, and its `Display` is the message a person reads: what was wrong, and the byte of the file it
was found at. Every refusal is one of these, never a panic.

| Variant | When | Message |
| --- | --- | --- |
| `NotJpeg` | The file doesn't start with a start-of-image marker | `it is not a JPEG: …` |
| `NotRead { why, at }` | A JPEG of a kind the brief leaves out: lossless, hierarchical, arithmetic-coded, not 8-bit, another chroma layout, a fourth channel stored small, colour its markers don't settle | `<why>, which is not read (byte <at>)` |
| `TooLarge { width, height, at }` | The picture is over the caller's `Limits` | `it is W × H, over the limits it was opened with (byte <at>)` |
| `CutShort { why, at }` | The file ends inside a segment, or its last two bytes aren't an end-of-image marker | `it is cut short: …`, or `it stops early or has bytes after its end: …` |
| `Damaged { why, at }` | The file breaks the format's rules | `it is damaged: <why> (byte <at>)` |
| `TooMuchWork { why, at }` | The file has more than `MOST_SCANS` scans | `it would take too much work: <why> (byte <at>)` |

`at` is the offset of the marker of the segment at fault, or the file's length where the file's end is the fault.
`NotJpeg` has none: its fault is the file's first bytes.
`tests/refused/expected.txt` holds the whole message for each file there.

The header reader refuses some files libjpeg-turbo 3.2.2 decodes. Where libjpeg-turbo warns: bytes between
segments (`next_marker` in its `src/jdmarker.c`), a sequential scan whose header doesn't say coefficients 0 to
63 whole (`start_pass_huff_decoder` in `src/jdhuff.c`), and scans out of order. Where it says nothing: a TEM
marker or a restart marker before the first scan, which `read_markers` in `src/jdmarker.c` skips, and a DAC
segment in a Huffman file, which it reads and never uses. `djpeg` decodes a file with a TEM marker before its
frame header, or with other spectral fields in a sequential scan's header, to the pixels of the file without
them. A marker the format keeps unused is refused by both. Where libjpeg-turbo decides silently, the reader
decides the same: three channels with neither a JFIF nor an Adobe marker are RGB if their ids are `R`, `G`, `B`
and YCbCr otherwise, and a JFIF marker wins over an Adobe one.

## Limits, work and memory

**Size.** `open` walks the segments from the start of the file. When it reaches the frame header it checks the
width and height against the caller's `Limits` (each side, and their product) and returns `TooLarge` before it
reads anything after. Reading the headers allocates the tables and nothing else: at most four quantisation
tables of 64 values and eight Huffman tables of up to 256 symbols, a few kilobytes whatever the file says.

**Work.** The header walk visits each byte before the first scan at most once. Decoding is bounded by the
picture's blocks times its scans, so scans are limited to `MOST_SCANS`, 100. Without a limit a progressive file's
work is not bounded by its length: a scan may code a run of 32,767 empty blocks in a few bits, so a scan of a
150-megapixel picture can be about 150 bytes and still visit all 2.3 million of a channel's blocks. The order of
scans bounds it further. `Progress` holds, for each coefficient of each channel, the bit it has been coded down
to, and refuses a scan that codes a coefficient twice, refines one that isn't at the bit it refines from, or
codes a channel's AC coefficients before its DC. A sequential file's scans are held to the same record, so each
channel is coded once.

**Memory.** `Header::memory` gives the most bytes decoding holds beside the file, from the frame and the first
byte of the first scan's header, which says how many channels that scan holds:

- the pixels: 3 bytes each;
- every coefficient, for a file that can't be turned to pixels until its last scan is read: 2 bytes each, 128 a
  block, for each channel's blocks padded out to whole units of the picture. That is 2 bytes a pixel for each
  full-size channel and half a byte for each chroma channel at 4:2:0. A progressive file is one such. So is a
  sequential file whose first scan holds fewer channels than the frame: each channel of a sequential file is in
  one scan, so the first scan holds them all or there are more scans to wait for;
- the rows of samples held while a row of blocks is upsampled: for each channel, 8 rows a block down plus two
  rows of context, each as wide as the channel's blocks. With one channel a row of blocks is one block tall;
  with several it is as many as the channel's vertical factor, 4 at most. At the widest picture a JPEG can
  hold, four channels with factors of 4, this is 4 × 34 × 65,536 bytes, under 9 MB. Stage 3 holds the
  upsampling to it.

So a sequential file with its channels in one scan takes 3 bytes a pixel, and a progressive one, or a sequential
one in several scans, 5 (grey), 6 (4:2:0), 7 (4:2:2 and 4:4:0), 9 (4:4:4) or 11 (four full channels). At kento's
150-megapixel limit the worst are 1.35 GB for 4:4:4 and 1.65 GB for four full channels; at the largest size the
format allows, 65,535 a side, 47 GB, which is what `Limits` is for. zune-jpeg holds the same two bytes a coefficient: measured on 2026-12-21, a 55.6-megapixel progressive
4:4:4 file peaked at 496 MB against 501 MB by this formula, and a 125.8-megapixel 4:2:0 one at 744 MB against
754 MB.

*To come:* measured time and peak memory at the limits, by platform (Stage 5).

## How each step stays the same everywhere

All arithmetic is in integers, there are no threads, and no code path is chosen at run time, so each step has one
result. The steps that decide a pixel's value follow libjpeg-turbo's fixed-point arithmetic step for step, since
the reference pixels are its output:

- **The IDCT** (`idct`): the accurate integer transform, its constants and both rounding steps. *Detail to come in
  Stage 2.* A block is refused, as damaged, if any of three values computed exactly leaves its range: a
  dequantised coefficient or a first-pass result past ±16,383, or a sample before the level shift outside −512
  to 511. Past the last, libjpeg-turbo has no one answer: `jpeg_idct_islow` in its `src/jidctint.c` looks the
  sample up through `RANGE_MASK`, 1023, in the table `prepare_range_limit_table` in `src/jdmaster.c` builds,
  which clamps inside that range and wraps outside it, and its vector IDCTs saturate. The first two keep the
  vector IDCTs exact: they hold both values in 16 bits and add two at a time, so 16,383 is the most that adds
  without loss, and with it every intermediate fits 32 bits (1.70 × 10⁹ at most). Measured on aarch64 on
  2026-12-21: a model of the C arithmetic matched `djpeg` with `JSIMD_FORCENONE=1` on every file tried, and
  every block the two paths differed on was outside these bounds. The SSE2 and NEON IDCTs were read; the AVX2,
  MMX, MMI, AltiVec and RVV ones were not. Files `cjpeg` made from adversarial pictures at every quality
  reached 1,649, 10,280 and, with 8-bit tables, 460; at quality 1 with 16-bit tables, −527 and 513.
- **Upsampling** (`upsample`): the smooth filters for 4:2:2, 4:2:0 and 4:4:0, their rounding and their rule at a
  picture's edges. *Detail to come in Stage 3.*
- **Colour** (`colour`): YCbCr to RGB in fixed point; CMYK and YCCK by zune-jpeg 0.5.17's arithmetic, which
  libjpeg-turbo has no equivalent of. *Detail to come in Stages 2 and 3.*

A shortcut, such as the IDCT's for a column with no AC coefficients, is used only where it gives the full
computation's result exactly.

## Tests and CI

*Filled in as each stage adds its tests.*

- **The corpus** (`tests/corpus/`): a file for each thing read, with the hash of `djpeg` 3.2.2's output for each
  in `expected.sha256`. (Stage 0)
- **The refusals** (`tests/refused/`): a file for each thing refused and each limit, with the message it must
  give. (Stage 1 on)
- **The second oracle:** zune-jpeg 0.5.17 with its vector code off, a dev-dependency, must decode every corpus
  file to the same pixels. (Stage 0)
- **Fuzzing** (`fuzz/`): `open_decode`, any bytes decoded or refused with no panic (Stage 1); `agree`, whatever
  kento-jpeg accepts the second oracle accepts and decodes alike (Stage 5).
- **CI:** build, test, clippy and fmt on macOS aarch64, Linux aarch64, Linux x86_64 and `wasm32-wasip2` under
  Wasmtime, with overflow checks on. (Stage 0)
