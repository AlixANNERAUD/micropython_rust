//! Compiles MicroPython and generates the headers that depend on the configuration.

#[path = "build/tables.rs"]
mod tables;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// Each Cargo feature. `mpconfigport.h` reads `MICROPYTHON_FEATURE_<NAME>`.
const FEATURES: [&str; 26] = [
    "IMPORT",
    "FILES",
    "FLOAT",
    "BIG_INTEGERS",
    "JSON",
    "MATH",
    "TIME",
    "SYS",
    "INPUT",
    "EXTENDED_LANGUAGE",
    "EXTENDED_METHODS",
    "RANDOM",
    "ENVIRONMENT",
    "DYNAMIC_MODULES",
    "BYTECODE",
    "STRUCT",
    "COLLECTIONS",
    "ASYNCIO",
    "ARRAY",
    "BINASCII",
    "HASHLIB",
    "HEAPQ",
    "RE",
    "INTERACTIVE",
    "SOCKET",
    "COLLECT_ALWAYS",
];

/// The files that need `interface/recursion.h`, which adds checks to their calls.
const CHECKED_SOURCES: [&str; 9] = [
    "compile.c",
    "modbuiltins.c",
    "modjson.c",
    "objarray.c",
    "objdict.c",
    "objmap.c",
    "objtuple.c",
    "objtype.c",
    "sequence.c",
];

struct Target {
    triple: String,
    architecture: String,
    /// No operating system, or WebAssembly: the crate supplies the C headers and the math library.
    bare_metal: bool,
}

fn variable(name: &str) -> String {
    env::var(name).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn feature(name: &str) -> bool {
    env::var_os(format!("CARGO_FEATURE_{name}")).is_some()
}

/// The files of `directory` with the extension `extension`, in a fixed order.
fn files(directory: &Path, extension: &str) -> Vec<PathBuf> {
    let entries =
        fs::read_dir(directory).unwrap_or_else(|error| panic!("{}: {error}", directory.display()));
    let mut paths: Vec<PathBuf> = entries
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|found| found == extension))
        .collect();
    paths.sort();
    paths
}

/// The letters of the base instruction set of a RISC-V target, such as `imafc`.
fn riscv_extensions(target: &Target) -> &str {
    let name = target.triple.split('-').next().unwrap_or_default();
    name.strip_prefix("riscv32")
        .or_else(|| name.strip_prefix("riscv64"))
        .unwrap_or_default()
}

/// MicroPython does not save some registers that a non-local jump must restore. GCC can keep the
/// C code away from them. Clang has no such option: in a Clang build, a floating-point value of
/// the C code can be wrong after a jump. The values of Rust are safe, because the C interface
/// saves these registers at each entry.
fn reserved_registers(target: &Target) -> Vec<String> {
    let range = |prefix: &str, first: u8, last: u8| {
        (first..=last)
            .map(|number| format!("-ffixed-{prefix}{number}"))
            .collect::<Vec<_>>()
    };
    match target.architecture.as_str() {
        // MicroPython saves `d8`-`d10`, which are `s16`-`s21`.
        "arm" if target.triple.ends_with("eabihf") => range("s", 22, 31),
        // Not `d15`. UPSTREAM(#12): at `-O2`, GCC 14.1 to 16.2 ignore `-ffixed-d15`.
        // They use the register and then do not save it. Add `d15` when no such GCC is in use.
        "aarch64" => range("d", 8, 14),
        "riscv32" | "riscv64" if riscv_extensions(target).contains(['f', 'g']) => {
            range("fs", 0, 11)
        }
        _ => Vec::new(),
    }
}

/// UPSTREAM(#14): `cc` selects `xtensa-esp-elf-gcc`, which compiles for a generic core:
/// big-endian, with no floating-point unit. The compiler of the core of the target gives the code
/// that fits the Rust code. A compiler that the program selects stays. Remove this function when
/// `cc` selects the compiler of the core.
fn select_xtensa_compiler(build: &mut cc::Build, target: &Target) {
    let chosen = [
        "CC".to_owned(),
        "TARGET_CC".to_owned(),
        format!("CC_{}", target.triple),
        format!("CC_{}", target.triple.replace('-', "_")),
    ];
    // This also makes `cc` tell Cargo to watch these variables.
    let generic =
        build.get_compiler().path().file_stem() == Some(std::ffi::OsStr::new("xtensa-esp-elf-gcc"));
    if generic && chosen.iter().all(|name| env::var_os(name).is_none()) {
        let core = target.triple.split('-').nth(1).unwrap_or_default();
        build.compiler(format!("xtensa-{core}-elf-gcc"));
    }
}

