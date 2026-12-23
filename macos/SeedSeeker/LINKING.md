# Rust static-library prerequisite

SwiftPM links the production engine from
`../../target/aarch64-apple-darwin/release/libshpd_seedfinder_ffi.a`.
Build it before `swift build` or `swift test`:

```sh
cargo build --release --target aarch64-apple-darwin -p shpd-seedfinder-ffi
cd macos/SeedSeeker
swift test
```

`Package.swift` links the archive by its explicit path. `CSeedFinder.h` includes the FFI crate's
handwritten header, keeping that header as the single source of truth.

## Apple frameworks

A static library does not carry its own framework list, so every app target
that links the archive names the ones its GPU backend (wgpu on Metal) needs:

| Framework | Why |
| --- | --- |
| Metal | `MTLCopyAllDevices` (macOS), `MTLCreateSystemDefaultDevice` (iOS) |
| CoreGraphics | `CGColorSpaceCreateWithName` and the colour space names |
| Foundation | `NSError` and key-value constants. Also brings CoreFoundation and libobjc |
| QuartzCore | No link-time symbol, but `CAMetalLayer` is looked up by name at run time |

`Package.swift` lists them as `linkedFramework`s, and the iOS project in all
four `OTHER_LDFLAGS` entries. After a wgpu or Rust upgrade, check the list
against what rustc reports:

```sh
cargo rustc --target aarch64-apple-darwin --target-dir /tmp/seedfinder-libs \
  -p shpd-seedfinder-ffi --crate-type staticlib -- --print native-static-libs
```
