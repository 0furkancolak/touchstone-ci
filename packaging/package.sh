#!/usr/bin/env bash
# Builds the release and packs it with its licences into dist/.
# On macOS, SIGN_IDENTITY holds the name of a "Developer ID Application" certificate. Without it
# the programs get an ad-hoc signature, and macOS warns when somebody opens a downloaded copy.
set -euo pipefail
cd "$(dirname "$0")/.."

name=$(sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -1)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
target=$(rustc -vV | sed -n 's/^host: //p')
# One Mac package runs on Apple Silicon and Intel.
mac_targets=(aarch64-apple-darwin x86_64-apple-darwin)
exe=""
case "$target" in
    *-apple-darwin) target=universal-apple-darwin ;;
    *-windows-*) exe=.exe ;;
esac
folder="$name-$version-$target"
info_plist=packaging/macos/Info.plist
features=()
if [ -f "$info_plist" ]; then
    features=(--features gui)
fi

sign() {
    if [ -n "${SIGN_IDENTITY:-}" ]; then
        codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$1"
    else
        codesign --force --sign - "$1"
    fi
    codesign --verify --strict --verbose=2 "$1"
}

make_app() {
    local contents="dist/$folder/$name.app/Contents"
    mkdir -p "$contents/MacOS" "$contents/Resources"
    sed "s/@VERSION@/$version/g" "$info_plist" > "$contents/Info.plist"
    cp packaging/macos/icon.icns "$contents/Resources/icon.icns"
    cp THIRD_PARTY_LICENSES.txt LICENSE "$contents/Resources/"
    cp "$binary" "$contents/MacOS/$name"
}

# Panic messages contain source paths. Without this, the home directory of the builder is public.
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
if [ -n "$exe" ]; then
    cargo_home=$(cygpath -w "$cargo_home")
fi
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$cargo_home=/cargo"
out="${CARGO_TARGET_DIR:-target}"
if [ "$target" = universal-apple-darwin ]; then
    programs=()
    for mac_target in "${mac_targets[@]}"; do
        cargo build --release --locked --target "$mac_target" ${features[@]+"${features[@]}"}
        programs+=("$out/$mac_target/release/$name")
    done
    mkdir -p "$out/universal"
    binary="$out/universal/$name"
    lipo -create "${programs[@]}" -output "$binary"
else
    cargo build --release --locked ${features[@]+"${features[@]}"}
    binary="$out/release/$name$exe"
fi
if grep -aqF "$cargo_home/" "$binary"; then
    echo "$binary contains the path $cargo_home" >&2
    exit 1
fi

rm -rf "dist/$folder"
mkdir -p "dist/$folder"
cp "$binary" LICENSE THIRD_PARTY_LICENSES.txt README*.md CHANGELOG.md SECURITY.md "dist/$folder/"
mkdir -p "dist/$folder/docs"
cp docs/usage*.md docs/ekran*.png "dist/$folder/docs/"
mkdir -p "dist/$folder/assets/logo"
cp assets/logo/logo.svg "dist/$folder/assets/logo/"

if [ "$(uname)" = Darwin ]; then
    sign "dist/$folder/$name"
    if [ -f "$info_plist" ]; then
        make_app
        plutil -lint "dist/$folder/$name.app/Contents/Info.plist"
        sign "dist/$folder/$name.app"
    fi
    archive="$folder.zip"
    rm -f "dist/$archive"
    ditto -c -k --keepParent "dist/$folder" "dist/$archive"
elif [ -n "$exe" ]; then
    archive="$folder.zip"
    rm -f "dist/$archive"
    (cd dist && 7z a -bso0 "$archive" "$folder")
else
    archive="$folder.tar.gz"
    tar -C dist -czf "dist/$archive" "$folder"
fi
"dist/$folder/$name$exe" --version
echo "dist/$archive"
