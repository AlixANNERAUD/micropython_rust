//! `cargo test` compiles each Rust example of the documentation pages, and runs it if the page does
//! not say `no_run`. The module exists only for the documentation tests.

// The examples of `how-to/run-in-a-web-browser.md` are parts of `webassembly/example`, so they are not here.

#[doc = include_str!("../README.md")]
struct Readme;

#[doc = include_str!("../documentation/tutorials/first-script.md")]
struct FirstScript;

#[doc = include_str!("../documentation/how-to/run-on-bare-metal.md")]
struct RunOnBareMetal;

// The example runs a file, and imports a file of the same directory.
#[cfg(all(feature = "import", feature = "sys"))]
#[doc = include_str!("../documentation/how-to/import-files.md")]
struct ImportFiles;

#[cfg(feature = "files")]
#[doc = include_str!("../documentation/how-to/give-files-to-scripts.md")]
struct GiveFilesToScripts;

#[cfg(feature = "socket")]
#[doc = include_str!("../documentation/how-to/give-network-access.md")]
struct GiveNetworkAccess;

#[doc = include_str!("../documentation/how-to/write-a-module.md")]
struct WriteAModule;

#[doc = include_str!("../documentation/how-to/give-objects-to-scripts.md")]
struct GiveObjectsToScripts;

#[cfg(feature = "dynamic-modules")]
#[doc = include_str!("../documentation/how-to/load-modules-on-demand.md")]
struct LoadModulesOnDemand;

// One block has `ignore`, because it includes a file of the program.
#[cfg(feature = "bytecode")]
#[doc = include_str!("../documentation/how-to/run-bytecode.md")]
struct RunBytecode;

#[doc = include_str!("../documentation/how-to/handle-errors.md")]
struct HandleErrors;

#[doc = include_str!("../documentation/how-to/stop-a-script.md")]
struct StopAScript;

#[cfg(feature = "asyncio")]
#[doc = include_str!("../documentation/how-to/run-several-tasks.md")]
struct RunSeveralTasks;

#[cfg(all(feature = "asyncio", feature = "socket"))]
#[doc = include_str!("../documentation/how-to/use-connections-in-tasks.md")]
struct UseConnectionsInTasks;

#[cfg(feature = "interactive")]
#[doc = include_str!("../documentation/how-to/offer-a-prompt.md")]
struct OfferAPrompt;

#[doc = include_str!("../documentation/how-to/choose-heap-and-stack.md")]
struct ChooseHeapAndStack;

#[doc = include_str!("../documentation/how-to/recover-a-lost-interpreter.md")]
struct RecoverALostInterpreter;

#[doc = include_str!("../documentation/how-to/move-from-0.1-to-0.2.md")]
struct MoveToVersion02;
