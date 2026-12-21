---
name: project-stage-results
description: What each stage review of kento-jpeg probed and found (Stages 2-6), with the harness used, so the next stage repeats the cheap parity loops
metadata:
  type: project
---

Dated 2026-12-21; re-check against current code before use.

- **Stage 2** (sequential): 14,102 mutated corpus files equal to `djpeg`; 182 `cjpeg` files equal. Plan's "checks run"
  record named the commit before the final perf commit: run natively and cite the prompt. `at` offsets in docs drift
  from code (`Bits::error`: `NoCode` at the code, `PastLast`/`NoMeaning` after it): check `Error::Damaged` doc and
  architecture when a `Fault` is added.
- **Stage 3** (subsampling): clean. 832 `cjpeg` files (13 sizes, 11 samplings incl. 1x4, 4x4 luma, rgb, restarts) and
  3,877 mutated sequential files equal `djpeg`, no panic. Leftover: `pixels` in `decode.rs` allocates two rows with
  `vec!` per call.
- **Stage 4** (progressive, range a98def4..2a73bce): no Critical or Warning. 1,240 `cjpeg -progressive -scans`
  files (random valid scan scripts, 1-70 px, grey/YCbCr/RGB, restarts, optimise, quality 1-100, six samplings)
  equalled `djpeg`; about 30,000 mutated progressive files: 1,500 decoded, all equal, none panicked (overflow-checks
  release build). `jpegtran -progressive` of the three four-channel corpus files decodes equal to the sequential
  originals. A DQT inserted before later scans matched `djpeg` (latched table). A 6000x4000 4:2:0 progressive
  file peaked at 147 MB RSS against a model of 144 MB (`Header::memory` is sound). Found: `Error::Damaged` doc in
  `error.rs` still says "the start of the block for a block out of range"; for a progressive file it is the last scan
  marker of the block's channel (architecture.md was updated, error.rs not). architecture.md "Modules" says each
  function holds no state and only `Bits` is changed; `scan::progressive` now mutates `store`.
- **Stage 5** (hardening, range 95c941f..a972255, thorough): no Critical. Ran `agree_made` 990,000 inputs (long
  random seeds as fuzz.yml makes them, 4 workers, 7 min) and `agree` 2.4M (corpus seeds, dict, 3 min): no crash.
  Worst-case example reproduced the doc: 4.0 s, 1.36 GB. Mutation loop on `src/scan.rs` with the fuzz crate's 3 tests
  and root `cargo test`: both survive a trailing ZRL ending exactly at the band (`next + 16 >= band.end`), and EOB
  runs of 2^10+ blocks (`.min(9)` on the run size) since made pictures are at most 50 px and the corpus is small.
  Patching `Data::ac` in `made.rs` to write `zeros/16` ZRLs when trailing zeros are a multiple of 16 kills the first and
  zune and the plain file still agree. CI runs the fuzz test with `--release`, so no overflow checks (3.6 s in debug).
- **Where to look next time** a stage adds a decoding path: the `.expect` calls reached from file data (here
  `quants.expect` rests on `Progress::finished` forcing a DC scan per channel), and `libjpeg` tolerances the new code
  turns to refusals (brief's Refused paragraph must list each).
- **Stage 6** (speed, range 25ea2bb..5b4248c, thorough): no Critical. Old-vs-new differential (main archived as
  `kento-old`, both as path deps of a scratch crate with overflow checks on): 618,000 mutated corpus files (bit
  flips, random bytes, DQT entries set huge) gave identical pixels and identical `Error` Debug text, so refusals
  and their `at` offsets are unchanged. Mutation loop on `scan.rs`/`idct.rs`: the new `rows`/`columns`/`fill(0)`/corner
  arms/sample bound all killed. Survivors: DC init `(1,1)` -> `(0,0)` (equivalent, DC is always overwritten) and
  `within::<8, COLUMNS>` on the first pass -> `<7, _>` (no test puts only the last first-pass row out of range;
  reachable with a DC and one row coefficient). Found: CHANGELOG says "0.87 to 1.12 ... natively and in Wasm" but the
  plan's Wasm table has 0.74 and 0.72 (made progressive); `architecture.md` pipeline and Modules table still say
  `idct` takes "a block of coefficients" and `scan` gives "blocks of coefficients".
- **Cheaper range checks** (range 657ab97..bd72b44, thorough, 2026-12-21): no Critical or Warning. Old-vs-new
  differential (159,000 mutated corpus files, half with DQT entries patched to 0xFF so `Coefficient` fires): identical
  pixels and `Error` text. Mutation loop over 11 edits to `reach`, `in_range`, `prepared`, `scan::block` and the
  sequential check: all killed (so the earlier `within::<7, _>` survivor is gone with `within` in the first pass).
  `agree_made` 650,000 runs in 4 min, no artifact. `samples` no longer refuses a coefficient itself: two callers
  (`scan::sequential`, `scan::finished`) must; a new caller of `idct::samples` needs `prepared` or `in_range`.
