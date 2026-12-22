# Definition of Done

A change is not done until ALL of these hold. Do not report a task complete
until you have checked each one and can say which command or evidence confirms it.

- [ ] Builds cleanly (`cargo build --release`).
- [ ] Tests pass, including new tests for the changed behaviour (`cargo test`), and so do the fuzz crate's own
      (`cargo test --locked --manifest-path fuzz/Cargo.toml --target-dir target --lib`). Those read `tests/corpus/`
      too, so a change to the corpus alone can break them.
- [ ] `minnel:code-reviewer` subagent run on the
      final branch diff before merge, with no Critical findings outstanding; skipped for a
      trivial branch if the project's working agreement names what counts. Until the branch is
      ready to merge, report this item as *pending*, not FAIL. Before it runs, record each
      command this list names that you ran, with its result and the commit it ran on (for a
      run made before committing, the commit that holds that tree), in the plan's Deviations
      or the PR description. While the files a command checks are unchanged, the reviewer
      cites that record rather than run the command again.
- [ ] No new lint/format violations (`cargo clippy --all-targets -- -D warnings` and `cargo fmt --check`), nor in the
      fuzz crate (`cargo clippy --locked --manifest-path fuzz/Cargo.toml --target-dir target --all-targets -- -D
      warnings` and `cargo fmt --manifest-path fuzz/Cargo.toml --check`).
- [ ] Project invariants in CLAUDE.md still hold.
- [ ] Active plan in `docs/plans/` updated, if one is active: current stage advanced, items ticked or
      deviations recorded.
- [ ] Docs/comments updated if the public surface changed.

If any item cannot be met, stop and say so rather than working around it.
