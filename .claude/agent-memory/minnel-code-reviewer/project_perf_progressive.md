---
name: project-perf-progressive
description: Review of perf/progressive (idct::stored, corner loader), what was probed and the test blind spot found; dated 2026-12-21
metadata:
  type: project
---

Branch perf/progressive, commit "dequantise a progressive block as the transform copies it" (2026-12-21). Re-check
against current code before relying on it.

- `idct::stored` finds the corner from the stored i16 coefficients (a step of 0 only widens it, exact) and `corner`
  checks `reach` on what it loads, with `check: bool`. Differential old (a1f520a) vs new on 150,000 mutated
  progressive corpus files (random bytes plus DQT bytes set to 0/1/255/128): identical `{:?}` results, 25,618
  `Coefficient` refusals among them. Recipe in [[reference-probing-tools]].
- Mutation loop result: flipping `check` to false in the 1x1 and 2x2 arms of `stored` SURVIVES `cargo test --release`
  and `--profile checked`. Cause: `a_stored_block_gives_what_dequantising_it_whole_gives` uses quant
  `(place * 37) % 5`, so place 0 has step 0 (a DC-only block never fails), and no (2, 2) size is in its list. The
  other tests put their coefficient at row 3, column 2. Changing to `(place * 37 + 3) % 5` and adding `(2, 2)` kills
  both. The code was right; only the guard was missing.
- Lesson: when a flag (`check`) is passed per match arm, mutate each arm separately; a unit test's quant table with
  a 0 at the place a size depends on hides that size's refusal.
- A doc edit that adds words to a hard-wrapped paragraph can leave one 155-column line (architecture.md, Range
  checks bullet): check `awk 'length>120'` on changed hunks.
