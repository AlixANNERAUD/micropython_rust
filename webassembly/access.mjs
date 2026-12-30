// Check each access to the MicroPython heap: none may be to a free block.
//   node access.mjs <module>                           runs the tests
//   node access.mjs <module> <minimum> <scripts>...    runs the scripts
//   node access.mjs --control <module>                 runs the tests, and must find an error
//
// Many scripts of MicroPython need a feature that is not there, and end with an exception. `minimum`
// is the number of scripts that must end without one.
//
// `wasm-opt --instrument-memory` adds a call of an import before each load and each store.
//
// Limits: the check does not see an access to a block that the allocator already used again for a new
// object, or a free block that nothing reads. A collection at each safe point (`collect-always`)
// makes both cases improbable.
import { readFileSync } from "node:fs";
import { availableParallelism } from "node:os";
import { basename } from "node:path";
import { isMainThread, parentPort, Worker, workerData } from "node:worker_threads";
import { countTests, instantiate, interrupt } from "./page/tests.js";

const BLOCK = 16;

// An instance that checks each access. `counts` has the results.
async function create(module, counts, lines = []) {
  let exports;
  let bytes = new Uint8Array();
  let words;
  let area = 0; // The index of the structure of the allocator, in words.
  const view = () => {
    if (bytes.length === 0) {
      bytes = new Uint8Array(exports.memory.buffer);
      words = new Uint32Array(exports.memory.buffer);
    }
  };
  const check = (_number, _size, offset, pointer) => {
    if (area === 0) return pointer;
    view();
    const address = (pointer >>> 0) + (offset >>> 0);
    // The table has 2 bits for each block. 0 is a free block.
    const table = words[area];
    const pool = words[area + 2];
    // The start of the pool is 0 before the end when the interpreter clears its state.
    if (pool !== 0 && address >= pool && address < words[area + 3]) {
      counts.accesses++;
      const block = Math.floor((address - pool) / BLOCK);
      if (((bytes[table + (block >> 2)] >> (2 * (block & 3))) & 3) === 0) {
        counts.errors++;
        counts.first ||= new Error("access to a free block").stack;
      }
    }
    return pointer;
  };
  const env = {};
  for (const { module: name, name: item } of WebAssembly.Module.imports(module)) {
    if (name === "env") env[item] = (_number, value) => value;
  }
  if (!("load_ptr" in env && "store_ptr" in env)) throw new Error("the module has no instrumentation");
  exports = await instantiate(module, lines, { env: { ...env, load_ptr: check, store_ptr: check } });

  // Find the fields `gc_alloc_table_start`, `gc_alloc_table_byte_len`, `gc_pool_start` and
  // `gc_pool_end` in the state of MicroPython. A wrong place gives errors in each test.
  exports.start_session();
  view();
  let index = exports.state_address() >> 2;
  const isArea = () => {
    const [table, length, start, end] = words.subarray(index, index + 4);
    return length > 0 && table + length < start && end - start === length * 4 * BLOCK;
  };
  for (let count = 0; !isArea(); count++) {
    if (count > 1000) throw new Error("the structure of the allocator is not there");
    index++;
  }
  area = index;
  return exports;
}

async function runItem(module, item) {
  const counts = { accesses: 0, errors: 0, first: "", failure: "", complete: 0 };
  const lines = [];
  try {
    if (item === "interrupt") {
      await interrupt(() => create(module, counts));
      counts.complete = 1;
    } else if (typeof item === "number") {
      (await create(module, counts, lines)).run_test(item);
      counts.complete = 1;
    } else {
      const text = readFileSync(item);
      const exports = await create(module, counts);
      const pointer = exports.allocate(text.length);
      new Uint8Array(exports.memory.buffer).set(text, pointer);
      counts.complete = exports.run_script(pointer, text.length) === 0 ? 1 : 0;
    }
  } catch (error) {
    counts.failure = `${lines.join(" ")} ${error.stack}`;
  }
  return counts;
}

if (isMainThread) {
  const isControl = process.argv[2] === "--control";
  const [path, minimum = 0, ...scripts] = process.argv.slice(isControl ? 3 : 2);
  const module = await WebAssembly.compile(readFileSync(path));
  const names = WebAssembly.Module.exports(module).map((item) => item.name);
  if (!names.includes("test_count")) throw new Error(`${path} is not the module of the tests`);
  const count = countTests(await create(module, {}));
  const items = scripts.length > 0 ? scripts : [...Array(count).keys(), "interrupt"];
  let accesses = 0;
  let errors = 0;
  let failures = 0;
  let complete = 0;
  const run = () =>
    new Promise((resolve, reject) => {
      const worker = new Worker(new URL(import.meta.url), { workerData: module });
      const next = () => {
        if (items.length === 0) {
          worker.terminate();
          resolve();
          return;
        }
        const item = items.shift();
        worker.once("message", (counts) => {
          accesses += counts.accesses;
          errors += counts.errors;
          complete += counts.complete;
          if (counts.failure) failures++;
          if (!isControl && (counts.errors > 0 || counts.failure)) {
            const name = typeof item === "string" ? basename(item) : `test ${item}`;
            console.log(`FAIL ${name}: ${counts.errors} errors ${counts.first} ${counts.failure}`);
          }
          next();
        });
        worker.postMessage(item);
      };
      worker.on("error", reject);
      next();
    });
  const total = items.length;
  await Promise.all(Array.from({ length: Math.min(4, availableParallelism()) }, run));
  console.log(
    `${total} programs, ${complete} without an exception at the end: ` +
      `${accesses} accesses to the heap, ${errors} to a free block`,
  );
  if (isControl ? errors === 0 : errors > 0 || failures > 0 || complete < minimum || accesses === 0) {
    console.log(isControl ? "FAIL the check does not find the errors of a wrong collector" : "FAIL");
    process.exitCode = 1;
  }
} else {
  parentPort.on("message", async (item) => parentPort.postMessage(await runItem(workerData, item)));
}
