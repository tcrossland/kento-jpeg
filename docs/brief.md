# Brief: a JPEG decoder for kento

2026-12-21. Status: done on 2026-12-22, when the last item under "Done when" was met. It was accepted on 2026-12-21,
with the plan's eight decisions settled the same day. The plan is
[plans/archive/decoder.md](plans/archive/decoder.md), and what was built is described in
[architecture.md](architecture.md).

## What it is

`kento-jpeg` is a Rust crate that decodes a JPEG file to 8-bit RGB. It is scalar, written in integers, has no
dependencies and no `unsafe`, and gives the same bytes on every platform. A file is either decoded to exactly the
reference pixels or refused with a reason; there is no best effort in between.

Its first user is kento, which traces scanned artwork to vector shapes and promises byte-identical output on macOS
aarch64, Linux aarch64 and x86_64, and Wasm.

## Why

kento writes every pixel operation itself except decoding, and JPEG decoding was where that exception cost most.
Until it took kento-jpeg up on 2026-12-21, kento decoded JPEG with zune-jpeg:

- **Someone else's release could move kento's output.** kento pinned zune-jpeg to one exact version, since a
  decoder's rounding decides pixels and, along the edge between two close inks, which ink wins. Two patch releases
  of zune-jpeg differ on 4–46% of pixels where chroma is stored at half resolution (measured 2026-12-21 on 18
  files). Every move of the pin changed every trace of a JPEG.
- **The exact pin reached kento's users.** A project that needed a newer release of the same decoder couldn't add
  kento as a library.
- **The decoder was the largest body of code kento didn't control.** The release it pinned is about 25,900 lines,
  with vector paths chosen at run time by CPU feature, which CI covers only as far as its runners' CPUs go. kento
  needed perhaps a twentieth of that.
- **Scalar costs little.** With zune-jpeg's vector code off, decoding took 3–15% longer on Apple silicon (x86_64
  not measured), and kento's Wasm build had no vector path in the decoder.

## The reference

The pixels are libjpeg-turbo's: what `djpeg` 3.2.2 writes with no options, which is the accurate integer IDCT
(`JDCT_ISLOW`), smooth ("fancy") chroma upsampling and its fixed-point YCbCr conversion. That is the output most
other software gives for the same file, so a trace made from kento's pixels can be compared with a picture made
elsewhere, and there is a second implementation to test against that isn't this one.

- The reference is fixed as committed hashes of `djpeg`'s output for each file in the test corpus, not as a
  library linked into the tests. A newer libjpeg-turbo doesn't move it.
- zune-jpeg 0.5.17 gave libjpeg-turbo 3.2.2's pixels on all 18 files measured on 2026-12-21. It serves as a second
  oracle, in tests and under the fuzzer, as a dev-dependency only.
- **CMYK has no libjpeg-turbo reference**, since libjpeg-turbo gives CMYK and stops there. kento read Adobe CMYK
  and YCCK files before, so the decoder reads them too, with zune-jpeg 0.5.17's arithmetic: the three colour
  channels converted and inverted, then each multiplied by K and divided by 255, rounded.

## What it reads

| Read | Refused |
| --- | --- |
| Baseline and extended sequential Huffman (SOF0, SOF1), 8-bit | 12-bit and 16-bit samples |
| Progressive Huffman (SOF2), every coefficient finished | Arithmetic coding, lossless, hierarchical |
| Grey; YCbCr; RGB stored as RGB; Adobe CMYK and YCCK | Other component counts or colour markers |
| A four-channel file with K stored as luma is | One with K stored at a lower resolution |
| Chroma at 4:4:4, 4:2:2, 4:2:0 and 4:4:0 | Any other sampling layout (4:1:1 among them) |
| Restart markers, in order | A restart marker out of order or missing |
| Interleaved and non-interleaved scans | A file cut short, or with bytes after its end-of-image marker |
| Blocks whose samples stay in range | A block whose samples leave the range libjpeg-turbo's decoders agree in |

Pixels are given as stored: no colour profile and no EXIF orientation is applied, as kento did before.

A progressive file whose scans leave a coefficient unfinished is refused. libjpeg-turbo smooths such a file's
blocks from their neighbours; matching that would add a second reconstruction path for files that are, in
effect, cut short.

A block whose samples leave the range in which libjpeg-turbo's own decoders agree is refused. Its C inverse
DCT and its vector ones give different pixels once a sample, before the level shift, is outside −512 to 511, or
a dequantised coefficient or first-pass result is past ±16,383, so past that there are no reference pixels.
Files from an ordinary encoder stay inside; `cjpeg` at quality 1 with 16-bit tables can leave it on synthetic
two-level noise.

Some files libjpeg-turbo decodes are refused too, since a file that breaks the format's rules is damaged. It
warns on bytes between segments and on a sequential file's scan whose header doesn't say it codes every
coefficient whole. It skips, without a word, a TEM marker or a restart marker before the first scan, and a
segment of arithmetic-coding conditioning in a Huffman file.

