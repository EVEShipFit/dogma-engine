//! Behaviour lock for the engine.
//!
//! Every case calculates a fit and compares the attributes against a stored
//! snapshot. The formats are locked down the same way, by what they load and
//! save.
//!
//! Run `cargo insta review` to inspect and accept changed snapshots.

#![cfg(test)]

#[macro_use]
mod harness;

mod bursts;
mod data;
mod dna;
mod eft;
mod esf;
mod esi;
mod fits;
mod import;
mod killmail;
mod link;
mod lookup;
mod modifier_cycle;
mod post_load;
mod quantity;
mod unowned_attributes;
