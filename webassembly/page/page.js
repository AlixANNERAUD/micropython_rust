// Run the tests in the page or in a worker, or test the example. Send the results to `browser.mjs`.
import { testExample } from "./example.js";
import { runTests } from "./tests.js";

if (typeof document === "object" && location.search === "?worker") {
  new Worker("/page.js", { type: "module" });
} else {
  let results;
  try {
    results =
      location.search === "?example"
        ? await testExample()
        : await runTests(await WebAssembly.compileStreaming(fetch("/tests.wasm")));
  } catch (error) {
    results = [`FAIL ${error}`];
  }
  await fetch("/results", { method: "POST", body: results.join("\n") });
}
