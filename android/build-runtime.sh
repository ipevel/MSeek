#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/runtime"
bin="${ANDROID_HOME:?run with mise exec}/ndk/28.2.13676358/toolchains/llvm/prebuilt/$(uname -s | tr '[:upper:]' '[:lower:]')-x86_64/bin"
export CARGO_TARGET_DIR="$PWD/../app/build/rust"
variant=${1:?expected debug or release}
features=()
profile=dist
flags="-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384 -C link-arg=-Wl,--icf=safe"
if [[ $variant == debug ]]; then
    features=(--features dev)
    profile=release
    flags="-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384"
fi
CORE_VERSION=$(awk '$1 == "replace" && $2 == "github.com/metacubex/mihomo" {print $5}' ../../core/go.mod)
export CORE_VERSION
for abi in arm64-v8a armeabi-v7a x86_64; do
    case "$abi" in
        arm64-v8a) target=aarch64-linux-android ;;
        armeabi-v7a) target=armv7-linux-androideabi ;;
        x86_64) target=x86_64-linux-android ;;
    esac
    key=${target//-/_}
    cargo_key=$(echo "$key" | tr '[:lower:]' '[:upper:]')
    compiler="$bin/${target/armv7-/armv7a-}26-clang"
    export BINDGEN_EXTRA_CLANG_ARGS="--sysroot=$bin/../sysroot --target=${target/armv7-/armv7a-}26"
    export "CC_$key=$compiler" "CXX_$key=$compiler++" "AR_$key=$bin/llvm-ar"
    export "CARGO_TARGET_${cargo_key}_LINKER=$compiler"
    export "CARGO_TARGET_${cargo_key}_RUSTFLAGS=$flags"
    cargo build --locked --profile "$profile" --target "$target" ${features[@]+"${features[@]}"}
    lib="$CARGO_TARGET_DIR/$target/$profile/libnsh.so"
    segments=$("$bin/llvm-readelf" -lW "$lib" | awk '$1 == "LOAD" { print $NF }')
    test -n "$segments"
    for alignment in $segments; do
        echo "$abi libnsh.so LOAD $alignment"
        [[ $alignment =~ ^0x[[:xdigit:]]+$ ]] && (( alignment >= 0x4000 )) || exit 1
    done
    mkdir -p "../app/build/runtime/$variant/$abi"
    cp "$lib" "../app/build/runtime/$variant/$abi/"
done
