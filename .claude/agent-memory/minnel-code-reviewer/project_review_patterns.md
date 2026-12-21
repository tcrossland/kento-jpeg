---
name: project-review-patterns
description: Recurring gaps found in kento-jpeg reviews, with the date they were seen so the next review re-checks them
metadata:
  type: project
---

Seen in the Stage 1 review and its re-run (branch feat/headers, 2026-12-21). Re-check against the current code before use.

- **Stricter than djpeg, unlisted in the brief.** The header reader refuses things libjpeg-turbo 3.2.2 only warns
  on (sequential scan with Ss/Se/Ah/Al not 0/63/0/0 decodes to the reference pixels; TEM marker 0xFF01 is
  parameterless in libjpeg and decodes). The brief's Refused table is the source of truth, so each such refusal
  needs a line there or to be read as libjpeg reads it. Channel order in a scan is NOT one of these: djpeg 3.2.2
  refuses it too.
- **Memory model assumes baseline means one scan.** `Header::memory` charges coefficients only for progressive
  frames, but libjpeg-turbo holds whole-image coefficients whenever a scan has fewer channels than the frame
  (`420-separate.jpg`, `420-mixed.jpg`, `422-separate.jpg` in the corpus). Check this when Stage 3 adds
  non-interleaved sequential scans.
- **A plan tick can claim more than the code does.** "A scan's components and tables defined" was ticked, but
  only Huffman tables are checked; an undefined quantisation table passes `open` (djpeg refuses it).
- **Numeric bounds in docs.** Recompute them from the formula at the extreme the format allows (factors 4x4,
  four channels, 65,535 a side), not from the 1x1 case the unit test uses.
- **Comments that say "can't".** A test comment said a file can't have 101 scans that each pass the other checks;
  it can (63 single-coefficient AC bands, 14 refinements each). Ask what prevents it.
- **Stale CLAUDE.md Layout line** after a module split (`error.rs`). Check the Layout line whenever a module is
  added or moved.
- **Plan's "checks run" record** names a commit by description, not hash, and can name one that lacks a file the
  record mentions. Compare `git diff <commit> HEAD --stat` to see what changed since.
- **A doc says "libjpeg-turbo decodes this with a warning": run every item.** Re-run found the brief and
  architecture list "a marker the format keeps unused" among them, but `djpeg` exits 1 on markers 0x02-0xBF, 0xC8 and
  0xF0-0xFD ("Unsupported marker type"). TEM (0xFF01) and RST0-7 outside a scan are skipped silently (exit 0, no
  message); DAC and DNL with a length are skipped too. A commit message saying "djpeg was run on a file with each"
  did not make the list true. Loop over all 256 codes, before and after SOF, rather than sample.
- **Unit tests in `src/` that read `tests/corpus/`** break `cargo test` on the packaged crate, since Cargo.toml's
  `include` ships only `src/` and docs (`cargo package --list` shows it). Integration tests are simply absent there.
- **libjpeg latches a channel's quantisation table at the channel's first scan** (progressive: a DQT between scans
  is ignored; checked with djpeg on `420-progressive.jpg`, same pixels). Huffman tables are read per scan. Stage 2's
  decoder must do the same; Stage 1 only checks the table exists.

Stage 2 review (range 409e280..2f53c16, 2026-12-21; re-check against current code):

- **Parity loop is cheap and found nothing.** 14,102 mutated decodable corpus files decoded equal to `djpeg`
  (none refused by djpeg), plus 182 `cjpeg` files (`-scans`, `-restart`, 1x2/2x1/1x1 equal factors, odd sizes)
  equal. Redo this for Stage 3 (subsampling) rather than trusting the corpus hashes alone.
- **`at` offsets in docs drift from code.** `Bits::error` reports `NoCode` at the code and `PastLast` or
  `NoMeaning` after it; `Error::Damaged`'s doc ("where the fault starts") and architecture's "just past the code
  at fault" each hold only for some faults. Check both when a `Fault` is added.
- **Plan lags the last commit.** The "checks run" record named the commit before the final perf commit; the
  author supplied the later record in the review prompt only. Run the commands natively and cite the prompt.

Stage 3 review (range 3e8f76f..4030dda, 2026-12-21; re-check against current code):

- **Clean.** 832 cjpeg files (13 sizes 1-40, 11 sampling strings incl. 1x4 and 4x4 luma, rgb, restarts, optimised)
  equalled `djpeg`; 3,877 byte-mutated sequential corpus files gave no panic or overflow (overflow-checks release
  build) and every decoded one equalled `djpeg` (four-channel excluded: no reference). Harness: scratch crate
  printing a PPM, plus a python `-I` mutation loop; about a minute.
- **Small leftovers seen:** `pixels` in `decode.rs` allocates its two width+1 rows with `vec!` on every call
  (infallible, per row of units); `docs/plans/README.md` is still the template (its "Stage 3 [not started]" is not
  stale content).
