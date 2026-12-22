---
name: project-stage-results
description: Parity loops worth repeating on a kento-jpeg decoder change, with the sizes that ran clean, and where faults are likely; dated 2026-12-21
metadata:
  type: project
---

Dated 2026-12-21, from the reviews of the decoder plan's Stages 2 to 6, all finished. Re-check against current code
before use. The harnesses are in [[reference-probing-tools]].

**Parity loops, each clean at the size given**

- Mutated sequential corpus files against `djpeg`: 14,102 in Stage 2, 3,877 in Stage 3.
- `cjpeg` files against `djpeg`: 832, of 13 sizes and 11 samplings (1x4 and 4x4 luma, RGB and restarts among them).
- `cjpeg -progressive -scans` with random valid scripts: 1,240 files of 1 to 70 px, in grey, YCbCr and RGB, with
  restarts, quality 1 to 100 and six samplings. Of 30,000 mutated progressive files, 1,500 decoded, all equal.
- `jpegtran -progressive` of the four-channel corpus files, which `djpeg` can't check, against the sequential originals.
- Old against new, for a speed change: 618,000 mutated corpus files with the same pixels and the same `Error` text.
  Patch some DQT entries to 0xFF, or `Coefficient` refusals hardly fire.
- `agree_made` 990,000 inputs in 7 minutes on 4 workers, from long random seeds; `agree` 2.4 million in 3.

**Where to look next time**

- A new decoding path: the `.expect` calls reached from file data (`quants.expect` rests on `Progress::finished`
  forcing a DC scan for each channel), and what `libjpeg` tolerates and the new code refuses. The brief's Refused
  paragraph must list each.
- `idct::samples` refuses no coefficient itself: a new caller must check `in_range` first.
- A new `Fault`: check that the `at` offsets in `Error::Damaged`'s doc and in `docs/architecture.md` still match.
- A mutation loop over the edited lines of `scan.rs` and `idct.rs`. DC's initial `(1,1)` to `(0,0)` survives and is
  equivalent.
- The plan's "checks run" record can name a commit before the last one that changed code.
