# AGENTS.md

Guidance for contributors to this repository. `CLAUDE.md` and `GEMINI.md` are
symbolic links to this file: edit `AGENTS.md` only.

## What this repository is

Two crates let a `no_std` Rust program embed the MicroPython interpreter, with no
`unsafe` code in the program. `DESIGN.md` explains the design. This project has
no relation to the MicroPython project. The repository and its workflow logs are
public. Only the owner starts a release.

## Layout

| Path | Content |
| --- | --- |
| `crates/micropython-sys/` | The C sources, the build script and the C interface (`interface/interface.h`). |
| `crates/micropython-sys/micropython/` | Git submodule: the official MicroPython repository at one release tag. Never edit its files. |
| `crates/micropython/` | The safe API. |
| `documentation/` | The pages for users, by kind (Diataxis), and [how to update MicroPython](documentation/contributing/update-micropython.md) for contributors. `cargo test` checks the Rust examples. |
| `emulation/` | The test program for QEMU, its own workspace. |
| `fuzz/` | The `cargo-fuzz` targets, their own workspace. |
| `comparison/` | The programs that compare this crate with other projects for `documentation/explanation/alternatives.md`, their own workspace. The workflows do not build them. |
| `webassembly/` | The tests for WebAssembly, in Node and in web browsers, and an example page (`example/`), their own workspace. |
| `tools/` | Scripts that the tasks call. |

## The MicroPython submodule

After a clone, run `git submodule update --init`. Do not use `--recursive` or
`git clone --recurse-submodules`: they also fetch the 34 submodules of
MicroPython, about 1.2 GB, and the build needs none of them.

To move to another release, run `tools/update-micropython.sh <tag>`. Then run
`mise run check-micropython`. It fails if a file changed that the garbage
collector for WebAssembly depends on, and it says what you must read again.

## Rules

- Rust 2024, `rust-version = "1.85"`, `no_std`, no allocator needed. `cargo
  build` needs only Cargo and a C compiler: no Python, `make`, `bindgen` or
  network.
- Rust must not know the layout of a MicroPython structure. A non-local jump must
  never cross a Rust frame. A Rust panic must not unwind into C.
- Each `unsafe` block has a `// SAFETY:` comment that names the condition and why
  it is true. The lints `unsafe_op_in_unsafe_fn`,
  `clippy::undocumented_unsafe_blocks` and `missing_docs` are on.
- Write little code. Add no function that no test or example uses. Flash and RAM
  have priority over speed.
- Put no name, path or limit of a specific product in the code. Each limit is an
  argument, a constant with a documented default, or a Cargo feature.
- Features are off by default: `import`, `files`, `float`, `big-integers`, `json`,
  `math` (enables `float`), `time`, `sys`, `input`, `extended-language`,
  `extended-methods`, `random`, `environment`, `dynamic-modules`, `bytecode`
  (enables `dynamic-modules`), `struct`, `collections`, `asyncio` (enables `bytecode`,
  `extended-language` and `time`), `array`, `binascii`, `hashlib`,
  `heapq`, `re`, `interactive`, `socket`.
  `micropython-sys` also has `collect-always`, for tests only. Do not test with
  `--all-features`: it turns on `collect-always`.
- Code from MicroPython (MIT) keeps its notice (`NOTICE`). Copy no code from
  other projects that embed MicroPython.
- Report a memory fault of MicroPython or a crash of the fuzzer in private first:
  <https://github.com/AlixANNERAUD/micropython_rust/security/advisories/new>.
  The owner reproduces it and decides when an issue with the label `upstream`
  describes it, with our workaround.
- Mark each workaround in the code with `UPSTREAM(#number)`, the number of its
  issue. When the project corrects the fault, remove the workaround.

## Text

- Simplified Technical English: short active sentences, one idea each, the same
  term for the same concept.
