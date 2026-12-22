# Architecture

kento-jpeg decodes a JPEG file to 8-bit RGB, and gives the same bytes for the same file on every platform. This
page describes how the code is laid out and how each step keeps its output the same. What the crate reads and
refuses, and why it exists, is in the [brief](brief.md). The rules every change must keep are under Invariants in
[`CLAUDE.md`](../CLAUDE.md).

Last updated 2026-12-22. The order it was built in, with the measurements behind its choices, is in the
[plan](plans/archive/decoder.md).

## From file to pixels

```text
file bytes
   │  header     markers and segments → frame, tables, scans, colour      (checked against Limits)
   ▼
 Jpeg            the size is known; nothing proportional to it allocated
   │  bits       entropy-coded bytes → bits, stuffing removed, restart markers found
   │  huffman    bits → symbols
   │  scan       symbols → blocks of dequantised coefficients, and the corner each fills
   │  idct       a block of coefficients → 64 samples, written into the plane
   │  upsample   chroma rows → full size
   │  colour     planes → RGB
   ▼
width × height × 3 bytes of RGB, rows from the top
```

A baseline file goes through a row of blocks at a time: each row's coefficients are decoded, transformed,
upsampled and converted before the next is read, and only the rows of samples the upsampling filter needs are
kept. A progressive file's scans each refine the same coefficients, so all of them are held until the last scan,
then transformed and converted as a baseline file's rows are. A sequential file that spreads its channels over
several scans is between the two: each scan's blocks are transformed as they are read, and the samples held
until the last scan.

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

| Module | What it does |
| --- | --- |
| `lib.rs` | `Limits`, `open` and `Jpeg` |
| `decode.rs` | The scans and the segments between them, in order, to pixels |
| `error.rs` | `Error` and its messages |
| `header.rs` | Markers and segments to a checked description of the picture: frame, tables, colour, each scan's header, and how far the scans have taken each coefficient |
| `bits.rs` | The entropy-coded bytes as bits |
| `huffman.rs` | Tables built from a DHT segment, and symbols decoded through them |
| `scan.rs` | A scan's coefficients into blocks, sequential and progressive; a sequential block is dequantised as it is read, and the corner it fills noted |
| `idct.rs` | A block of dequantised coefficients to 64 samples, written into the plane a row at a time |
| `colour.rs` | Planes to RGB |
| `upsample.rs` | Chroma rows to full size |

Each module's function is pure: it takes its inputs and returns its result or an `Error`, and holds no state
between calls, but for three things passed along and changed. `Bits`, the place in a scan's data, lives in the loops
of `scan::sequential` and `scan::progressive`. The coefficients of a progressive file live in `decode`, and
`scan::progressive` adds each scan to them in place. `scan::sequential` keeps one block of coefficients that
`block` fills and the loop sets back to 0 once the block is transformed.

**Bits.** `Bits` keeps up to 64 bits of the data, and `fill` tops it up 4 to 7 bytes at a time where the next 8
hold no 0xFF, else a byte at a time with the stuffed zeros dropped. A marker stops it. Bits past the end read as
zeros when looked at and are an error when taken, so no zero is ever decoded as data.

**Huffman codes.** A code of up to 9 bits is found in one lookup, and a longer one by comparing 16 bits with the
end of each length's codes. A second lookup for AC codes gives the run, the size and the value at once where all
of them fit in 9 bits.

## Errors

`Error` is an enum, and its `Display` is the message a person reads: what was wrong, and the byte of the file it
was found at. Every refusal is one of these, never a panic.

| Variant | When | Message |
| --- | --- | --- |
| `NotJpeg` | The file doesn't start with a start-of-image marker | `it is not a JPEG: …` |
| `NotRead { why, at }` | A JPEG of a kind the brief leaves out: lossless, hierarchical, arithmetic-coded, not 8-bit, another chroma layout, a fourth channel stored small, colour its markers don't settle | `<why>, which is not read (byte <at>)` |
| `TooLarge { width, height, at }` | The picture is over the caller's `Limits` | `it is W × H, over the limits it was opened with (byte <at>)` |
| `CutShort { why, at }` | The file ends inside a segment or before its scans have coded everything, its last two bytes aren't an end-of-image marker, or there are bytes after that marker | `it is cut short: …`, `it stops early or has bytes after its end: …` or `it has bytes after its end-of-image marker` |
| `Damaged { why, at }` | The file breaks the format's rules, or a block leaves the range that has reference pixels | `it is damaged: <why> (byte <at>)` |
| `TooMuchWork { why, at }` | The file has more than `MOST_SCANS` scans, or decoding it takes more memory than there is | `it would take too much work: <why> (byte <at>)` |

