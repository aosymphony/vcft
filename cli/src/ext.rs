//! THE SOCKET an edition registers into (open/closed split, ao-ao
//! docs/md/open-closed-split-layout.md §3a). The open binary registers
//! nothing; the enterprise edition's superset binary (cl/vcft) registers
//! what refuses a start by an image rule, and the list of an image's packages
//! (the open-closed map: vcft.enterprise).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::ops::{Ctx, Done};

/// Does this call need an approval by a second person? `path` is the
/// verb-first command (`delete container`), `args` the call's arguments,
/// `labels` reads a container's labels from its engine by its URI.
pub type FourEyes = fn(path: &[String], args: &[String], labels: &dyn Fn(&str) -> Option<BTreeMap<String, String>>) -> bool;

/// What an image lacks that its rule wants, and what the rule says of it.
pub struct Lack {
    /// the sentence for the user
    pub text: String,
    /// refuse · warn
    pub action: String,
}

/// Why a container does not start, if it must not. Without one every lack is
/// a warning.
pub type ImageGate = fn(&[Lack]) -> Option<String>;

/// A command's implementation: its context and its its object flag.
pub type Act = fn(&Ctx, Option<&String>) -> Done;

static EXT: OnceLock<Ext> = OnceLock::new();

/// What this process's edition registered.
pub fn registered() -> Ext {
    EXT.get().copied().unwrap_or_default()
}

pub(crate) fn register(e: Ext) {
    let _ = EXT.set(e);
}

/// What an edition adds to the command.
#[derive(Clone, Copy, Default)]
pub struct Ext {
    /// the four-eyes rule (none in the community edition: no call needs
    /// an approval of vcft's own)
    pub four_eyes: Option<FourEyes>,
    /// refuses a start by an image rule
    pub image_gate: Option<ImageGate>,
    /// `show sbom`
    pub sbom: Option<Act>,
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: show sbom
    #[test]
    fn the_open_edition_registers_nothing() {
        let e = registered();
        assert!(e.four_eyes.is_none() && e.image_gate.is_none() && e.sbom.is_none());
    }
}
