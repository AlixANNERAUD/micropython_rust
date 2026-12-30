// Run the tests in Node.
//   node node.mjs <module>
import { readFileSync } from "node:fs";
import { runTests } from "./page/tests.js";

const results = await runTests(await WebAssembly.compile(readFileSync(process.argv[2])));
console.log(results.join("\n"));
process.exitCode = results.some((line) => line.startsWith("FAIL")) ? 1 : 0;
