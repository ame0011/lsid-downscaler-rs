//! LSID (Large Scale Image Downscaling) — high-quality image downscaling
//! based on co-occurrence-guided kernel filtering.
//!
//! Based on the paper:
//! "High-Quality and Large-Scale Image Downscaling for Modern Display Devices"
//! Suvrojit Mitra, G B Kevin Arjun, Sanjay Ghosh, arXiv:2510.24334v1, Oct 2025.

pub mod color;
pub mod cooccurrence;
pub mod data;
pub mod error;
pub mod filter;
pub mod geometry;
pub mod guide;
pub mod io;
pub mod lsid;

pub use data::{LinearImage, Options, Target, Timings};
pub use error::{Error, Result};
pub use lsid::downscale;
