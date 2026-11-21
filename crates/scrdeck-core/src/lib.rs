//! # ScrDeck Core
//!
//! Shared core engine for ScrDeck: protocols, QUIC dual-channel transport, mDNS discovery,
//! OS-level input injection, and universal clipboard synchronization.

pub mod clipboard;
pub mod discovery;
pub mod error;
pub mod ffi;
pub mod input;
pub mod protocol;
pub mod transport;

pub use error::{Error, Result};
pub use ffi::*;
