#!/bin/sh
# Makes the corpus's files from source/, with libjpeg-turbo 3.2.2's cjpeg. Run it from anywhere; it writes beside
# itself. great-wave.jpg and ycck.jpg aren't made here: README.md says where they came from.
set -eu
cd "$(dirname "$0")"

want="libjpeg-turbo version 3.2.2"
have=$(cjpeg -version 2>&1 | head -1)
case "$have" in
  "$want"*) ;;
  *) echo "make.sh needs cjpeg from $want, and found: $have" >&2; exit 1 ;;
esac

# make <name> <source> <cjpeg's switches>
make() {
  name=$1; source=$2; shift 2
  cjpeg "$@" "source/$source.ppm" > "$name.jpg"
}

# each chroma layout, baseline and progressive
make 444 wave -sample 1x1
make 422 wave -sample 2x1
make 420 wave -sample 2x2
make 440 wave -sample 1x2
make 444-progressive wave -sample 1x1 -progressive
make 422-progressive wave -sample 2x1 -progressive
make 420-progressive wave -sample 2x2 -progressive
make 440-progressive wave -sample 1x2 -progressive

# grey, and RGB stored as RGB
make grey wave -grayscale
make grey-progressive wave -grayscale -progressive
make rgb wave -rgb
make rgb-progressive wave -rgb -progressive
make rgb-420 wave -rgb -sample 2x2

# Huffman tables made for the file, and restart markers every row of blocks and every few blocks
make 420-optimised wave -sample 2x2 -optimize
make 420-restart-row wave -sample 2x2 -restart 1
make 420-restart-3 wave -sample 2x2 -restart 3B
make 444-restart-1 wave -sample 1x1 -restart 1B
make 420-progressive-restart wave -sample 2x2 -progressive -restart 2B
make grey-restart-5 wave -grayscale -restart 5B

# the ends of the quality scale: quality 1 has 16-bit quantisation tables, so it is extended sequential, unless
# -baseline holds them to 8 bits
make 420-q1 wave -sample 2x2 -quality 1
make 420-q1-baseline wave -sample 2x2 -quality 1 -baseline
make 420-q50 wave -sample 2x2 -quality 50
make 444-q100 wave -sample 1x1 -quality 100
make 420-q100 wave -sample 2x2 -quality 100
make 420-q100-progressive wave -sample 2x2 -quality 100 -progressive

# scans of other shapes
make 420-separate wave -sample 2x2 -scans source/separate.scans
make 420-mixed wave -sample 2x2 -scans source/mixed.scans
make 422-separate wave -sample 2x1 -scans source/separate.scans
make 420-bands wave -sample 2x2 -scans source/bands.scans
make 444-bands wave -sample 1x1 -scans source/bands.scans
make 420-spectral wave -sample 2x2 -scans source/spectral.scans
make 420-dc-separate wave -sample 2x2 -scans source/dc-separate.scans

# the same layouts written with other sampling factors: 4:2:2 and 4:4:0 with every channel doubled the other
# way, and 4:4:4 with every channel doubled across, so a row of blocks holds two of each
make 422-doubled wave -sample 2x2,1x2,1x2
make 440-doubled wave -sample 2x2,2x1,2x1
make 444-doubled wave -sample 2x1,2x1,2x1
make 422-doubled-progressive wave -sample 2x2,1x2,1x2 -progressive
make grey-doubled wave -grayscale -sample 2x2

# luma four blocks tall in a unit, so a row of units holds two rows of chroma blocks. At 4:2:0 that is 24 blocks a
# unit, more than one scan of all three channels may hold
make 440-tall wave -sample 1x4,1x2,1x2
make 420-tall wave -sample 4x4,2x2,2x2 -scans source/separate.scans

# no JFIF header: the 18 bytes after the start-of-image marker, cut out. With no Adobe segment either, the three
# channels are YCbCr because their ids aren't R, G and B
for name in 420 420-progressive; do
  { head -c 2 "$name.jpg"; tail -c +21 "$name.jpg"; } > "$name-no-jfif.jpg"
done

# small and odd sizes, in each layout the size bears on. libjpeg-turbo smooths 4:2:2 and 4:2:0 chroma only where
# it is stored more than two samples wide (jinit_upsampler in its src/jdsample.c), so the sizes 3 to 5 wide fall
# each side of that
for size in 1x1 3x3 4x4 5x5 7x5 8x8 16x16 17x17 33x9; do
  make "$size-444" "wave-$size" -sample 1x1
  make "$size-422" "wave-$size" -sample 2x1
  make "$size-420" "wave-$size" -sample 2x2
  make "$size-440" "wave-$size" -sample 1x2
  make "$size-420-progressive" "wave-$size" -sample 2x2 -progressive
  make "$size-grey" "wave-$size" -grayscale
done

# 4:4:0 chroma is smoothed whatever its width: jinit_upsampler has no such test for it. One and two pixels wide
# and two blocks tall, so there are rows of chroma to smooth between
make 1x16-440 wave-1x16 -sample 1x2
make 2x16-440 wave-2x16 -sample 1x2
