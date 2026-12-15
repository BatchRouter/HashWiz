mod cli;
#[cfg(feature = "desktop")]
mod desktop;
mod duplicates;
mod files;
mod manifest;
mod work;

pub use cli::main as run_cli;