/// The options that all C files share. `cc` puts each function and object in its own section.
fn configure(manifest: &Path, output: &Path, target: &Target) -> cc::Build {
    let mut build = cc::Build::new();
    build
        .include(manifest.join("interface"))
        .include(manifest.join("micropython"))
        .include(output)
        .std("gnu11");
    for name in FEATURES {
        build.define(
            &format!("MICROPYTHON_FEATURE_{name}"),
            if feature(name) { "1" } else { "0" },
        );
    }
    if target.bare_metal || variable("PROFILE") == "release" {
        build.define("NDEBUG", None);
    }
    // UPSTREAM(#9): `nlr_push` returns twice, and its declaration does not say
    // so. When Clang puts a function that calls it into a function of another file, the code after
    // an exception can be wrong. `cc` adds `-flto` when Rust uses `-Clinker-plugin-lto`. The later
    // flag wins, but `CFLAGS` comes after this one: `-flto` in `CFLAGS` is not supported.
    build.flag("-fno-lto");
    // `cc` selects `-Oz` for Clang and the level `z`.
    if matches!(variable("OPT_LEVEL").as_str(), "s" | "z") {
        build.opt_level_str("s");
    }
    // UPSTREAM(#13): `cc` selects `ilp32` for a target with `f` and without `d`. Rust
    // uses `ilp32f`, and the linker refuses the mix. The later flag wins. Remove this block when
    // `cc` selects `ilp32f`.
    if target.architecture == "riscv32" && riscv_extensions(target).contains('f') {
        build.flag("-mabi=ilp32f");
    }
    if target.architecture == "xtensa" {
        select_xtensa_compiler(&mut build, target);
    }
    if target.architecture == "wasm32" {
        build
            .flag("-mexception-handling")
            .flag("-mllvm")
            .flag("-wasm-enable-sjlj")
            // `mpconfigport.h` has the reason, at `MICROPYTHON_STACK_MAXIMUM`.
            .flag("-fstack-protector-all");
    }
    let compiler = build.get_compiler();
    if compiler.is_like_clang() {
        // Only Clang reports the comparison in `MP_PARSE_NODE_IS_TOKEN_KIND`, which is correct.
        build.flag("-Wno-sign-compare");
    } else {
        for flag in reserved_registers(target) {
            build.flag(flag);
        }
        if target.architecture == "xtensa" {
            build.flag("-mlongcalls");
        }
    }
    if target.bare_metal {
        build
            .flag("-ffreestanding")
            // The headers declare all that the C code can use.
            .flag("-Werror=implicit-function-declaration")
            .include(manifest.join("interface/freestanding"));
        // Only the headers of the compiler stay. Another header of a C library is an error.
        // For WebAssembly, `compiles` reports a compiler that is not Clang or that does not run.
        if compiler.is_like_clang() || target.architecture == "wasm32" {
            build.flag("-nostdlibinc");
        } else {
            let path = compiler
                .to_command()
                .arg("-print-file-name=include")
                .output()
                .expect("the C compiler does not run");
            let path = String::from_utf8(path.stdout).expect("path of the compiler headers");
            build.flag("-nostdinc").flag("-isystem").flag(path.trim());
        }
    }
    build
}

/// Whether the C compiler can compile an empty file with the options of the build.
fn compiles(build: &cc::Build, output: &Path) -> bool {
    let source = output.join("empty.c");
    write(&source, "");
    let mut command = build.get_compiler().to_command();
    command.arg("-c").arg(&source).arg("-o");
    command.arg(output.join("empty.o"));
    command.output().is_ok_and(|result| result.status.success())
}