- Documentation follows [Diataxis](https://diataxis.fr): a page is a tutorial, a
  how-to guide, a reference or an explanation, and does not mix them. It follows
  ASD-STE100 Simplified Technical English.
- Spell words out, also in identifiers and file names (`configuration`, not
  `config`), unless an external API imposes the short form.
- No em dash and no en dash: `grep -rnP "[\x{2013}\x{2014}]"` on your files must
  find nothing.
- Comments explain only what is not obvious.

## Commits and pull requests

- Small commits, one purpose each, with Conventional Commits titles (`feat:`,
  `fix:`, `test:`, `docs:`, `ci:`, `chore:`, `build:`). A pull request title
  follows the same format.
- Add no attribution line and no `Co-Authored-By` line.

## Commands

With [mise](https://mise.jdx.dev): `mise install`, then `mise bootstrap packages
apply` for the C compilers and the emulators. `mise tasks` lists all tasks.

| Command | Purpose |
| --- | --- |
| `mise run check` | Run before you push: format, clippy, host tests, two cross builds, MicroPython submodule. |
| `mise run test` | Host tests. Arguments go to `cargo test`. |
| `mise run test-compile-fail` | Check that the compiler refuses wrong programs, with one fixed Rust release. |
| `mise run test-all-features`, `test-stress`, `test-sanitizers` | Host tests with all features, with a collection at each allocation, with sanitizers. |
| `mise run cross-<target>`, `cross-clang` | Cross builds: `thumbv6m`, `thumbv7em`, `thumbv8m`, `riscv32imac`, `riscv32imafc`. |
| `mise run install-esp`, then `cross-esp32s3`, `cross-esp32` | Xtensa builds. |
| `mise run test-webassembly`, `test-chrome`, `test-firefox` | Run the WebAssembly tests and the tests of the crates in Node and in each browser. |
| `mise run serve-example` | Build the example page and serve it at `http://127.0.0.1:8000`. |
| `mise run test-access` | Check each access of the WebAssembly code to the MicroPython heap. |
| `mise run test-emulated` | Run the test program in QEMU: Cortex-M4F and RISC-V. |
| `mise run install-esp`, then `test-emulated-xtensa` | Run the test program in the Espressif QEMU: ESP32-S3 and ESP32. |
| `mise run fuzz` | Fuzz the interpreter. |
| `mise run fuzz-quiet` | Fuzz with no crash details in the output, for public logs. |
| `mise run measure` | Measure flash, static RAM, heap and stack. |
| `mise run compare-tables`, `check-micropython` | Check the generated tables and the commit of the MicroPython submodule. |
| `mise run check-bytecode` | Check the compiled Python files, of `asyncio` and of the bytecode tests. After a change of such a `.py` file, run `tools/compile-bytecode.sh`. |
| `mise run deny`, `msrv`, `doc`, `package`, `coverage` | Dependencies, minimum Rust version, documentation, packages, coverage. |

Cargo goes through mbx (a shared build cache). Do not run two builds in the same
target directory at the same time.

`.github/workflows/ci.yml` runs these tasks, except `fuzz` (it runs
`fuzz-quiet`), `measure`, `check` and `coverage` (`coverage.yml` runs it).

`.github/workflows/pages.yml` publishes the example page of `webassembly/example` at
<https://alixanneraud.github.io/micropython_rust/> after a push to `main` that changes the page or a crate.

## Release

The owner approves each release: the merge of the release pull request publishes
both crates.

1. `release.yml` opens or updates the pull request `chore: release v<version>`
   after each push to `main` that changes a crate. release-plz selects the version
   from the titles of the commits and from a check of the API. It writes
   `CHANGELOG.md` from these titles. A title with `!`, such as `feat!:`, is a
   breaking change.
2. Wait for the end of `release.yml` for the last push to `main`. Until then, the
   changelog can be incomplete. Then correct `CHANGELOG.md` on the branch of the
   pull request if necessary. The next push to `main` closes this pull request and
   opens a new one without your correction.
3. Approve the workflow runs of the pull request: GitHub does not start them,
   because a bot opened it. Wait for the checks.
4. Merge it with squash. Keep the title: `release.yml` publishes only for a commit
   that starts with `chore: release v`. It waits for the end of `ci.yml`, publishes
   both crates on crates.io, and creates the tag and the GitHub release.

If the publication fails, first run the failed jobs of `ci.yml` again, then those of
`release.yml`: it skips a crate that crates.io has. If a file must change, release-plz
opens no pull request, because `main` already has the new version. Then:

- If crates.io has neither crate, merge the correction in a pull request with the
  title `chore: release v<same version>`. Add the correction to `CHANGELOG.md`.
- If crates.io has one crate, also increase the version by hand: in `Cargo.toml`, in
  the dependency on `micropython-sys`, in the four `Cargo.lock` files and in
  `CHANGELOG.md`. A published version cannot change. Never move a tag.
