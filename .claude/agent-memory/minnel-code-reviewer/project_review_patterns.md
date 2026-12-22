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
- **A generator's blind spots show as surviving mutants (Stage 5, 2026-12-21).** A test or fuzz target that builds
  files from a writer only covers what the writer emits: it never writes a ZRL that ends a band, an EOB run over 2^9,
  a picture over 50 px. Mutate the boundary comparisons in the decoder and see which survive.
- **Adding corpus files leaves counted prose stale (no-JFIF branch, 2026-12-21).** `tests/corpus/README.md` says "`420`
  and its ten variants" for the shared hash; count the lines with that hash in `expected.sha256` (13 with the no-JFIF
  pair) after any corpus addition. Cheap checks that held: `expect.sh` and `make.sh` run in a scratch copy of the corpus
  reproduce every hash and byte; `shasum -c expected.sha256` is meaningless (hashes are of the PPM, not the file).
- **Workflow steps that end in `| tee -a "$GITHUB_STEP_SUMMARY"` mask failure (Time workflow, 2026-12-21).** A `run:`
  with no `shell:` is `bash -e {0}` without pipefail, so the pipeline's status is tee's. Check every such step in
  `.github/workflows/`: `shell: bash`, on the step or in `defaults.run`, adds pipefail. Reproduce with
  `bash -e -c '{ echo a; false; } | tee /dev/null'` (exit 0) against `bash --noprofile --norc -eo pipefail -c ...`
  (exit 1).
- **Mutate each match arm separately (2026-12-21).** Where a flag such as `check` is passed per arm, a test can cover
  one arm and miss the rest; a quantisation table with a 0 at the place a size depends on hides that size's refusal.
- **Summary prose rounds a claim past its source (README "Why", 2026-12-22).** Divide out each timing summary file by
  file from the commit message's figures, and hold shortened invariants to CLAUDE.md's wording ("before anything
  proportional to it is allocated", not "before anything"). "Used only by tests and fuzz targets" forgets `examples/`.
- **Claims about other crates (README line counts, 2026-12-22).** Check each from the registry source: `grep -rnw unsafe`
  minus comment lines (zune-core 0.5.5 had hits only in doc comments, yet was said to use it), and leave out
  `#[cfg(test)] mod x;` files (zune-jpeg's `*_tests.rs`) from a "before the tests" count.
