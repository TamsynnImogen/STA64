//! The bottom of STA64's client (ADR 0016 K3): the state that more than one of its crates reads, the order of its
//! systems, and the link to the simulation.
//!
//! No drawing, no windows or panels, no asset file formats. The owner of a piece of state keeps the systems that
//! write it.

pub mod app;
pub mod clock;
pub mod engine;
pub mod shared;
pub mod sim_link;
