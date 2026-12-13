//! Every integration test of this crate, in one binary: each file beside this
//! one is a module of it. Each binary links every dependency again, so one
//! per file cost the disk and the linker that much again. A new file is named
//! here, or the platform's `tests/source.rs` says it never runs.

mod alias_178;
mod company;
mod depth_178;
mod page_178;
mod rules;
mod skills_178;
mod survey_178;
