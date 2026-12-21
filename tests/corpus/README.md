# The corpus

Every file here is one kento-jpeg must decode, and `expected.sha256` holds the hash of the pixels each must decode
to. The hashes are the reference: a change that moves one is a bug in the decoder.

## The reference

- **`expected.sha256`** is written by `expect.sh`: for each file, the SHA-256 of the PPM that `djpeg -rgb -ppm`
  from libjpeg-turbo 3.2.2 writes. The script refuses to run with any other version, and fails if `djpeg` warns of
  a file or decodes it differently with its vector code off (`JSIMD_FORCENONE=1`). A test hashes a decoder's
  pixels the same way, under the same header (`P6`, the size, `255`).
- **`expected-four.sha256`** is for `cmyk.jpg`, `ycck.jpg` and `ycck-420.jpg`, which `djpeg` gives no RGB for
  ("Unsupported color conversion request"). Theirs are the pixels zune-jpeg 0.5.17 gives with its vector code
  off, written by `KENTO_JPEG_BLESS=1 cargo test --test corpus`.

zune-jpeg 0.5.17, vector code off, gave every hash in `expected.sha256` on 2026-12-21 but those of the `-tall`
files, and `tests/corpus.rs` holds it to them.

## The picture

- **Work:** Katsushika Hokusai, *Under the Wave off Kanagawa (Kanagawa oki nami ura)*, also known as *The Great
  Wave*, from the series *Thirty-six Views of Mount Fuji*, c. 1830–32, woodblock print.
- **Source:** The Metropolitan Museum of Art, object 45434 (JP1847),
  <https://www.metmuseum.org/art/collection/search/45434>.
- **Licence:** Public Domain, as the Met's collection page states it, under the Met's Open Access programme.

## great-wave.jpg

