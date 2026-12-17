# Native bindings

`ffi` is a Rust dependency of `nsh-bindings`, not a second shared library.
Call `open_app` before mounting the NSH UI. The first successful call installs
the process-wide app; later calls return handles to that same app. Retain the
observation while subscribed and dispatch UI updates onto the UI thread.

On Android, `android/runtime` (the `libnsh.so` the Kotlin host loads) supplies
the VPN service controller and message transport as a pair and calls the host
over JNI. On macOS supply the extension controller and
transport together, or omit both to use the bundled manager with `apple-manager`.
Timeouts are in milliseconds. Use `NotConnected` for an offline transport.

From the repository root on macOS, generate both languages from a downstream
library that calls the same native module registration function as NSH:

```sh
cargo build --locked -p nsh-bindings --example native --features foreign,apple-manager
cargo run --locked --manifest-path tools/bindgen/Cargo.toml --target-dir target/bindgen -- \
  generate --library target/debug/examples/libnative.dylib --language swift --language kotlin --out-dir target/native --no-format
```

The example is a link check, not a library to ship. CI compiles the generated
Swift with its Clang module map; the Kotlin output is generated but not compiled.

Run `cargo test -p app --lib dev_service -- --ignored` on macOS or Linux to
build `core/service` once and launch isolated Go services on temporary Unix
sockets. Set `MSEEK_DEV_SERVICE` to use an already-built executable instead.