`at` is the offset of the marker of the segment at fault, or the file's length where the file's end is the
fault. In a scan's data it is the byte holding the next unread bit, which is the code itself for bits that match
no code, and after the code for one that means nothing or runs past the last coefficient its scan codes. Where
the data ends too soon it is the end of the data, and where a block is out of range the start of the block. A
progressive file's blocks are only checked for that once every scan is read, so it is the marker of the last
scan of the block's channel. `NotJpeg` has none: its fault is the file's first bytes.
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

Decoding is stricter too, and the [brief](brief.md) lists where. `djpeg` 3.2.2 was run on a file of most kinds.
It warns where data ends early, where a code isn't in its table, and on a restart marker missing or out of
order. It says nothing of coefficients past the 64th, which `decode_mcu_slow` in `src/jdhuff.c` stores at the
64th, of an AC symbol that means nothing, which it takes as the end of the block, of a byte after the last
block, of a restart marker or DNL segment after a scan, or of a channel that has no scan. A DC table with a
symbol past 15, a second scan of a channel and a second frame header are refused by both.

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
  full-size channel and half a byte for each chroma channel at 4:2:0. A progressive file is the one such;
- every sample, a byte each, for a sequential file whose first scan holds fewer channels than the frame: each of
  its channels is in one scan, so the first holds them all or there are more to wait for;
- the rows of samples held while a row of blocks is upsampled: for each channel, 8 rows a block down plus two
  rows of context, each as wide as the channel's blocks, and a row of each half-size
  chroma channel at the picture's width. With one channel a row of blocks is one block tall;
  with several it is as many as the channel's vertical factor, 4 at most. At the widest picture a JPEG can
  hold, four channels with factors of 4, this is 4 × 34 × 65,536 bytes, under 9 MB.

`decode` refuses a file whose figure is past what the machine can address, before it reads the first scan, and
one there is no memory for when it asks for it. On a 32-bit machine such as Wasm the first is 2 GB.

So a sequential file with its channels in one scan takes 3 bytes a pixel, and a progressive one 5 (grey), 6
(4:2:0), 7 (4:2:2 and 4:4:0), 9 (4:4:4) or 11 (four full channels). A sequential one in several scans takes 4.5
(4:2:0), 5, 6 or 7. At kento's 150-megapixel limit the worst are 1.35 GB for 4:4:4 and 1.65 GB for four full
channels; at the largest size the format allows, 65,535 a side, 47 GB, which is what `Limits` is for. zune-jpeg
holds the same two bytes a coefficient: measured on 2026-12-21, a 55.6-megapixel progressive 4:4:4 file peaked
at 496 MB against 501 MB by this formula, and a 125.8-megapixel 4:2:0 one at 744 MB against 754 MB.

**Measured**, on 2026-12-21, on an Apple M2 with 24 GB, for a picture of 150 megapixels (12,000 × 12,500).
`examples/worst_case.rs` makes the first file and times any other; the rest are a picture tiled and encoded by
`cjpeg` 3.2.2. The peak is what `/usr/bin/time -l` gives for the process, the file included.

| File | Its size, MB | Time, s | Peak memory, GB |
| --- | --- | --- | --- |
| Progressive 4:4:4, every coefficient 0, 100 scans | 0.9 | 4.1 | 1.36 |
| Progressive 4:4:4, quality 100, 10 scans | 80.7 | 2.3 | 1.43 |
| Progressive 4:4:4, quality 85, 10 scans | 20.7 | 1.5 | 1.37 |
| Progressive 4:2:0, quality 85, 10 scans | 16.7 | 0.9 | 0.92 |
| Sequential 4:4:4, quality 85 | 21.5 | 0.8 | 0.47 |
| Sequential 4:2:0, quality 85 | 17.3 | 0.5 | 0.47 |

