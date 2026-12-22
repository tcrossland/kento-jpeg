---
name: reference-probing-tools
description: How to test a kento-jpeg parser claim against the reference decoder and the library from the review sandbox
metadata:
  type: reference
---

Checked 2026-12-21 on the maintainer's macOS machine.

- `djpeg` and `cjpeg` (libjpeg-turbo 3.2.2) and `wasmtime` 51.0.2 are on PATH (`/opt/homebrew/bin`). Use them to
  settle "does the reference decode this?" before grading a finding about a refusal: patch a corpus file's bytes
  with `python3 -I`, run `djpeg -rgb -ppm f.jpg > f.ppm` (exit 2 = warning but output written, exit 1 = refused),
  and `cmp` against the unpatched output.
- To see what `open` says for a patched file, make a scratch crate in the scratchpad with
  `kento-jpeg = { path = ... }`, its own `[workspace]` and `--target-dir` in the scratchpad. A debug build has
  overflow checks, so a mutation loop over `open` doubles as a panic and overflow smoke test (2.07M inputs, none
  panicked, on 2026-12-21).
- `cargo test --target wasm32-wasip2` fails in the review sandbox with "Permission denied (os error 13)" from
  Wasmtime. Cite the author's record for it if the source is unchanged; the Definition of Done doesn't name it.
- Registry sources under `~/.cargo/registry/src/*/` hold each locked crate's own `Cargo.toml` for the licence
  check; look the exact version up, since the first match by name is often another version.
- A byte-insertion loop over every marker code into a corpus file, run through `djpeg` and compared to the base
  output, settles which markers the reference skips, warns on or refuses (2026-12-21). `djpeg` exit 0 with empty
  stderr means silent; a 1.5M-input mutation loop over `open` in a scratch crate runs in about a minute.
- The shell is zsh: an unquoted `$args` holding several flags is not split, so a `cjpeg $args` loop fails every
  time without saying so. Run loops with `bash script.sh`. `cjpeg -scans f.txt` makes split sequential files;
  `-sample 2x2,2x2,2x2` is refused (12 blocks a unit, over ten).
- Stage 4 harness (2026-12-21): a python `-I` driver writing random valid `cjpeg -scans` scripts (chains of DC and
  AC bands with successive approximation, interleaved at random, AC only after the channel's DC) needs only
  `-sample` values the crate reads (4x1 and 1x1,1x1,2x2 are refused as other layouts) and about 25 s per 1,000
  files; batch the probe binary with `xargs -n 2000` (a 25,000-path argv overflows). `jpegtran -progressive` of a
  sequential file is a free oracle: same coefficients, so same pixels. libjpeg-turbo source for reading
  `jdphuff.c` may sit in an earlier scratchpad (`ls /private/tmp/claude-501/s/*/scratchpad/ljt`).

- Fuzz a stage's targets (2026-12-21): `git archive HEAD | tar -x -C <scratch>/rvN` (cargo-fuzz writes corpus, target
  and artifacts into the tree), `cargo +nightly-2026-12-17 fuzz build <target>` (one target a call), then the job's
  own command with `-fork=4 -max_total_time=420`; `cargo fuzz run` defaults to debug assertions and overflow checks.
  Mutation check: a python `-I` loop that replaces one unique string in a copy of `src/`, runs
  `cargo test --release --manifest-path fuzz/Cargo.toml --lib` (about 15 s), and restores it. `|` as a shell
  delimiter breaks on `|=` and `||`; macOS `sed -i` needs `''`. `gh api repos/<o>/<r>/tags` checks an action's SHA.
- Old-vs-new differential (2026-12-21): `git archive <base> | tar -x -C old`, rename `name` in old's Cargo.toml (a
  lockfile "package collision" otherwise), and depend on both with `package = ...`; compare pixels and the
  `{e:?}` text. Needs no `djpeg`, and also pins the error variants and offsets. `[profile.release]
  overflow-checks = true` in the scratch crate applies to the path deps. 618,000 inputs took 80 s.

- Network works from the review sandbox (2026-12-21). To run kento's bench fetcher without touching kento: `git archive
  <sha> bench | tar -x -C <scratch>/kento`, clone its cache with `cp -Rc` (APFS, instant) to
  `<scratch>/kento/target/bench/originals`, delete entries to force a museum fetch, and run
  `python3 -I -B examples/time_files.py <scratch>/kento <scratch>/files`. kento's cache has the recorded originals only.

## Probing `fuzz/`'s `agree` without touching `fuzz/` (2026-12-22)

Copy `fuzz/{Cargo.toml,Cargo.lock,src}` to `$S/p`, point the `kento-jpeg` path at the worktree, copy
`tests/support/writer.rs` to `$S/tests/support/` (`made` includes it by relative path), add an example, and run with
`--offline --release --target-dir $S/t`. Compare with `djpeg -rgb`, or grey files look as if they differ.
Splicing Adobe APP14 variants into each corpus file (at the start, before SOS, before EOI) found no disagreement.
The fuzz crate's `--lib` tests read the whole corpus: run them on any corpus addition (once broke CI on main).