Copied unchanged from [kento](https://github.com/tcrossland/kento)'s `tests/fixtures/great-wave.jpg`, whose README
gives how it was made from the Met's file: 1200 × 806, baseline, 4:2:0, a restart marker every 75 blocks,
244,997 bytes, SHA-256 `9789947aaeda8220f8d9f3242fac45e313a96dfddea18a602bb9044fda4ce4a5`. Its
encoder is Apple's ImageIO, by way of `sips`.

## source/

The pictures `make.sh` encodes, as PPM, made once with libjpeg-turbo 3.2.2's `djpeg` and ImageMagick 7.1.2-38
and kept, since a resize may differ between ImageMagick versions:

- `djpeg -ppm great-wave.jpg > full.ppm`, then `magick full.ppm -resize 201x -strip source/wave.ppm`: 201 × 135,
  neither side a multiple of 8. `full.ppm` isn't kept.
- `magick source/wave.ppm -crop <size>+88+104 +repage -strip source/wave-<size>.ppm` for each of 1x1, 3x3, 4x4,
  5x5, 7x5, 8x8, 16x16, 17x17, 33x9, 1x16 and 2x16: crops from the foam, where neighbouring pixels differ most.

| File | SHA-256 |
| --- | --- |
| `wave.ppm` | `9f86244e0ed236fd9f5060ac8f607e0c5bfb66626899509eccd898ee5a217cf2` |
| `wave-1x1.ppm` | `2e65d59f7e31be12f9d6ed7aaf5e5ed55a38be970642034b95aed71c7789201b` |
| `wave-1x16.ppm` | `e2b764ec18f90fab831275d52998f40d9892ea4f9a123c7228e73058bb2d49e4` |
| `wave-2x16.ppm` | `b2645f406003891a22ad640b8dddbd2372290ed24d95189117e6ccbbd0edcf95` |
| `wave-3x3.ppm` | `0d9acf2d3c5139cc296bd64e9eb34f785e96bdfb2a1a5fe96b039b7a90c21e19` |
| `wave-4x4.ppm` | `609a0400e218367c0ced13575b36cb9c7eb59ce4c83655c3c6a7bee6bce886bb` |
| `wave-5x5.ppm` | `46629d80828f0f00f9cfe91287ec363e50d02fb57598e30dd54d27bc20c35e60` |
| `wave-7x5.ppm` | `a940a2417cb39d5782c9d45ec8d0abbe8f29384ee583fc14b01997af973980df` |
| `wave-8x8.ppm` | `303d24a5b6a8b269c16687c0dfce83fa0065ccae5493e404eaba160c813130a1` |
| `wave-16x16.ppm` | `41415cc6dced2c7d81fa9f14b124dea227fa574d5b7caa78896c2cc7cd4d4af0` |
| `wave-17x17.ppm` | `9befacd21ee3740e1004324f6bbd99cd5b38d341cc1a28ed8712041ec89aecfc` |
| `wave-33x9.ppm` | `39083b4cb7b176644c4daf4d5e726f8d3dc4ff9c914f1ce9ed9e34b08785108f` |

The `.scans` files are scan scripts for `cjpeg -scans`, each with a comment saying what it makes.

## The files make.sh makes

`make.sh` encodes the sources with `cjpeg` from libjpeg-turbo 3.2.2, and refuses to run with any other version.
It gives the same bytes each run. Each line of the script is a file and the switches that made it. By name:

- **`444`, `422`, `420`, `440`:** the chroma layout, `cjpeg -sample` 1x1, 2x1, 2x2 and 1x2. `grey` is one channel,
  and `rgb` is RGB stored as RGB, with an Adobe marker and no JFIF one. `rgb-420` has its green and blue at half
  size, which are smoothed as chroma is.
- **`-progressive`:** `cjpeg`'s default progressive scans, 10 for colour, 6 for grey and 14 for RGB.
- **`-optimised`:** Huffman tables made for the file. **`-restart-…`:** restart markers every row of blocks, or
  every 1, 2, 3 or 5 blocks.
- **`-q1`, `-q50`, `-q100`:** the quality. `420-q1` has 16-bit quantisation tables, so it is extended sequential
  (SOF1), the one such file; `420-q1-baseline` holds them to 8 bits.
- **`-separate`, `-mixed`:** sequential files with a scan a component, or luma alone and the chroma interleaved.
- **`-bands`, `-spectral`:** progressive files with narrow coefficient bands and three passes of successive
  approximation (14 scans), or with spectral selection alone (5 scans).
- **`-dc-separate`:** 4:2:0 progressive, its first DC scans a channel each, so the first scan leaves channels out,
  and its AC scans taking the channels in mixed order.
- **`-doubled`:** the same layout written with other sampling factors: 4:2:2 as `2x2,1x2,1x2`, 4:4:0 as
  `2x2,2x1,2x1`, 4:4:4 as `2x1,2x1,2x1`, and grey as `2x2`. Each decodes to the pixels of the file without the
  suffix.
- **`-tall`:** luma four blocks tall in a unit: 4:4:0 as `1x4,1x2,1x2`, and 4:2:0 as `4x4,2x2,2x2` with a scan a
  channel. `440-tall` decodes to the pixels of `440`. `420-tall` doesn't to those of `420`, since `cjpeg` stores
  other chroma for it. zune-jpeg 0.5.17 refuses both.
- **`-no-jfif`:** the file without the suffix, less its JFIF segment (bytes 2 to 19). It has no Adobe segment
  either, so its channels are YCbCr because their ids aren't `R`, `G` and `B`. Each decodes to the pixels of `420`.
- **A size first (`17x17-420`):** the small source of that size, in each layout, grey, and 4:2:0 progressive.
  libjpeg-turbo smooths 4:2:2 and 4:2:0 chroma only where it is stored more than two samples wide
  (`jinit_upsampler` in its `src/jdsample.c`), so the sizes 3, 4 and 5 fall each side of that.
- **`1x16-440`, `2x16-440`:** 4:4:0 one and two pixels wide. `jinit_upsampler` has no width test for 4:4:0, so
  its chroma is smoothed at any width: `djpeg -nosmooth` gives other pixels for both files.

Files that differ only in how the same coefficients are coded decode to the same pixels and share a hash: `420`,
its ten variants with other tables, restarts and scans, and the two with no JFIF segment do.

## The files make_blocks.rs makes

`cargo run --example make_blocks` writes these, the same bytes each run, from coefficients chosen in
`examples/make_blocks.rs`; no picture is in them. The files just past each bound are in `../refused/`.

- **`block-half-minus-16383`, `block-sample-511`, `block-sample-minus-512`:** one grey block each, which just
  meets a bound the inverse DCT is held to: −16,383 after its first pass, and a sample of 511 or −512 before the
  level shift.
- **`blocks`:** 256 grey blocks of 1 to 64 random coefficients, all in range.
- **`444-dqt-between`:** 20 × 12, a scan a channel in the order 3, 1, 2, each channel dequantised by table 0, and a
  new table 0 after each scan. Each channel keeps the table that was in force at its scan.

## The files from other encoders

Made once from `source/wave.ppm` on 2026-12-22 and kept, since another version of either encoder may write other
bytes. Each chooses its own tables, sampling factors and segments.

**Apple's ImageIO**, by `sips` on macOS 27.2.1. Each has Exif and Photoshop segments, its Huffman tables before its
quantisation tables, and a restart marker every row of units. `great-wave.jpg` is its 4:2:0.

- **`apple-444`:** `magick source/wave.ppm wave.png`, then `sips -s format jpeg -s formatOptions best wave.png`.
- **`apple-grey`:** `magick source/wave.ppm -colorspace Gray wave-grey.png`, then `sips -s format jpeg -s
  formatOptions normal -d profile wave-grey.png`, which leaves out Apple's colour profile.

**FFmpeg 9.1's `mjpeg` encoder**, by `ffmpeg -i source/wave.ppm -frames:v 1 -update 1 -pix_fmt <format> -q:v 3`. Each
has a comment and no JFIF or Adobe segment, and all its Huffman tables in one segment.

- **`ffmpeg-420`:** `yuvj420p`, with Huffman tables made for the file. **`ffmpeg-420-default`** adds `-huffman default`,
  the standard's tables.
- **`ffmpeg-422`, `ffmpeg-444`:** `yuvj422p` and `yuvj444p`, which FFmpeg writes as `2x2,1x2,1x2` and `1x2,1x2,1x2`.

| File | Bytes | SHA-256 |
| --- | --- | --- |
| `apple-444.jpg` | 55,991 | `8dff278c72761acb0ba512556c211ac39cf79f8ef9a64b11f78ae1e761d31a45` |
| `apple-grey.jpg` | 7,885 | `6f05f5574313ab10c49cf1c2b16d62eae0a3cebd2e1caf38b154eb690b8d498a` |
| `ffmpeg-420.jpg` | 11,049 | `b9bc0f9a48c2af0668b4e63307ab38ec0218b839929fb068793fb161f397d6a0` |
| `ffmpeg-420-default.jpg` | 11,502 | `11136576af70a6842a6494d8a2db6f74134d3606344c2396f4ca304851dda827` |
| `ffmpeg-422.jpg` | 12,538 | `79452b522cd678bb03d20c28d5dd2393c7d03a0e95263972dd79f91d967b6ce9` |
| `ffmpeg-444.jpg` | 15,454 | `a6bfa1b68bb92045c6385461750e57dc18c6a7382ad4bf38b6b62388c84a2541` |

## The files from Wikimedia Commons

Photographs saved by a camera, a phone and Adobe's programs, downloaded on 2026-12-22. Each file's own page there puts
it in the public domain under CC0 1.0. Another program can keep the tags that name a camera, so each was checked for
the layout its encoder writes, and those with libjpeg's were left out.

- **`panasonic-fx66`:** [Calvörde-Zobbenitz,
  Schulhaus](https://commons.wikimedia.org/wiki/File:Calv%C3%B6rde-Zobbenitz,_Schulhaus.JPG) by Nuxvonhier, as a
  Panasonic DMC-FX66 wrote it. 1280 × 960, 4:2:2, no JFIF segment, a thumbnail JPEG inside its Exif, and a restart
  interval given as 0, the one such file. The 13 bytes at offset 10,156, which look like the camera's serial number,
  are set to 0; the file as downloaded has SHA-256
  `4243f7e25915aec8c65d207d30b7befff77838c3a6b5a940c201c96d8df1fae9`, and decodes to the same pixels.
- **`nokia-6131`:** [Escuela Secundaria Técnica Nº1 de Lomas otra
  vista](https://commons.wikimedia.org/wiki/File:Escuela_Secundaria_T%C3%A9cnica_N%C2%BA1_de_Lomas_otra_vista.jpg) by
  Valedesma, unchanged. 1024 × 1280, 4:4:0, a restart marker every 50 units, no JFIF segment.
- **`photoshop-cs5`:** [Cercov-podgornoe](https://commons.wikimedia.org/wiki/File:Cercov-podgornoe.jpg) by Carver1993,
  unchanged. 681 × 419, 4:4:4, a restart marker every row of blocks, an Adobe segment and no JFIF one.
- **`lightroom-13`:** [Calidris maritima in
  flight](https://commons.wikimedia.org/wiki/File:Calidris_maritima_in_flight.jpg) by Hobbyfotowiki, from Lightroom
  Classic 13.0.1. 2942 × 1960, laid out as `photoshop-cs5` is. Its Exif, XMP and colour profile segments (APP1 and
  APP2) are removed, for the camera's serial number in the first two and the copyright on the third; the rest is
  unchanged. The file as downloaded is 278,665 bytes, SHA-256
  `7f0b4f1c408c9cbf31cba84e8fae05ef9fa04d2c7885954617f59d497b71921a`, and decodes to the same pixels.

| File | Bytes | SHA-256 |
| --- | --- | --- |
| `panasonic-fx66.jpg` | 352,220 | `58eead32c6d92d3c51b7e76f99a8af1c4bf5983b6decd9e9be001769f82b58d1` |
| `nokia-6131.jpg` | 361,831 | `3fde795396e92db8c7af9e951a5b1b43e3fc0aedf7e67cc3ad8f4a64a3f6aa47` |
| `photoshop-cs5.jpg` | 92,824 | `5485e688228b6b885555ecb5bb4d47942ad7d3350e41f6dbdf74b4977a4a1eff` |
| `lightroom-13.jpg` | 253,353 | `a90d1369c527ae046810ddd4d6ecec250be3bf5fcdbae22dd169a1b76f4996b6` |

## The four-channel files

`cjpeg` writes none, so these are from ImageMagick 7.1.2-38:

- **`ycck.jpg`:** `magick source/wave.ppm -colorspace CMYK -strip ycck.jpg`: Adobe YCCK (transform 2), all four
  channels at full resolution, 29,891 bytes, SHA-256
  `d45eae6587d40c8116bb143f4039ff68a0197abfc5261765f6db541353b850e5`.
- **`cmyk.jpg`:** `ycck.jpg` with the Adobe marker's transform byte (at offset 17 of the file) changed from 2 to
  0, so the same channels are read as CMYK with no colour transform. Its colours are wrong as a picture and right
  as a test. SHA-256 `4b26ecd72f6ccae83e902d011589a2beee32b519e19a6a9e45abd2fc9385f07d`.
- **`ycck-420.jpg`:** copied unchanged from kento's `tests/fixtures/great-wave-cmyk.jpg`: Adobe YCCK with the two
  chroma channels at half resolution each way and K at full, 18,019 bytes, SHA-256
  `739b572e42b2dd8fbccdc82b8921f9695362f26de255ef106179b151132b1555`.
