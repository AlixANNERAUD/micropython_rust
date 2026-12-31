// Run the tests in a web browser without a window.
//   node browser.mjs <chrome|firefox> <page|worker> <module>
//   node browser.mjs <chrome|firefox> example
// CHROME and FIREFOX can give the path of the program.
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";

const TIME_LIMIT = 240; // Seconds.

const [browser, place, module] = process.argv.slice(2);
const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
const files = {
  "/index.html": "page/index.html",
  "/page.js": "page/page.js",
  "/example.js": "page/example.js",
  "/suite.js": "page/suite.js",
  "/tests.js": "page/tests.js",
};
for (const name of ["index.html", "page.js", "scripts.js", "worker.js", "example.wasm"]) {
  files[`/example/${name}`] = `example/page/${name}`;
}
const profile = mkdtempSync(join(tmpdir(), "browser-"));

const server = createServer((request, response) => {
  const path = new URL(request.url, "http://localhost").pathname;
  if (path === "/results") {
    let body = "";
    request.on("data", (data) => (body += data));
    request.on("end", () => {
      response.end();
      finish(body);
    });
    return;
  }
  const file = path === "/tests.wasm" ? module : files[path] && new URL(files[path], import.meta.url);
  if (file) {
    response.setHeader("content-type", types[extname(path)]);
    response.end(readFileSync(file));
  } else {
    response.statusCode = 404;
    response.end();
  }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));

const url = `http://127.0.0.1:${server.address().port}/index.html?${place}`;
const [program, options] =
  browser === "firefox"
    ? [process.env.FIREFOX ?? "firefox", ["--headless", "--no-remote", "--profile", profile, url]]
    : [
        process.env.CHROME ?? "chrome",
        // The page is ours. The sandbox needs rights that a build machine can refuse.
        ["--headless", "--no-sandbox", "--disable-gpu", "--no-first-run", `--user-data-dir=${profile}`, url],
      ];
const child = spawn(program, options, { stdio: "ignore" });
child.on("error", (error) => finish(`FAIL ${program}: ${error.message}`));
const timer = setTimeout(() => finish("FAIL no result in time"), TIME_LIMIT * 1000);

let finished = false;
function finish(results) {
  if (finished) return;
  finished = true;
  clearTimeout(timer);
  console.log(`${browser}, ${place}\n${results}`);
  process.exitCode = results.includes("FAIL") || !results.includes("PASS") ? 1 : 0;
  const end = () => {
    // A process of the browser can still write.
    rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    server.closeAllConnections();
    server.close();
  };
  if (child.pid === undefined || child.exitCode !== null || child.signalCode !== null) {
    end();
  } else {
    child.once("exit", end);
    child.kill();
  }
}
child.on("exit", () => finish("FAIL the browser stopped"));
