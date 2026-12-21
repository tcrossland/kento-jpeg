#!/bin/sh
# Writes expected.sha256: for each file of the corpus, the SHA-256 of the PPM that libjpeg-turbo 3.2.2's
# `djpeg -rgb -ppm` writes for it. `-rgb` only makes a grey file's output three channels; nothing else is asked
# for, so the IDCT, the upsampling and the colour conversion are djpeg's defaults. The four-channel files aren't
# here, since djpeg gives no RGB for them: expected-four.sha256 holds theirs (README.md).
set -eu
cd "$(dirname "$0")"

want="libjpeg-turbo version 3.2.2"
have=$(djpeg -version 2>&1 | head -1)
case "$have" in
  "$want"*) ;;
  *) echo "expect.sh needs djpeg from $want, and found: $have" >&2; exit 1 ;;
esac

if command -v sha256sum > /dev/null; then sum="sha256sum"; else sum="shasum -a 256"; fi

for file in *.jpg; do
  case "$file" in cmyk*|ycck*) continue ;; esac
  printf '%s  %s\n' "$(djpeg -rgb -ppm "$file" | $sum | cut -d ' ' -f 1)" "$file"
done > expected.sha256
