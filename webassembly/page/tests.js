// The tests, for Node and for a web browser.
import { runSuite } from "./suite.js";

// Each test has a new instance, because a trap leaves an instance in an unknown state.
export async function instantiate(module, lines = [], imports = {}) {
  const instance = await WebAssembly.instantiate(module, {
    ...imports,
    host: {
      report(pointer, length) {
        const bytes = new Uint8Array(instance.exports.memory.buffer, pointer, length);
        lines.push(new TextDecoder().decode(bytes.slice()));
      },
    },
  });
  return instance.exports;
}

// The result is one line for each test. `module` can also be a test program of the crates.
export async function runTests(module) {
  if (WebAssembly.Module.exports(module).some(({ name }) => name === "_start")) {
    return runSuite(module);
  }
  const results = [];
  const run = async (name, test) => {
    const start = performance.now();
    const lines = [name];
    let error = "";
    try {
      await test(lines);
    } catch (exception) {
      error = ` ${exception} ${lines.slice(1).join(" ").slice(0, 600)}`;
    }
    const time = Math.round(performance.now() - start);
    results.push(`${error ? "FAIL" : "PASS"} ${lines[0]} (${time} ms)${error}`);
  };
  await run("the module imports only the functions of the host", () => {
    const names = WebAssembly.Module.imports(module).map((item) => `${item.module}.${item.name}`);
    if (names.join() !== "host.report") throw new Error(names.join(" "));
  });
  const count = countTests(await instantiate(module));
  for (let index = 0; index < count; index++) {
    await run(`test ${index}`, async (lines) => {
      lines.length = 0;
      (await instantiate(module, lines)).run_test(index);
    });
  }
  await run("a call after an interrupted call", async (lines) => {
    const { interrupted, usable } = await interrupt(() => instantiate(module));
    lines[0] += `: ${interrupted} interrupted, ${usable} usable after an unwind`;
  });
  await run("a call after an error of the host in a Rust function", async () => {
    const lines = {
      push(text) {
        throw new Error(text);
      },
    };
    const session = await instantiate(module, lines);
    session.start_session();
    let message;
    try {
      session.throw_in_session();
    } catch (error) {
      message = error.message;
    }
    if (message !== "throw") throw new Error(`the wrong error: ${message}`);
    session.leave_session();
    expect(session.call_session(), STACK, "call after the error");
  });
  return results;
}

// A list that lost its tests must not pass.
export function countTests(exports) {
  const count = exports.test_count();
  if (count < 15) throw new Error(`only ${count} tests`);
  return count;
}

const OK = 0;
const STACK = 4;

function expect(actual, expected, text) {
  if (actual !== expected) throw new Error(`${text}: ${actual} instead of ${expected}`);
}

// Fill the stack of the engine, go back until `probe` can run, and then `frames` more frames. Call
// `action` there. This does not depend on the size of a frame, which the engine changes at any time.
function callWithLittleStack(frames, probe, action) {
  let count = -1;
  let result;
  const descend = () => {
    try {
      descend();
    } catch {
      // The stack is full.
    }
    if (result) return;
    if (count < 0) probe();
    if (++count === frames) {
      result = {};
      try {
        result.status = action();
      } catch (error) {
        result.error = error;
      }
    }
  };
  descend();
  return result;
}

// Interrupt a call of the module at many places. Each later call must refuse to run.
export async function interrupt(create) {
  let interrupted = 0;
  let usable = 0;
  // The engine can also change the frames of the module, so one complete call is not the end.
  for (let frames = 0, complete = 0; complete < 10; frames++) {
    const session = await create();
    session.start_session();
    expect(session.call_session(), OK, "first call");
    const { status, error } = callWithLittleStack(frames, session.is_inside, session.call_session);
    // Firefox has its own type for this error.
    if (error && !(error instanceof RangeError) && error.name !== "InternalError") throw error;
    if (!session.is_inside()) {
      complete += error ? 0 : 1;
      if (!error) expect(status, OK, `call with ${frames} frames`);
      continue;
    }
    interrupted++;
    if (frames % 2) {
      // An unwind can leave the interpreter. The next call can then run if no C code was interrupted.
      session.leave_session();
      if (session.call_session() === OK) usable++;
    } else {
      expect(session.call_session(), STACK, `call after an error with ${frames} frames`);
    }
    if (session.call_session() !== OK) session.start_session();
    expect(session.call_session(), OK, `last call after an error with ${frames} frames`);
  }
  if (interrupted < 10) throw new Error(`only ${interrupted} interrupted calls`);
  return { interrupted, usable };
}
