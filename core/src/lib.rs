//! GUI-independent backend of Ultimate Toolbox Pro.
//!
//! Everything in this crate is plain Rust with no Tauri dependency, so the
//! tools can be unit-tested and reused from any front end.

pub mod files;
pub mod registry;
pub mod settings;
pub mod system;
pub mod calc_tools;
pub mod data_tools;
pub mod media_tools;
pub mod api_tools;
pub mod llm;
pub mod net_tools;
pub mod plugins;
pub mod polybuild;
pub mod productivity;
pub mod security;
pub mod system_tools;
pub mod text_tools;
pub mod util;

/// Crate version, shown in About and returned by `app_info`.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
