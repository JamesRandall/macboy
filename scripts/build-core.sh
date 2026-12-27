#!/bin/sh
# Builds the Rust core as build/lib/libboy.a (and macboy-cli).
#   scripts/build-core.sh              this Mac's architecture
#   PROFILE=quick scripts/build-core.sh  the same, in seconds, and a little slower to run
#   UNIVERSAL=1 scripts/build-core.sh  Apple silicon and Intel
set -e
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=26.0
mkdir -p build/lib build/bin
if [ -n "$UNIVERSAL" ]; then
    for t in aarch64-apple-darwin x86_64-apple-darwin; do cargo build --release --target $t -p boy-ffi -p macboy-cli; done
    lipo -create target/aarch64-apple-darwin/release/libboy.a target/x86_64-apple-darwin/release/libboy.a -output build/lib/libboy.new
    lipo -create target/aarch64-apple-darwin/release/macboy-cli target/x86_64-apple-darwin/release/macboy-cli -output build/bin/macboy-cli
else
    PROFILE=${PROFILE:-release}
    cargo build --profile "$PROFILE" -p boy-ffi -p macboy-cli
    cp "target/$PROFILE/libboy.a" build/lib/libboy.new
    cp "target/$PROFILE/macboy-cli" build/bin/
fi
# SwiftPM doesn't notice when a library it links changes, so make it link again.
if cmp -s build/lib/libboy.new build/lib/libboy.a; then
    rm build/lib/libboy.new
else
    mv build/lib/libboy.new build/lib/libboy.a
    rm -f .build/out/Products/*/MacBoy .build/out/Products/*/macboy-mcp
    rm -rf .build/out/Products/*/*.xctest
fi