/// Runs the preprocessor of the C compiler on each file, on `NUM_JOBS` threads.
fn preprocess(build: &cc::Build, sources: &[PathBuf]) -> Vec<String> {
    let compiler = build.get_compiler();
    let next = AtomicUsize::new(0);
    let jobs = variable("NUM_JOBS").parse().unwrap_or(1).max(1);
    let mut outputs: Vec<(usize, String)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..jobs)
            .map(|_| {
                scope.spawn(|| {
                    let mut outputs = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(source) = sources.get(index) else {
                            return outputs;
                        };
                        let result = compiler
                            .to_command()
                            .arg("-DNO_QSTR")
                            .arg("-E")
                            .arg(source)
                            .output()
                            .expect("the C compiler does not run");
                        assert!(
                            result.status.success(),
                            "preprocessor failed on {}:\n{}",
                            source.display(),
                            String::from_utf8_lossy(&result.stderr)
                        );
                        outputs.push((index, String::from_utf8_lossy(&result.stdout).into_owned()));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("preprocessor thread"))
            .collect()
    });
    outputs.sort_by_key(|(index, _)| *index);
    outputs.into_iter().map(|(_, text)| text).collect()
}

fn write(path: &Path, text: &str) {
    fs::write(path, text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The release of MicroPython, from the build metadata of the version of this crate.
fn release() -> String {
    let version = variable("CARGO_PKG_VERSION");
    let (_, release) = version
        .split_once("+micropython.")
        .unwrap_or_else(|| panic!("no `+micropython.` in the version {version}"));
    release.to_owned()
}

/// Writes the four headers. It keeps the preprocessor output that it used, so that
/// `tools/compare-tables.sh` can give the same input to the scripts of MicroPython.
fn generate(build: &cc::Build, manifest: &Path, output: &Path, sources: &[PathBuf]) {
    let micropython = manifest.join("micropython");
    let headers = output.join("genhdr");
    fs::create_dir_all(&headers).expect("directory for the generated headers");
    // The sources include this header, so it must exist before the preprocessor runs.
    write(
        &headers.join("mpversion.h"),
        &tables::version_header(&release()),
    );

    let quoted = output.join("qstrdefs.c");
    write(
        &quoted,
        &tables::quote_qstr_definitions(&read(&micropython.join("py/qstrdefs.h"))),
    );
    let definitions = tables::unquote_qstr_definitions(&preprocess(build, &[quoted])[0]);

    let mut collected = tables::Collected::default();
    let mut relevant = String::new();
    for text in preprocess(build, sources) {
        collected.scan(&text);
        tables::keep_relevant_lines(&text, &mut relevant);
    }
    write(&headers.join("qstrdefs.preprocessed.h"), &definitions);
    write(&headers.join("sources.preprocessed.c"), &relevant);
    write(
        &headers.join("qstrdefs.generated.h"),
        &tables::qstr_header(&definitions, &collected),
    );
    write(
        &headers.join("moduledefs.h"),
        &tables::module_header(&collected),
    );
    write(
        &headers.join("root_pointers.h"),
        &tables::root_pointer_header(&collected),
    );
}

fn main() {
    // Not the whole of `micropython`, which has many files that the build does not read.
    for path in [
        "build.rs",
        "build",
        "interface",
        "micropython/py",
        "micropython/extmod",
        "micropython/lib/crypto-algorithms",
        "micropython/lib/libm",
        "micropython/lib/re1.5",
        "micropython/shared/readline",
    ] {
        println!("cargo::rerun-if-changed={path}");
    }
    let manifest = PathBuf::from(variable("CARGO_MANIFEST_DIR"));
    let output = PathBuf::from(variable("OUT_DIR"));
    let architecture = variable("CARGO_CFG_TARGET_ARCH");
    let target = Target {
        triple: variable("TARGET"),
        bare_metal: variable("CARGO_CFG_TARGET_OS") == "none" || architecture == "wasm32",
        architecture,
    };
    // `py/nlrx64.c` does not save `xmm6` to `xmm15`, which Windows x64 keeps across a call. UEFI on
    // x86_64 has the same calling convention.
    let system = variable("CARGO_CFG_TARGET_OS");
    if system == "windows" || (system == "uefi" && target.architecture == "x86_64") {
        println!(
            "cargo::error=Windows is not supported: a MicroPython exception does not restore all registers"
        );
        return;
    }
    let micropython = manifest.join("micropython");
    if !micropython.join("py/mpconfig.h").exists() {
        println!(
            "cargo::error=The MicroPython submodule is not there. Run: git submodule update --init"
        );
        return;
    }

    let mut sources = files(&micropython.join("py"), "c");
    sources.push(micropython.join("extmod/modbinascii.c"));
    sources.push(micropython.join("extmod/modhashlib.c"));
    sources.push(micropython.join("extmod/modjson.c"));
    sources.push(micropython.join("extmod/modtime.c"));
    // `interface/deque.c` includes this file and replaces its type.
    sources.retain(|path| !path.ends_with("objdeque.c"));
    sources.extend(files(&manifest.join("interface"), "c"));

    let mut build = configure(&manifest, &output, &target);
    build.flag("-Wno-unused-parameter").flag("-Wpointer-arith");
    if target.architecture == "wasm32" {
        if !compiles(&build, &output) {
            println!(
                "cargo::error=The C compiler `{}` does not compile for WebAssembly. Install Clang 19 or later with its WebAssembly target, and write its path in the environment variable CC_{}",
                build.get_compiler().path().display(),
                target.triple.replace('-', "_")
            );
            return;
        }
        // Without the options of the other files. The file has the reason. With `-flto`, the linker
        // reads the tag as a function.
        for object in cc::Build::new()
            .flag("-fno-lto")
            .file(manifest.join("interface/webassembly/tag.c"))
            .compile_intermediates()
        {
            build.object(object);
        }
    }
    generate(&build, &manifest, &output, &sources);

    if target.architecture == "wasm32" {
        // `interface/webassembly.c` has the functions with the usual names: they call these.
        let collector = micropython.join("py/gc.c");
        sources.retain(|path| *path != collector);
        for object in build
            .clone()
            .define("gc_alloc", "micropython_gc_alloc")
            .define("gc_realloc", "micropython_gc_realloc")
            .file(collector)
            .compile_intermediates()
        {
            build.object(object);
        }
    }

    // `interface/interface.c` has the two functions that these files call for a traceback.
    let tracebacks = ["py/vm.c", "py/obj.c"].map(|path| micropython.join(path));
    sources.retain(|path| !tracebacks.contains(path));
    let mut traced = build.clone();
    if feature("BYTECODE") {
        // UPSTREAM(#58): the opcode for a slice. `interface/bytecode.c` has the reason. `obj.c` does not
        // read the option.
        traced.define("MICROPY_PY_BUILTINS_SLICE", "1");
    }
    for object in traced
        .define(
            "mp_obj_exception_add_traceback",
            "micropython_add_traceback",
        )
        .define(
            "mp_obj_exception_get_traceback",
            "micropython_get_traceback",
        )
        .files(tracebacks)
        .compile_intermediates()
    {
        build.object(object);
    }

    // With `dynamic-modules`, `builtinimport.c` calls two functions of `interface/interface.c`.
    if feature("DYNAMIC_MODULES") {
        let import = micropython.join("py/builtinimport.c");
        sources.retain(|path| *path != import);
        for object in build
            .clone()
            .define("mp_module_get_builtin", "micropython_find_module")
            .define("mp_load_method_maybe", "micropython_load_path")
            .file(import)
            .compile_intermediates()
        {
            build.object(object);
        }
    }

    // `interface/port.c` has the functions that add a name. They check its number, and
    // call these functions.
    let names = micropython.join("py/qstr.c");
    sources.retain(|path| *path != names);
    let mut named = build.clone();
    named
        .define("qstr_from_str", "micropython_unused_from_str")
        .define("qstr_from_strn", "micropython_add_name")
        .define("qstr_from_strn_static", "micropython_add_static_name")
        .file(names);
    // The loader of bytecode. `mpconfigport.h` says why the other files do not have its option. With
    // `MICROPY_VFS_ROM`, names, strings and code stay in the data of the program. For all files, this
    // option needs a file system of MicroPython. `interface/bytecode.c` has the two functions.
    let mut loader = build.clone();
    if feature("BYTECODE") {
        let source = micropython.join("py/persistentcode.c");
        sources.retain(|path| *path != source);
        loader
            .define("mp_reader_try_read_rom", "micropython_checked_try_read_rom")
            .define("mp_obj_new_tuple", "micropython_checked_new_tuple")
            .file(source);
        for part in [&mut named, &mut loader] {
            part.define("MICROPY_PERSISTENT_CODE_LOAD", "1")
                .define("MICROPY_VFS_ROM", "1");
        }
    }
    for part in [named, loader] {
        for object in part.compile_intermediates() {
            build.object(object);
        }
    }

    // Include a header of `interface/` before each file.
    let include = |build: &mut cc::Build, header: &str| {
        build
            .flag("-include")
            .flag(manifest.join("interface").join(header));
    };
    // Each of these files needs its header of `interface/`, with this feature or always.
    // `MICROPY_CPYTHON_COMPAT`, which `extended-methods` sets, adds a fault to three of them.
    for (needed, source, header) in [
        (true, "map.c", "table_growth.h"),
        (true, "objarray.c", "array_checks.h"),
        // With `extended-language`, it includes `format_check.h`.
        (true, "objstr.c", "string_size.h"),
        (true, "objtuple.c", "tuple_size.h"),
        (true, "sequence.c", "repeat_size.h"),
        (
            feature("EXTENDED_METHODS"),
            "objdict.c",
            "dictionary_copy.h",
        ),
        // With `extended-methods`, it includes `star_import.h`.
        (true, "runtime.c", "arguments.h"),
        (
            feature("EXTENDED_METHODS"),
            "objstringio.c",
            "closed_string.h",
        ),
        (true, "mpprint.c", "print_width.h"),
        (true, "vstr.c", "vstr_checks.h"),
        (feature("STRUCT"), "modstruct.c", "struct_checks.h"),
        (feature("COLLECTIONS"), "objnamedtuple.c", "field_names.h"),
        // These four files share the structures of the compiler. The header has the reason.
        (true, "compile.c", "wide_counts.h"),
        (true, "emitbc.c", "wide_counts.h"),
        (true, "emitcommon.c", "wide_counts.h"),
        (true, "scope.c", "wide_counts.h"),
    ] {
        if needed {
            sources.retain(|path| !path.ends_with(source));
            let mut corrected = build.clone();
            if CHECKED_SOURCES.contains(&source) {
                include(&mut corrected, "recursion.h");
            }
            include(&mut corrected, header);
            corrected.file(micropython.join("py").join(source));
            for object in corrected.compile_intermediates() {
                build.object(object);
            }
        }
    }
    let (checked_sources, others): (Vec<_>, Vec<_>) = sources
        .iter()
        .partition(|path| CHECKED_SOURCES.iter().any(|name| path.ends_with(name)));
    let mut checked = build.clone();
    include(&mut checked, "recursion.h");
    checked.files(checked_sources);
    for object in checked.compile_intermediates() {
        build.object(object);
    }
    build.files(others);
    let assembly = manifest.join("interface/xtensa.S");
    if target.architecture == "xtensa" && assembly.exists() {
        build.file(assembly);
    }
    build.compile("micropython");

    // `lib/libm` is after the interpreter on the link line, because the interpreter calls it.
    if feature("FLOAT") {
        if target.bare_metal {
            compile_math(&manifest, &output, &target);
        } else if env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|family| family.contains("unix")) {
            println!("cargo::rustc-link-lib=m");
        }
    }
}

/// Compiles the math library of MicroPython, for a target that has no C library.
fn compile_math(manifest: &Path, output: &Path, target: &Target) {
    // There are two files for the square root. The second one needs a floating-point unit.
    let unit = target.architecture == "arm" && target.triple.ends_with("eabihf");
    let unused = if unit {
        "ef_sqrt.c"
    } else {
        "thumb_vfp_sqrtf.c"
    };
    let mut sources = files(&manifest.join("micropython/lib/libm"), "c");
    sources.retain(|path| !path.ends_with(unused));
    let mut build = configure(manifest, output, target);
    build.files(sources);
    // The code is not ours. MicroPython also disables warnings for it.
    build
        .flag("-Wno-unused-parameter")
        .flag("-Wno-sign-compare");
    build.flag_if_supported("-Wno-maybe-uninitialized");
    build.compile("micropython_math");
}
