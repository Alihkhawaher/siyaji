//! pcbash: the Claude and Codex apps see only what they need to run (the filter, `driver/`); their agents reach the projects through
//! the `pcbash` command.
pub mod facts;
#[cfg(windows)]
pub mod filter;
#[cfg(windows)]
pub mod network;
#[cfg(windows)]
pub mod resolver;
pub mod protocol;
#[cfg(windows)]
#[path = "service/mod.rs"]
pub mod service;