The first is what the scan limit is for: a file under a megabyte, whose scans of later bits each look at every
coefficient of a channel for one that isn't 0. The time goes up with the scans, so at 100 a small file can cost
about three times what an ordinary progressive one of its size in pixels does. The other platforms are not measured.

## How each step stays the same everywhere

All arithmetic is in integers, there are no threads, and no code path is chosen at run time, so each step has one
result. The steps that decide a pixel's value follow libjpeg-turbo's fixed-point arithmetic step for step, since
the reference pixels are its output:

- **The IDCT** (`idct`): libjpeg-turbo's `jpeg_idct_islow`, step for step: the columns and then the rows, with
  constants of 13 fractional bits, 2 kept between the passes, and halves rounded up after each. The first pass
  does the columns together, in loops a compiler can turn into vector code, and the second the rows one at a
  time; the arithmetic is in integers, so the result is the same however it is compiled. `scan` multiplies each
  coefficient by its quantisation step as it decodes it and notes the last row and column it filled, and `idct`
  transforms only that corner of the block, in one of six sizes from 1 × 1 to 8 × 8: the rest is 0, and a sum
  or product of 0 adds nothing. A block is refused, as damaged, if any of three values computed exactly leaves its
  range: a dequantised coefficient or a first-pass result past ±16,383, or a sample before the level shift outside
  −512 to 511. Past the last, libjpeg-turbo has no one answer: `jpeg_idct_islow` in its `src/jidctint.c` looks the
  sample up through `RANGE_MASK`, 1023, in the table `prepare_range_limit_table` in `src/jdmaster.c` builds, which
  clamps inside that range and wraps outside it, and its vector IDCTs saturate. The first two keep the vector IDCTs
  exact: they hold both values in 16 bits and add two at a time, so 16,383 is the most that adds without loss, and
  with it every intermediate fits 32 bits (1.70 × 10⁹ at most). Measured on aarch64 on 2026-12-21: a model of the C
  arithmetic matched `djpeg` with `JSIMD_FORCENONE=1` on every file tried, and every block the two paths differed on
  was outside these bounds. The SSE2 and NEON IDCTs were read; the AVX2, MMX, MMI, AltiVec and RVV ones were not.
  Files `cjpeg` made from adversarial pictures at every quality reached 1,649, 10,280 and, with 8-bit tables, 460; at
  quality 1 with 16-bit tables, −527 and 513. The bound on a coefficient never decides alone, since one near it takes
  the first pass past its own: it is there to keep the sums in 32 bits. A block wholly off the picture's edge, which
  only pads out a unit, is read and not transformed, so its range isn't checked; `decompress_onepass` in
  libjpeg-turbo's `src/jdcoefct.c` skips it too.
  Each value is checked where it is made, with no loop of its own: a coefficient where it is dequantised, by `scan` as
  it decodes a sequential block, or for a finished progressive one by `idct::stored` as it copies the corner for the
  transform, and a first-pass result or a sample as the pass writes it. In plain Wasm, which has no vector code,
  separate loops cost about a tenth of a sequential file's decode time.
- **Dequantising** (`scan`): with the table in force at the channel's first scan, as `latch_quant_tables` in
  libjpeg-turbo's `src/jdinput.c` keeps it. A sequential file codes a channel in one scan, so that is the table
  in force when the scan is read.
- **Progressive scans** (`scan::progressive`): each scan adds to coefficients held for the whole picture, in one of
  four ways, as `src/jdphuff.c` in libjpeg-turbo does: DC values first, one more bit of them, a band of AC values
  first, and one more bit of that. First values are stored shifted up to the bit the scan stops at. A later bit of a
  DC value is or-ed in, as two's complement; one of an AC value takes it further from 0. In a scan of later bits a
  code's run counts only coefficients still 0, and each one that isn't has its own bit in the data as it is passed.
  Codes can also say that a run of up to 32,767 blocks have nothing new. `header::Progress` lets no scan give a first
  value twice or skip a bit, so none of this depends on what a scan finds in its way.
- **The table a progressive channel is dequantised with** is the one in force at its first scan, whichever tables
  come later. `decode` keeps it, and `scan::finished` turns the blocks to rows once every coefficient is whole.
