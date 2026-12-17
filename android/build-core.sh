#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../core"
bin="${ANDROID_HOME:?run with mise exec}/ndk/28.2.13676358/toolchains/llvm/prebuilt/$(uname -s | tr '[:upper:]' '[:lower:]')-x86_64/bin"
export CGO_ENABLED=1 GOOS=android GOWORK=off
module=github.com/metacubex/mihomo
go mod download "$module"
source_dir=$(go list -m -f '{{.Dir}}' "$module")
work=$(mktemp -d)
trap 'chmod -R u+w "$work"; rm -rf "$work"' EXIT
cp go.mod go.sum "$work/"
cp -R "$source_dir" "$work/mihomo"
chmod -R u+w "$work/mihomo"
listener=listener/sing_tun/server_android.go
sed '/^func (l \*Listener) buildAndroidRules(tunOptions \*tun.Options) error {$/a\
    if tunOptions.FileDescriptor != 0 { return nil; }
' "$source_dir/$listener" > "$work/mihomo/$listener"
grep -q 'if tunOptions.FileDescriptor != 0' "$work/mihomo/$listener"
go mod edit -modfile="$work/go.mod" -replace="$module=$work/mihomo"
for abi in arm64-v8a armeabi-v7a x86_64; do
    case "$abi" in
        arm64-v8a) export GOARCH=arm64 CC="$bin/aarch64-linux-android26-clang" ;;
        armeabi-v7a) export GOARCH=arm GOARM=7 CC="$bin/armv7a-linux-androideabi26-clang" ;;
        x86_64) export GOARCH=amd64 CC="$bin/x86_64-linux-android26-clang" ;;
    esac
    lib="../android/app/build/core/$abi/libmseek.so"
    mkdir -p "$(dirname "$lib")"
    go build -modfile="$work/go.mod" -tags with_gvisor -buildmode=c-shared -trimpath \
        -ldflags="-s -w -X github.com/ipevel/MSeek/core/internal/product.Version=${APP_VERSION:-dev} -extldflags=-Wl,-z,max-page-size=16384,--pack-dyn-relocs=android" -o "$lib" ./android
    segments=$("$bin/llvm-readelf" -lW "$lib" | awk '$1 == "LOAD" { print $NF }')
    test -n "$segments"
    for alignment in $segments; do
        echo "$abi LOAD $alignment"
        [[ $alignment =~ ^0x[[:xdigit:]]+$ ]] && (( alignment >= 0x4000 )) || exit 1
    done
done
