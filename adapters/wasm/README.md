# GuideKit WASM

A small cdylib links the repository's Rust library by path. Each module instance owns a single `guidekit::runtime::Session`. Browser code uses the same JSON commands as [the JSONL process](../../docs/protocol/cross-surface-session.md). The ABI accepts UTF-8 input, delegates to `Session::handle`, and returns UTF-8 JSON. No generated glue, WASI, socket, service or model is needed.

```js
import { wasmRuntime } from './runtime.mjs'

const runtime = await wasmRuntime(bytes) // Uint8Array, WebAssembly imports must be empty
const response = runtime.handle({ op: 'start', session_id: crypto.randomUUID(), guide, now: Date.now() })
if (!response.ok) throw Error(response.error)
const snapshot = await runtime.send({ op: 'state', now: Date.now() })
const journal = await runtime.send({ op: 'save' })
runtime.close()
```

`handle` returns the complete envelope. `send` unwraps state or journal and throws the stable error code on rejection. Serialize requests per instance. Opening a new instance is required for restore. The wrapper accepts at most 2 MiB per request. The return slice is copied synchronously before the next command. Do not retain a view into WASM memory across allocations.

## Build

Run from the repository root. If your build environment already provides the wasm32-unknown-unknown standard library, use the following commands.

```sh
# POSIX. Keep local source locations out of panic metadata.
export CARGO_ENCODED_RUSTFLAGS="$(printf '%s\037%s' "--remap-path-prefix=$HOME=host" "--remap-path-prefix=$PWD=guidekit")"
vx cargo build --manifest-path adapters/wasm/Cargo.toml --release --locked --target wasm32-unknown-unknown --target-dir adapters/wasm/target
unset CARGO_ENCODED_RUSTFLAGS
vx cargo build --locked --target-dir adapters/wasm/target/native
```

On Windows an alternative is `pwsh -NoProfile -File adapters/wasm/build.ps1 -Native`. This helper uses an existing Rust 1.98.0 MSVC toolchain. Pass its directory with `-Toolchain` if needed. It verifies the official Rust archive against the pinned SHA-256 before extraction into `.tools/`. It restores the process environment after the build and leaves the system toolchain, PATH and rustup target set unchanged. Use `-Offline` for cached rebuilds. The native binary is only needed for parity tests.

The [static distribution](../../examples/offline/README.md) packages everything into one file per lesson. Only source, build instructions and dependency locks belong in Git.

The Windows helper remaps the repository, toolchain, standard library, Cargo home and user profile for target code. If CARGO_HOME is outside the home directory on POSIX, add a matching prefix mapping. The offline builder and runtime pack reject recognizable local paths or credentials in the raw module. This check is a guardrail, not a substitute for reviewing source and artifacts. The JavaScript adapter re-exports the SDK implementation.
