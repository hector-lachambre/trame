#!/bin/sh
# Rebuilds the embedded subsets from the full Inter fonts (https://rsms.me/inter, SIL OFL 1.1).
# Usage: subset.sh <folder that holds Inter-Regular.ttf, Inter-Medium.ttf and Inter-SemiBold.ttf>
set -eu
source=$1
target=$(dirname "$0")
latin="U+0020-007E,U+00A0-017F,U+0218-021B"
signs="U+2010-2015,U+2018-201E,U+2020-2022,U+2026,U+202F,U+2030,U+2039,U+203A,U+20AC,U+2122"
arrows_and_math="U+2190-2194,U+21B3,U+2212,U+2248,U+2260,U+2264,U+2265"

subset() {
  pyftsubset "$source/Inter-$1.ttf" --output-file="$target/Inter-$1.$2" --unicodes="$latin,$signs,$arrows_and_math" \
    --layout-features=kern,mark,mkmk,ccmp,locl --name-IDs='*' --no-hinting ${3:+"$3"}
}

for weight in Regular Medium SemiBold; do
  subset "$weight" ttf
  subset "$weight" woff2 --flavor=woff2
done
