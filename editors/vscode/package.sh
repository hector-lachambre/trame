#!/bin/sh
# Packages the extension with the compiler inside: package.sh <VS Code target> <trame binary> [version]
set -eu
binary=$(realpath "$2")
cd "$(dirname "$0")"
rm -rf server
mkdir server
cp "$binary" server/
cp ../../LICENSE ../../NOTICE ./
# The licences that the notice points to.
for file in assets/aws/LICENSE assets/fonts/OFL.txt; do
  mkdir -p "$(dirname "$file")"
  cp "../../$file" "$file"
done
version=${3:-$(sed -n 's/^version = "\(.*\)"/\1/p' ../../Cargo.toml | head -1)}
npx vsce package "$version" --target "$1" --no-dependencies --no-git-tag-version --no-update-package-json \
  --out "trame-vscode-$1.vsix"
