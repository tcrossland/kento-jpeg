# kento-jpeg

A JPEG decoder in Rust for [kento](https://github.com/tcrossland/kento): scalar, in integers, with no dependencies
and no `unsafe`. It decodes a file to exactly the 8-bit RGB pixels libjpeg-turbo gives, the same bytes on every
platform, or refuses it with a reason.

**It doesn't decode yet.** So far `open` reads a file's headers and gives the picture's size, or refuses the
file with a reason. [`docs/brief.md`](docs/brief.md) says what it will read and why it exists, and
[`docs/plans/decoder.md`](docs/plans/decoder.md) is the plan. The test corpus and the hash each of its files must
decode to are in [`tests/corpus/`](tests/corpus/README.md).

## Licence

`Apache-2.0 AND IJG`; see [LICENSE](LICENSE). This software is based in part on the work of the Independent JPEG Group; see
[NOTICE](NOTICE) and [licences/README.ijg](licences/README.ijg).
