//! Intelligence OS: one tamper-evident ledger of evidence across CodeProof,
//! NeuralSurgeon, ComputeMesh and anything that speaks the evidence envelope,
//! with a 3-state posture, release gates and an MCP server for agents.
//!
//! See `docs/VISION.md` for the product vision and `docs/ARCHITECTURE.md` for
//! how the pieces fit.

pub mod adapters;
pub mod agent;
pub mod api;
pub mod contracts;
pub mod control;
pub mod eval;
pub mod evidence;
pub mod gateway;
pub mod ledger;
pub mod mcp;
pub mod policy;
pub mod posture;
pub mod provider;
pub mod render;
pub mod router;
pub mod spec;
pub mod train;
pub mod workspace;
