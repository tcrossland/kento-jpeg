#!/bin/sh
# Writes expected.sha256: for each file of the corpus, the SHA-256 of the PPM that libjpeg-turbo 3.2.2's
# `djpeg -rgb -ppm` writes for it. `-rgb` only makes a grey file's output three channels; nothing else is asked
# for, so the IDCT, the upsampling and the colour conversion are djpeg's defaults. The four-channel files aren't
# here, since djpeg gives no RGB for them: expected-four.sha256 holds theirs (README.md).
#
# Each file is decoded twice, with djpeg's vector code and without it (JSIMD_FORCENONE=1). A file the two decode
# differently has no reference pixels, so the script fails and leaves expected.sha256 as it was.
set -eu
cd "$(dirname "$0")"

want="libjpeg-turbo version 3.2.2"
have=$(djpeg -version 2>&1 | head -1)
case "$have" in
  "$want"*) ;;
  *) echo "expect.sh needs djpeg from $want, and found: $have" >&2; exit 1 ;;
esac

if command -v sha256sum > /dev/null; then sum="sha256sum"; else sum="shasum -a 256"; fi

# hash <file>: the hash of djpeg's output. djpeg's own exit status is lost in the pipe, so it runs alone first
hash() {
  djpeg -rgb -ppm "$1" > "$output" 2> "$output.said" || { cat "$output.said" >&2; return 1; }
  if [ -s "$output.said" ]; then echo "djpeg warns of $1: $(cat "$output.said")" >&2; return 1; fi
  $sum "$output" | cut -d ' ' -f 1
}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
output="$work/output.ppm"

for file in *.jpg; do
  case "$file" in cmyk*|ycck*) continue ;; esac
  vector=$(hash "$file")
  scalar=$(export JSIMD_FORCENONE=1; hash "$file")
  if [ "$vector" != "$scalar" ]; then
    echo "djpeg decodes $file differently with its vector code and without" >&2
    exit 1
  fi
  printf '%s  %s\n' "$vector" "$file"
done > "$work/expected"
cp "$work/expected" expected.sha256
