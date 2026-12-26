#[cfg(target_os = "macos")]
mod closed_terminal;
mod faked;
mod helpers;
mod host;
mod jobs;
mod local_settings;
mod project;
mod real;
mod records;
#[path = "../support/repository.rs"]
mod repository;
mod watching;
