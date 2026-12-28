#!/usr/bin/env bash
# Build the Windows x64 download from Linux. Keep MSYS2 entirely in the build cache.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
target=x86_64-pc-windows-gnu
cache=${NEARSIDE_CACHE:-"$repo/artifacts/windows-cache"}
mkdir -p "$cache"/{packages,sources} "$repo/artifacts"
cd "$cache"

while read -r hash file; do
    case "$file" in
        uxplay.tar.gz) url=https://codeload.github.com/FDH2/UxPlay/tar.gz/026f9ba0a59d41002958e32f594c50d4be12c687 ;;
        ffmpeg-*) url="https://ffmpeg.org/releases/$file" ;;
        packages/*) url="https://repo.msys2.org/mingw/ucrt64/${file##*/}" ;;
        sources/*) url="https://repo.msys2.org/mingw/$file" ;;
        rust-alloc-no-stdlib) url=https://raw.githubusercontent.com/dropbox/rust-alloc-no-stdlib/0a81fd6928ea3b33c8cd484aa4575d50ffb98012/LICENSE ;;
        webview2-rs) url=https://raw.githubusercontent.com/wravery/webview2-rs/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE ;;
        *) exit 1 ;;
    esac
    if [[ ! -f "$file" ]]; then
        curl --fail --location --retry 3 --output "$file.part" "$url"
        mv "$file.part" "$file"
    fi
    echo "$hash  $file" | sha256sum --check
done < "$here/inputs.sha256"

# Never mix an old SDK or extra plugins into a new release.
work=$(mktemp -d "$PWD/build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
while read -r _ file; do
    if [[ $file == packages/* ]]; then tar -xf "../$file" ucrt64; fi
done < "$here/inputs.sha256"
mkdir UxPlay
tar -xf ../uxplay.tar.gz -C UxPlay --strip-components=1
patch --batch --fuzz=0 -p1 -d UxPlay < "$here/uxplay.patch"
tar -xf ../ffmpeg-9.1.tar.xz
# Only opt-in CI builds reuse compiled receiver binaries. Always extract a clean
# SDK and sources for notices, and verify imports and installer contents below.
receiver=../receiver.tar
if [[ ${NEARSIDE_CACHE_RECEIVER:-0} == 1 && -f $receiver ]]; then
    sha256sum --check ../receiver.sha256
    tar -xf "$receiver"
    echo "Restored compiled UxPlay and FFmpeg"
else
    # Upstream uses Windows header casing on a case-sensitive build host.
    echo '#include <windows.h>' > ucrt64/include/Windows.h
    echo '#include <wincrypt.h>' > ucrt64/include/Wincrypt.h
    prefix=$PWD/ucrt64
    PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig" PKG_CONFIG_SYSROOT_DIR="$PWD" \
    cmake -S UxPlay -B ux -DCMAKE_BUILD_TYPE=Release -DCMAKE_SYSTEM_NAME=Windows \
        -DCMAKE_SYSTEM_PROCESSOR=x86_64 -DNO_MARCH_NATIVE=ON \
        -DCMAKE_C_COMPILER=x86_64-w64-mingw32-gcc -DCMAKE_CXX_COMPILER=x86_64-w64-mingw32-g++ \
        -DCMAKE_C_FLAGS=-mcrtdll=ucrt -DCMAKE_CXX_FLAGS=-mcrtdll=ucrt \
        -DCMAKE_FIND_ROOT_PATH="$prefix" -DCMAKE_FIND_ROOT_PATH_MODE_LIBRARY=ONLY \
        -DCMAKE_FIND_ROOT_PATH_MODE_INCLUDE=ONLY -DOPENSSL_ROOT_DIR="$prefix" \
        -DOPENSSL_CRYPTO_LIBRARY="$prefix/lib/libcrypto.dll.a" \
        -DOPENSSL_SSL_LIBRARY="$prefix/lib/libssl.dll.a"
    cmake --build ux -j2
    x86_64-w64-mingw32-strip ux/uxplay.exe

    (
        cd ffmpeg-9.1
        ./configure --arch=x86_64 --target-os=mingw32 --cross-prefix=x86_64-w64-mingw32- \
            --enable-cross-compile --extra-cflags=-mcrtdll=ucrt --extra-ldflags=-mcrtdll=ucrt \
            --disable-everything --disable-autodetect --enable-shared --disable-static \
            --disable-doc --disable-programs --disable-debug --disable-avdevice --disable-network \
            --enable-decoder=aac,aac_latm,alac,h264 --enable-parser=aac,aac_latm,h264 \
            --enable-bsf=h264_mp4toannexb,extract_extradata
        make -j3
    )
    if [[ ${NEARSIDE_CACHE_RECEIVER:-0} == 1 ]]; then
        tar -cf "$receiver" ux/uxplay.exe ffmpeg-9.1/lib*/*-[0-9]*.dll
        sha256sum "$receiver" > ../receiver.sha256
    fi
fi
(
    cd "$repo"
    npm run build
    cd src-tauri
    cargo build --locked --release --target "$target" --features custom-protocol -j2
)
python3 "$here/package.py"