- **Upsampling** (`upsample`): libjpeg-turbo's smooth filters, from its `src/jdsample.c`. In each halved direction a
  pixel is three parts the sample over it and one part the next nearest, so in quarters for 4:2:2 and 4:4:0 and in
  sixteenths, rounded once, for 4:2:0. A half rounds up for one pixel of each pair and down for the other:
  - 4:2:2: up on the right side of a sample, down on its left;
  - 4:4:0: up below a sample's middle, down above it;
  - 4:2:0: down on the right side of a sample, up on its left.

  At a picture's edge the next nearest sample is the edge one itself. The edge is the last sample the picture
  covers, its side halved and rounded up, not the end of the block, whose other samples are never used. Where chroma
  is one or two samples wide, 4:2:2 and 4:2:0 repeat each sample in both directions, as `jinit_upsampler` decides;
  4:4:0 is smoothed at any width. The filters run on whichever channels are half size, RGB's green and blue and
  CMYK's magenta and yellow among them.
- **Rows that wait** (`scan`, `decode`): where chroma is half the height, the last two rows of luma in a row of units
  need the chroma row below, so they wait for the next one. `scan` keeps the last two rows of every channel for
  that, which is all the filters look back on.
- **Colour** (`colour`): YCbCr to RGB in fixed point, with libjpeg-turbo's four constants of 16 fractional bits,
  halves rounded up, and one rounding for green's two terms together. Grey is written three times and RGB
  copied. CMYK and YCCK follow zune-jpeg 0.5.17, since libjpeg-turbo gives no RGB for them. Adobe stores the
  inks inverted, so a CMYK pixel is each of its three colours times K over 255, rounded to the nearest. YCCK's
  first three channels go through the YCbCr conversion and are inverted, then multiplied by K the same way.

A shortcut is used only where it gives the full computation's result exactly. The IDCT's corners are such: a unit
test holds each to the whole transform, refusals included. libjpeg-turbo's shortcut for a column with no AC
coefficients is the same idea, a column at a time.

## Tests and CI

- **The corpus** (`tests/corpus/`): a file for each thing read, with the hash of `djpeg` 3.2.2's output for each
  in `expected.sha256`, or, for the three CMYK and YCCK files, of zune-jpeg 0.5.17's pixels in
  `expected-four.sha256`. Every file must decode to its hash. `expect.sh` hashes each of the others with `djpeg`'s
  vector code and without it, and fails if the two differ.
- **Chosen blocks:** `tests/support/writer.rs` writes a file from its coefficients. `examples/make_blocks.rs`
  makes with it the corpus's and the refusals' files at each bound of the IDCT, and `tests/decode.rs` files that
  break one rule each.
- **The refusals** (`tests/refused/`): a file for each thing refused and each limit, with the message it must
  give.
- **The second oracle:** zune-jpeg 0.5.17 with its vector code off, a dev-dependency, must decode every corpus
  file to the same pixels. It refuses the two where luma is four blocks tall in a unit, so `ORACLE_DIFFERS` in
  `tests/corpus.rs` lists them.
- **Fuzzing** (`fuzz/`): `open_decode`, any bytes decoded or refused with no panic; `agree`, any
  bytes that kento-jpeg decodes, zune-jpeg in its strict mode accepts and decodes alike; and `agree_made`, the bytes
  made into a valid file by `fuzz/src/made.rs`, which must decode, as zune-jpeg decodes it and as the same
  coefficients stored in the plainest way do. A block refused as out of range is no disagreement. Four kinds of file
  are left out, since zune-jpeg 0.5.17 is wrong there and `djpeg` is not: luma four blocks tall in a unit; a scan of
  several channels' later DC bits that names a DC table never defined, which such a scan doesn't use; an Adobe segment
  that settles nothing, with an unknown colour transform or none; and a DC table with a symbol past 15 that no scan
  uses. `fuzz/`'s own test runs 3,000 made files without a fuzzer.
- **CI:** build, test, clippy and fmt on macOS aarch64, Linux aarch64, Linux x86_64 and `wasm32-wasip2` under
  Wasmtime, with overflow checks on; the Wasm tests run with `simd128` off and on. macOS runs on pushes to `main` and
  on runs started by hand, not on pull requests. A second workflow runs each fuzz target for an hour twice a week. A
  third, started by hand, times `examples/time.rs` against zune-jpeg on an x86_64 runner; it holds no time to a
  target, and fails if the two decoders' pixels differ.
