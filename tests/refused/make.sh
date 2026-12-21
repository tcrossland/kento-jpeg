#!/bin/sh
# Makes the files that must be refused, from the corpus's sources and files, with libjpeg-turbo 3.2.2's cjpeg.
# Run it from anywhere; it writes beside itself. ycck-k-smaller.jpg isn't made here: README.md says how it was.
set -eu
cd "$(dirname "$0")"

want="libjpeg-turbo version 3.2.2"
have=$(cjpeg -version 2>&1 | head -1)
case "$have" in
  "$want"*) ;;
  *) echo "make.sh needs cjpeg from $want, and found: $have" >&2; exit 1 ;;
esac

source=../corpus/source/wave-16x16.ppm

# kinds of JPEG that aren't read
cjpeg -arithmetic "$source" > arithmetic.jpg
cjpeg -arithmetic -progressive "$source" > arithmetic-progressive.jpg
cjpeg -lossless 1 "$source" > lossless.jpg
cjpeg -precision 12 "$source" > 12-bit.jpg

# chroma layouts that aren't read: 4:1:1, 4:1:0, luma stored smaller than chroma, and the two chroma channels
# stored unlike each other
cjpeg -sample 4x1 "$source" > 411.jpg
cjpeg -sample 4x2 "$source" > 410.jpg
cjpeg -sample 1x1,2x2,2x2 "$source" > luma-smaller.jpg
cjpeg -sample 2x2,1x1,2x1 "$source" > chroma-unlike.jpg

# files that end too soon, inside the headers and inside the scan, and one with a byte after its end
head -c 100 ../corpus/420.jpg > cut-in-header.jpg
head -c 4000 ../corpus/420.jpg > cut-in-scan.jpg
{ cat ../corpus/420.jpg; printf '\n'; } > byte-after-end.jpg

# a file that is no JPEG
printf 'not a JPEG\n' > text.jpg
