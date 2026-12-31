# How to run scripts in a web browser

This page shows how to run Python scripts in a web page, with the example of the repository:
[`webassembly/example`](../../webassembly/example). To see the result first,
[open the example in your browser](https://alixanneraud.github.io/micropython_rust/). The example runs the interpreter
in a Web Worker, because a page cannot answer while a script runs in it.

The tests run in Node, Chrome and Firefox. **Safari is not tested.**

## 1. Get the tools

You need:

- Rust 1.85 or later, with the WebAssembly target: `rustup target add wasm32-unknown-unknown`;
- Clang 19 or later, with its WebAssembly target. GCC does not work.

The build runs `clang`. To use another compiler, set `CC_wasm32_unknown_unknown`, for example to `clang-19`. The build
needs no C library, no `RUSTFLAGS`, no Cargo configuration, no npm package and no `wasm-bindgen`.

## 2. Run the example

```sh
git clone https://github.com/AlixANNERAUD/micropython_rust
cd micropython_rust
git submodule update --init
cd webassembly
cargo build --release --target wasm32-unknown-unknown -p example
cp target/wasm32-unknown-unknown/release/example.wasm example/page/
python3 -m http.server 8000 --bind 127.0.0.1 --directory example/page
```

Open `http://127.0.0.1:8000` and click **Run**. The page shows `The total is 299995`.

A server must send the module with the type `application/wasm`, because `instantiateStreaming` needs it. The server of
Python does this.

## 3. Make your own program

Copy the folder `webassembly/example` to your project. In its `Cargo.toml`, use the published crate, and add the
release profile:

```toml
[dependencies]
micropython = { version = "0.3", features = ["big-integers", "extended-language", "json", "math"] }

[profile.release]
opt-level = "s"
lto = true
```

Then build in that folder, copy the module beside the page, and serve the page:

```sh
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/example.wasm page/
python3 -m http.server 8000 --bind 127.0.0.1 --directory page
```

The file `page/scripts.js` contains the scripts that the page offers. Remove the features that your scripts do not
need: see [the features](../reference/features.md).

The program declares the functions that JavaScript supplies, and it exports one function. These declarations are the
only `unsafe` code. To give scripts functions of your page, see the module `page` of the example and
[how to write a module in Rust](write-a-module.md).

## 4. Set the limits of a script

The program, `src/lib.rs`, stops a script after 5 seconds or 20,000 bytes of output:

```rust,ignore
/// In milliseconds.
const TIME_LIMIT: f64 = 5000.0;

/// In bytes. The page becomes slow when a script prints without an end.
const OUTPUT_LIMIT: usize = 20_000;
```

```rust,ignore
    fn poll(&mut self) -> Control {
        if now() < self.end && self.output < OUTPUT_LIMIT {
            Control::Continue
        } else {
            Control::Stop
        }
    }
```

It also sets the largest stack that has an effect on WebAssembly. The default of 8 KB permits few nested calls: see
[the limits for WebAssembly](../reference/limits.md#webassembly).

```rust,ignore
    let limits = Limits {
        // The largest limit that has an effect on WebAssembly.
        stack: 48 * 1024,
        ..Limits::default()
    };
```

With the feature `time`, `Host::sleep` must block. A worker can do this with `Atomics.wait`, which needs a
`SharedArrayBuffer` and the headers for cross-origin isolation. This is not tried.

## 5. Stop a script that does not end

The example uses two methods:

- **Limits in `poll`.** `Host::poll` gives `Control::Stop`, and the script ends with `Error::Abort`. The program
  stays usable. `poll` cannot receive a message of the page, because the worker is busy. One long operation in C does
  not call `poll`.
- **`worker.terminate()` in the page.** The button **Stop** does this. It stops the script at any place. The page then
  makes a new worker, which does not have the state of Python.

```js
// This stops a script at any place, also in a long operation in C.
function replaceWorker() {
  worker.terminate();
  startWorker();
}
```

## 6. Handle an error of the worker

After a `RangeError`, a trap or a panic of Rust, the module needs a new instance. The handler of `worker.js` catches the
error, because an error in an `async` handler does not cause the event `error` of the worker:

```js
  } catch (error) {
    // After an error of the engine, the program needs a new instance. The page makes a new worker.
    postMessage({ error: `${error}\n` });
  }
```

`page.js` then makes a new worker. It also handles the event `error`, for an error outside that handler, for example a
`worker.js` that does not load:

```js
  worker.onerror = () => {
    output.append("The worker stopped with an error.\n");
    setRunning(false);
  };
```
