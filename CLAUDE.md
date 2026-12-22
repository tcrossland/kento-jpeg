# kento-jpeg

A Rust crate that decodes a JPEG file to 8-bit RGB: scalar, in integers, with no dependencies and no `unsafe`,
the same bytes on every platform. Its first user is kento.

## Invariants

- **The reference pixels, or a refusal.** A file decodes to exactly what libjpeg-turbo 3.2.2's `djpeg` writes with
  no options, or is refused with an `Error`. No best effort, no recovery from a damaged file. The reference is the
  committed hashes in `tests/corpus/expected.sha256`; a change that moves one is a bug. CMYK and YCCK, which
  libjpeg-turbo doesn't convert to RGB, follow zune-jpeg 0.5.17's arithmetic.
- **Same bytes everywhere.** One result per file on macOS aarch64, Linux aarch64, Linux x86_64 and
  `wasm32-wasip2`. Integer arithmetic only: no floats, no threads, no code path chosen at run time, no
  hand-written vector code.
- **No `unsafe`, no dependencies.** `forbid(unsafe_code)`, and nothing outside `std` in `[dependencies]`.
  Dev-dependencies and the fuzz crate may have them, under permissive licences read from their own files.
- **The file is untrusted.** Any bytes are decoded or refused: no panic, no overflow, no index out of bounds.
  The size is checked against the caller's `Limits` from the header, before anything proportional to it is
  allocated. Work is bounded by counts that are the same on every platform, the scan limit among them, and memory
  is a stated function of the header.
- **A refusal says why.** Each `Error` gives what was wrong in plain words and where in the file, and each
  `# Errors` section names every refusal.
- **Speed never buys a different pixel.** A shortcut is allowed only where it is exact.
- **Only what the brief reads.** `docs/brief.md` lists what is read and refused; reading anything more is a
  change to the brief first.

Architecture (components, diagrams, rationale): see `docs/architecture.md`.
Reference it on demand — do not paste it here, and do not `@`-import it (that pulls
the whole document into every turn).

## Commands

- Build: `cargo build --release`
- Test: `cargo test`
- Test the fuzz crate: `cargo test --locked --manifest-path fuzz/Cargo.toml --target-dir target --lib`
- Lint / format: `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check`
- Run: none; it is a library.

## Conventions

- British English, direct and terse, in comments, docs and error messages. Dates as ISO `YYYY-MM-DD`.
- Code style: `cargo fmt` and clippy decide it; `clippy.toml` refuses the float types. Pure functions of
  explicit inputs; state stays in a local loop inside a function that is pure at its boundary.
- Commit style: Conventional Commits, imperative mood, one concern per commit.
- Changelog: Keep a Changelog with SemVer and ISO dates, `CHANGELOG.md` at the root.
- Layout: `src/lib.rs` holds the limits and the two entry points, `src/error.rs` the errors, and a module does
  each step: `header`, `bits`, `huffman`, `scan`, `idct`, `upsample`, `colour`, with
  `decode` to run them in order. `tests/corpus/` holds the files that must decode, with their expected hashes and
  a README giving each file's source and the command that made it; `tests/refused/` the files that must be refused.
  `examples/` holds the timing programs and `make_blocks.rs`, which writes some of the test files. `fuzz/` is a
  workspace of its own.

## Active plan

The active plan is named under "Now (this plan)" in `docs/backlog.md`.

## Working agreement

These rules govern *how* we work, not what the code does. Global working rules
(worktree hygiene, verify-before-asserting) live in `~/.claude/CLAUDE.md` or
`~/.claude/rules/` and apply alongside these; neither scope automatically overrides the
other, so keep them consistent.

- **Plan before you leap.** If the approach isn't obvious — a structural refactor, or
  anything touching an invariant in `CLAUDE.md` — drop into plan mode and agree the
  approach before editing. This is cheap; use it freely, even for a one-file change.
- **Persist a plan only when it must outlive the session.** Write `docs/plans/<name>.md`
  when the work is multi-stage or won't finish before the context compacts or you stop —
  that is what the file is for. Otherwise do the thinking and skip the file.
- **One plan file, status folded in.** Each plan is a sequence of Stages worked through
  in order; status (current stage, ticked steps, deviations, decisions) lives in the
  same file. After a compaction or restart, resume from the active plan.
- **Review before merge.** Run the `minnel:code-reviewer` subagent with `/minnel:premerge`
  once on the final branch diff before any merge to the main branch, not after every
  change. Re-run it only where that skill says; check any other fix against its finding
  yourself, and new work after the last re-run against the Definition of Done. Pass
  `model: sonnet` when you start it. Commit the reviewer's memory notes
  (`.claude/agent-memory/`) on the branch: in a worktree, uncommitted notes are lost when
  the worktree is removed.
- **Verify, don't assume.** Run the commands in `CLAUDE.md` to confirm a change works,
  and check it against the Definition of Done, before reporting it done.

## Where to find more

- Architecture: `docs/architecture.md`
- Design decisions (ADRs): `docs/design/`
- Plans (with folded status): `docs/plans/`
- Backlog: `docs/backlog.md`
- Changelog (user-facing, curated): `CHANGELOG.md` (repo root)
- Conditional rules + Definition of Done: `.claude/rules/`
- Subagents: Minnel's `minnel:code-reviewer` and `minnel:test-writer`
- Skills (procedures and rituals): Minnel's `/minnel:<name>`

<!--
  Maintenance: treat this file as a living spec. When a rule goes stale, delete it —
  a contradicted instruction is worse than a missing one.
-->
