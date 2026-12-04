//! # vcft's image checks
//!
//! * [`registry`] — an OCI registry: an image's manifest, its signatures, a
//!   signature put beside it; the credentials are the engine's (`podman
//!   login`), an anonymous registry is asked without;
//! * [`signature`] — what was signed and by which key, checked here, without
//!   the registry once it was read.

pub mod registry;
pub mod signature;

use aws_lc_rs::digest;

/// `sha256:<hex>` of some bytes.
pub fn sha256(b: &[u8]) -> String {
    let d = digest::digest(&digest::SHA256, b);
    format!("sha256:{}", d.as_ref().iter().map(|x| format!("{x:02x}")).collect::<String>())
}
