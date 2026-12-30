// Run a test program of the crates, which Cargo compiles for `wasm32-wasip1`.

const BAD_FILE = 8;
// Without this, the message of a panic is lost, because the program stops.
const ENVIRONMENT = new TextEncoder().encode("RUST_TEST_NOCAPTURE=1\0");

// The result is one line for the program, as from `runTests`, with the output after a failure.
export async function runSuite(module) {
  const decoder = new TextDecoder();
  let output = "";
  let memory;
  const view = () => new DataView(memory.buffer);
  const setSizes = (countPointer, count, sizePointer, size) => {
    view().setUint32(countPointer, count, true);
    view().setUint32(sizePointer, size, true);
    return 0;
  };
  const functions = {
    args_sizes_get: (count, size) => setSizes(count, 0, size, 0),
    args_get: () => 0,
    environ_sizes_get: (count, size) => setSizes(count, 1, size, ENVIRONMENT.length),
    environ_get(items, text) {
      view().setUint32(items, text, true);
      new Uint8Array(memory.buffer).set(ENVIRONMENT, text);
      return 0;
    },
    random_get(pointer, length) {
      crypto.getRandomValues(new Uint8Array(memory.buffer, pointer, length));
      return 0;
    },
    clock_time_get(_clock, _precision, result) {
      view().setBigUint64(result, BigInt(Math.round(performance.now() * 1e6)), true);
      return 0;
    },
    fd_write(_file, parts, count, result) {
      let total = 0;
      for (let part = parts; part < parts + count * 8; part += 8) {
        const [pointer, length] = [view().getUint32(part, true), view().getUint32(part + 4, true)];
        output += decoder.decode(new Uint8Array(memory.buffer, pointer, length), { stream: true });
        total += length;
      }
      view().setUint32(result, total, true);
      return 0;
    },
    proc_exit(code) {
      throw new Error(`exit code ${code}`);
    },
  };
  // The tests open no file.
  for (const { name } of WebAssembly.Module.imports(module)) functions[name] ??= () => BAD_FILE;
  const instance = await WebAssembly.instantiate(module, { wasi_snapshot_preview1: functions });
  memory = instance.exports.memory;
  let failure = "";
  try {
    instance.exports._start();
  } catch (error) {
    failure = `${error}\n`;
  }
  const [result, count = 0] = output.match(/^test result: ok\. (\d+) passed.*$/m) ?? ["no result"];
  // A program that lost its tests must not pass.
  return failure || count < 40 ? [`FAIL ${result}\n${failure}${output}`] : [`PASS ${result}`];
}
