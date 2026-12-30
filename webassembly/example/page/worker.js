// Load the program and run each script that the page sends.
const encoder = new TextEncoder();
const decoder = new TextDecoder();
let memory;
let source;

const bytes = (pointer, length) => new Uint8Array(memory.buffer, pointer, length);
const program = WebAssembly.instantiateStreaming(fetch("example.wasm"), {
  worker: {
    now: () => performance.now(),
    show_progress: (part) => postMessage({ progress: part }),
    write(pointer, length) {
      // The text can end in the middle of a character.
      postMessage({ output: decoder.decode(bytes(pointer, length), { stream: true }) });
    },
    read_source: (pointer, length) => bytes(pointer, length).set(source),
  },
});

onmessage = async ({ data }) => {
  try {
    const { run_script, memory: programMemory } = (await program).instance.exports;
    memory = programMemory;
    source = encoder.encode(data);
    run_script(source.length);
    postMessage({ finished: true });
  } catch (error) {
    // After an error of the engine, the program needs a new instance. The page makes a new worker.
    postMessage({ error: `${error}\n` });
  }
};