The same holds inside a scan and after it. Refused here, and decoded by libjpeg-turbo with a warning or in
silence: data that ends before the scan's last block or goes on after it, a code its Huffman table doesn't have
or that means nothing in that kind of scan, coefficients past the last the scan codes, a run of empty blocks
past the end of a scan or restart interval, a restart marker missing or out of order, a restart marker after a
scan's last block, a DNL segment after a scan, a scan whose Huffman table the file never defines, and a file
that ends before every channel has its scan. So is a coefficient past 16 bits.

## Requirements

**Reproducible.**

- Integer arithmetic only, no floats, no `unsafe`, no threads, no run-time choice of code path.
- One result per file on macOS aarch64, Linux aarch64, Linux x86_64 and `wasm32-wasip2`, checked in CI against
  the committed hashes.
- No dependencies outside `std`, so nothing else's release can change a pixel.

**Reliable.** The file is untrusted.

- Any bytes are decoded or refused with an error. No panic, no overflow, no out-of-bounds index;
  `forbid(unsafe_code)` and overflow checks on in the test and fuzz builds.
- The caller gives the limits (most pixels a side, most pixels in all), and the size is checked from the header
  before anything proportional to it is allocated. The caller can read the size itself before decoding, so it can
  refuse in its own words.
- Work is bounded by a count that is the same on every platform. Scans are limited to 100 (the limit
  zune-jpeg uses), because without a limit a progressive file's work is not bounded by its length: a scan of a
  150-megapixel picture can be about 150 bytes long and still visit every block.
- Memory is a stated function of the header. A baseline file with all its channels in one scan is decoded a row
  of blocks at a time. A progressive file must hold its coefficients, two bytes a sample: 900 MB for 150
  megapixels at 4:4:4, beside the 450 MB of output. A sequential file that spreads its channels over several
  scans holds its samples, a byte each. The caller's one pixel limit covers every kind: kento took as much for
  a progressive file before.
- Every refusal says what was wrong in plain words, and where in the file.

**Performant.**

- The target is a decode time within 1.2× of zune-jpeg 0.5.17 with its vector code off, on the same machine, for
  baseline and progressive files, on aarch64 and x86_64. The figure is a judgement, not a measurement. On x86_64 it is
  for a build at `x86-64-v2`, whose SSE4.1 has the multiply the inverse DCT needs: at Rust's default `x86-64`, SSE2
  alone, sequential files took up to 1.41 times as long when the user accepted the shortfall on 2026-12-21; timed again
  on 2026-12-22, up to 1.24. Decoding is 3–16% of a kento trace, as the plan measured, which says how much the target
  matters.
- The means are the scalar ones: a 64-bit bit buffer refilled in bulk, table-driven Huffman decoding that takes
  most symbols in one lookup, an IDCT that transforms only the corner of a block that holds coefficients, and
  upsampling and colour conversion a row at a time into the output.
- A shortcut is allowed only where it is exact. Speed never buys a different pixel.

## Out of scope

Encoding. Hand-written vector code. Scaled decoding. Output other than 8-bit RGB. Recovering pixels from a damaged
file. Reading a file a piece at a time. PNG, which kento goes on reading with the decoder it had.

## Licence

The crate's licence expression is `Apache-2.0 AND IJG`: its own code is Apache-2.0, as kento is, and what
follows libjpeg-turbo's is under the IJG licence too. Decoding to libjpeg-turbo's exact pixels means repeating
its fixed-point arithmetic (the IDCT's constants and rounding, the upsampling filters, the colour tables). Those
parts are translated from libjpeg-turbo's source, each named in `NOTICE` with its copyright holders, and the
rest is written from the JPEG standard (ITU-T T.81). The crate carries the notice the IJG licence asks of
software based on the IJG's: its `README.ijg`, unaltered, in `licences/`, and the sentence "This software is
based in part on the work of the Independent JPEG Group" in `NOTICE` and the README. Both of libjpeg-turbo's
licences, the IJG licence and a 3-clause BSD licence, are permissive (read from libjpeg-turbo 3.2.2's
`LICENSE.md` and `README.ijg` on 2026-12-21).

## What it costs

- A parser of untrusted files to write, limit and fuzz. Progressive scans are the hard part.
- Rare files kento read before are refused: 4:1:1 chroma, arithmetic coding, progressive files left unfinished.
- Every kento trace of a JPEG changed once, when kento took the decoder up, since the decoder kento had pinned
  didn't give the reference pixels. kento's stage hashes and expected traces were made again then; a caller's
  committed traces are made again when it moves to a kento release that has the decoder.
- The code itself. The estimate was 1,500 to 2,500 lines with tests apart, and `src/` came to about 2,600.

## Done when

- Every file in the corpus decodes to its committed `djpeg` hash on all four platforms.
- The fuzz targets have run for an agreed time with no panic and no disagreement with the second oracle.
- The speed target is met, or the measured shortfall is recorded and accepted.
- kento decodes JPEG through `kento-jpeg`, its own decoding tests pass unchanged in meaning, and zune-jpeg is no
  longer one of its dependencies.
