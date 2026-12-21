# Architecture

kento-jpeg decodes a JPEG file to 8-bit RGB, and gives the same bytes for the same file on every platform. This
page describes how the code is laid out and how each step keeps its output the same. What the crate reads and
refuses, and why it exists, is in the [brief](brief.md). The rules every change must keep are under Invariants in
[`CLAUDE.md`](../CLAUDE.md). The reasons behind the larger choices are in the [design decisions](design/README.md).

Last updated 2026-12-21. **Nothing is built yet.** This page gives the design the [plan](plans/decoder.md) works
to, and each section says which stage fills it in. A section marked *to come* has nothing to describe until then.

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
| `lib.rs` | `Limits`, `Error`, `open` and `Jpeg` | 1 |
| `header.rs` | Markers and segments to a checked description of the picture | 1 |
| `bits.rs` | The entropy-coded bytes as bits | 2 |
| `huffman.rs` | Tables built from a DHT segment, and symbols decoded through them | 2 |
| `scan.rs` | A scan's coefficients into blocks, sequential (Stage 2) and progressive (Stage 4) | 2, 4 |
| `idct.rs` | A block of coefficients to 64 samples | 2 |
| `colour.rs` | Planes to RGB; CMYK and YCCK in Stage 3 | 2, 3 |
| `upsample.rs` | Chroma rows to full size | 3 |

Each module's function is pure: it takes its inputs and returns its result or an `Error`, and holds no state
between calls.

## Errors

*To come in Stage 1.* `Error` is an enum whose `Display` is the message a user reads: not a JPEG, not read and
why, too large, cut short, damaged and where, too much work. This section will list each variant, what raises it,
and its message.

## Limits, work and memory

*To come in Stage 1,* with the bounds derived there:

- what `open` checks from the header, and that nothing proportional to the picture is allocated before it;
- the scan limit, and why a progressive file's work isn't bounded by its length without one;
- the memory a picture needs as a function of its frame, for a baseline and for a progressive file;
- measured time and peak memory at the limits, by platform (Stage 5).

## How each step stays the same everywhere

All arithmetic is in integers, there are no threads, and no code path is chosen at run time, so each step has one
result. The steps that decide a pixel's value follow libjpeg-turbo's fixed-point arithmetic step for step, since
the reference pixels are its output:

- **The IDCT** (`idct`): the accurate integer transform, its constants and both rounding steps. *Detail to come in
  Stage 2.*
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
