# Security

kento-jpeg decodes files it has no reason to trust. Any bytes must be decoded or refused with an `Error`, within
limits the caller sets. A file that gets past that is a vulnerability.

## What to report here

- A panic, an arithmetic overflow or an index out of bounds, on any input.
- Memory allocated in proportion to a picture's size before that size is checked against the caller's `Limits`, or
  more memory than `Jpeg::decode`'s documentation gives for the file.
- Work that isn't bounded by the picture's blocks times its scans: a small file that takes far longer than a file
  of its size in pixels should.

The crate forbids `unsafe` and has no dependencies, so it has no memory-unsafe code of its own to report on.

A wrong pixel or a wrong refusal is a bug and not a vulnerability: open an
[issue](https://github.com/tcrossland/kento-jpeg/issues) for it, with the file.

Not covered: faults in zune-jpeg or sha2, which only the tests, examples and fuzz targets use and which are not in the
published crate; and memory a caller allows by opening a file with large `Limits`.

## How to report

Use GitHub's private report: the repository's Security tab, then
[Report a vulnerability](https://github.com/tcrossland/kento-jpeg/security/advisories/new). Please don't open a
public issue.

Include the file or the bytes, the version or commit, the platform, and what happened. A file that fails under
`cargo test` or one of the fuzz targets in `fuzz/` is the most useful report.

One person maintains this crate. Expect an answer within a week.

## What happens next

A fix is released as a new version, with the file added to the tests. The advisory is published once the fix is on
crates.io, and credits whoever reported it unless they ask otherwise. There is no bounty.

## Supported versions

The latest release on crates.io. Earlier versions are not patched.
