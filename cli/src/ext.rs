//! THE SOCKET an edition registers into (open/closed split, ao-ao
//! docs/md/open-closed-split-layout.md §3a). The open binary registers
//! nothing; the enterprise edition's superset binary (cl/csmg) registers
//! the four-eyes flows on prod (the open-closed map: csmg.enterprise).

use std::collections::BTreeMap;

/// Does this call need an approval by a second person? `path` is the
/// verb-first command (`delete container`), `args` the call's arguments,
/// `labels` reads a container's labels from its engine by its URI.
pub type FourEyes = fn(path: &[String], args: &[String], labels: &dyn Fn(&str) -> Option<BTreeMap<String, String>>) -> bool;

/// What an edition adds to the command.
#[derive(Clone, Copy, Default)]
pub struct Ext {
    /// the four-eyes rule (none in the community edition: no call needs
    /// an approval of csmg's own)
    pub four_eyes: Option<FourEyes>,
}
