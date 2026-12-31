// Use the example page as a person does. The result is one line for each test.
export async function testExample() {
  const frame = document.createElement("iframe");
  frame.src = "/example/index.html";
  document.body.append(frame);
  await new Promise((resolve) => (frame.onload = resolve));
  const element = (name) => frame.contentDocument.getElementById(name);

  const wait = async (condition) => {
    for (const start = performance.now(); !condition(); ) {
      if (performance.now() - start > 30_000) throw new Error("no result in time");
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
  };
  const run = async (expected) => {
    element("run").click();
    if (!element("run").disabled) throw new Error("the script does not run");
    await wait(() => !element("run").disabled);
    if (!element("output").textContent.includes(expected)) throw new Error(`not "${expected}"`);
  };
  const examples = {
    "Call a Rust function": "The total is 299995\n",
    "Draw the Mandelbrot set": "@@@@@@@@",
    "Calculate with large integers": "10! = 3628800\n",
    "Use classes, generators and JSON": "\nTrue\n",
    "Raise an exception": "ZeroDivisionError: divide by zero\n",
    "Run without an end": "the program stopped the script",
  };
  const tests = {
    "the script of the page when it opens": () => run("The total is 299995\n"),
    "each script that the page offers": async () => {
      const names = [...element("script").options].map((option) => option.value);
      if (names.join() !== Object.keys(examples).join()) throw new Error("other scripts");
      for (const name of names) {
        element("script").value = name;
        element("script").dispatchEvent(new Event("change"));
        await run(examples[name]);
      }
    },
    "the progress": async () => {
      element("source").value = "import page\npage.progress(1)\nprint('end')";
      await run("end\n");
      if (element("progress").value !== 1) throw new Error("the progress is not complete");
    },
    "an exception": async () => {
      element("source").value = "print('é')\nmissing";
      await run("é\nTraceback (most recent call last):\n");
    },
    "a script that does not end": async () => {
      element("source").value = "while True: pass";
      await run("the program stopped the script");
    },
    "a script that prints without an end": async () => {
      element("source").value = "while True: print('text')";
      await run("the program stopped the script");
      if (element("output").textContent.length > 21_000) throw new Error("too much output");
    },
    "the button that stops a script": async () => {
      element("source").value = "print('start')\nwhile True: pass";
      element("run").click();
      await wait(() => element("output").textContent === "start\n");
      element("stop").click();
      element("source").value = "print('a new worker')";
      await run("a new worker\n");
      if (element("output").textContent !== "a new worker\n") throw new Error("the old one runs");
    },
  };
  const results = [];
  for (const [name, test] of Object.entries(tests)) {
    try {
      await test();
      results.push(`PASS ${name}`);
    } catch (error) {
      results.push(`FAIL ${name}: ${error}: ${element("output").textContent}`);
    }
  }
  return results;
}
