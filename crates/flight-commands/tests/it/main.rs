//! Integration tests of the commands: one binary for the crate.

// On the web, backends aren't Send: the page has one thread, and the Arc is only shared there
#![cfg_attr(target_arch = "wasm32", allow(clippy::arc_with_non_send_sync))]

mod session;
