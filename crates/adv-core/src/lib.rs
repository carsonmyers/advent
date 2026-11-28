//! # adv-core
//!
//! Language-agnostic core of the adv companion. Every front end (CLI, TUI, GUI) goes through this
//! crate for project configuration, solution discovery, running solutions, judging answers and
//! persisting state. The [`provider`] module defines the contract that event providers (Advent of
//! Code, ...) implement; [`doc`] is the rich-text model they return.
//!
//! Module map: see `GUIDE.md`.

pub mod bundle;
pub mod config;
pub mod cursor;
pub mod doc;
pub mod ids;
pub mod leaderboard;
pub mod manifest;
pub mod provider;
pub mod registry;
pub mod run;
pub mod samples;
pub mod scaffold;
pub mod shape;
pub mod state;
pub mod tomledit;
mod util;
pub mod verdict;

pub use config::{Project, ProjectConfig};
pub use ids::{EventId, PartRef, PuzzleId, SolutionId};
pub use manifest::Manifest;
pub use registry::{Registry, SolutionRef};
