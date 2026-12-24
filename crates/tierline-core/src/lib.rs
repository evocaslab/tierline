//! `tierline-core`: the pure domain of `tierline`.
//!
//! No IO, no process calls: the rules read a repo through the [`check::Checkout`] trait, which the binary
//! implements with the file system, `git` and `just`.

pub mod backlog;
pub mod budget;
pub mod check;
pub mod ci;
pub mod flow;
pub mod order;
mod pattern;
pub mod plan;
pub mod record;
pub mod release;
pub mod run;
pub mod select;
pub mod shadow;
pub mod shard;
pub mod stats;
pub mod steps;
pub mod text;
pub mod time;
mod yaml;

/// The name of the published package, as hooks and CI jobs pin it.
pub const PACKAGE: &str = "evocaslab-tierline";
