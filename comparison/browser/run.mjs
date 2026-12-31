// Run a script with a module, and print its result: node run.mjs <module> <script>
import { readFileSync } from "node:fs";

const [file, script] = process.argv.slice(2);
const module = new WebAssembly.Module(readFileSync(file));
// The scripts do not need the functions that RustPython and Monty import from JavaScript.
const imports = {};
for (const { module: from, name } of WebAssembly.Module.imports(module)) {
  imports[from] ??= {};
  imports[from][name] = () => 0;
}
imports.host.report = (value) => console.log(value);
const { memory, space, run } = new WebAssembly.Instance(module, imports).exports;
const text = readFileSync(script);
const pointer = space(text.length);
new Uint8Array(memory.buffer, pointer, text.length).set(text);
run(pointer, text.length);
