//! THE ENGINE REGISTRY — the container engines vcft manages, by their
//! endpoint URI, with a short name and labels (`add engine`, `remove
//! engine`, `add platform`). THEY ARE THE ESTATE INVENTORY'S ROWS of kind
//! container (family estm, `estm/platforms.yaml` in the estate store, else
//! this node's `$AO_DATA/estm`; each row carries its engine type): vcft
//! keeps no registry of its own and reads and writes them through estm's
//! library — one estate inventory, no two truths. The registry vcft kept
//! before (`<estate>/vcft/platforms.yaml`, a single node's vcft.engines.file)
//! is read as it stands until `aoex estm import registry --from vcft` takes
//! it over (or vcft's first change carries it over). Every node's own
//! Podman is a platform by itself (`podman+node://<node>/system`, the
//! daemons' account's `podman+node://<node>/user?account=<account>`). A
//! list with no its object flag is every platform — the caller's own Podman
//! (`podman:///user`) when there is none; a command given an engine's URI
//! that is not registered still reaches it (ad hoc), named after its URI.

use std::collections::BTreeMap;
use std::path::PathBuf;

use vcft_lib_core::{self as core, providers, surface::FAMILY};
use serde::{Deserialize, Serialize};

/// One registered engine.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Entry {
    pub uri: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    #[serde(default)]
    pub added: String,
    #[serde(default)]
    pub by: String,
    /// the node that reaches it (a lab on one node's address); empty = every node
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reach: String,
    /// there by itself: a node's own Podman (never written)
    #[serde(skip)]
    pub auto: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Registry {
    #[serde(default)]
    pub engines: Vec<Entry>,
    /// the nodes' own Podman engines (an estate's; never written)
    #[serde(skip)]
    pub auto: Vec<Entry>,
}

/// The registry's file: estm's `platforms.yaml` (the estate store's
/// `estm/`, else this node's `$AO_DATA/estm`).
pub fn path() -> PathBuf {
    crate::estate::estm_store().map(|s| s.platforms_file()).unwrap_or_else(|_| PathBuf::from("estm/platforms.yaml"))
}

/// The default engine: the setting vcft.engine.default.
pub fn default_engine() -> String {
    core::setting(&FAMILY, "vcft.engine.default").map(|v| v.trim().trim_end_matches('/').to_string()).filter(|v| !v.is_empty()).unwrap_or_else(|| "podman:///user".into())
}

/// An inventory row of kind container as vcft's entry.
pub fn from_platform(p: estm_lib::model::Platform) -> Entry {
    Entry { uri: p.uri, name: p.name, labels: p.labels, added: p.added, by: p.by, reach: p.reach, auto: false }
}

/// vcft's entry as an inventory row of kind container, with its engine
/// type (oci · orchestrator · system · hpc · sandboxed · wasm · non-linux).
pub fn to_platform(e: &Entry) -> estm_lib::model::Platform {
    estm_lib::model::Platform {
        uri: e.uri.clone(),
        name: e.name.clone(),
        kind: "container".into(),
        engine: provider(&e.uri).map(|p| p.ty.key().to_string()).unwrap_or_default(),
        labels: e.labels.clone(),
        reach: e.reach.clone(),
        added: e.added.clone(),
        by: e.by.clone(),
        ..estm_lib::model::Platform::default()
    }
}

/// The registry (an absent file = none registered): the inventory's rows of
/// kind container — not imported yet, the registry vcft kept before, as it
/// stands (said once) — with the nodes' own Podman engines of an estate. A
/// store named but not there is an error: no registry of its own is started
/// on the local disk.
pub fn load() -> Result<Registry, String> {
    crate::estate::store_there()?;
    let k = crate::estate::estm_store()?.platforms_of("container")?;
    if let Some(f) = &k.legacy {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| crate::ops::say(crate::msgs::OLD_REGISTRY, &[("file", &f.display().to_string())]));
    }
    let mut r = Registry { engines: k.platforms.into_iter().map(from_platform).collect(), auto: Vec::new() };
    r.auto = crate::estate::nodes().iter().flat_map(crate::estate::node_entries).filter(|a| r.engines.iter().all(|e| e.uri != a.uri)).collect();
    Ok(r)
}

/// Write the registry whole: the inventory's rows of kind container (hold
/// it first; the rows of the other families stay).
pub fn save(r: &Registry) -> Result<(), String> {
    crate::estate::store_there()?;
    let rows = r.engines.iter().filter(|e| !e.auto).map(to_platform).collect();
    crate::estate::estm_store()?.put_platforms("container", rows, &crate::events::caller())
}

/// The registry held for one change (read, change, write): estm's lock on
/// the estate's registry, kept until the value is dropped — two `add
/// engine` at once (on two nodes, or vcft beside vvft) would else each
/// write the registry they read, and one change would be lost.
pub struct Held(#[allow(dead_code)] estm_lib::registry::Held);

pub fn hold() -> Result<Held, String> {
    crate::estate::store_there()?;
    Ok(Held(crate::estate::estm_store()?.hold()?))
}

/// The short name an engine is known by when none was given: its host, or
/// `user` / `system`.
pub fn default_name(uri: &str) -> String {
    if let Some(n) = crate::estate::node_engine(uri) {
        return if n.part == "user" { format!("{}-{}", n.node, n.account) } else { format!("{}-system", n.node) };
    }
    if let Some(e) = vcft_podman::uri::engine(uri) {
        if !e.host.is_empty() {
            return e.host;
        }
    }
    uri.split_once("://").map(|(_, r)| r).unwrap_or(uri).trim_matches('/').split(['?', '/']).find(|s| !s.is_empty()).unwrap_or("").to_string()
}

impl Registry {
    pub fn find(&self, uri: &str) -> Option<&Entry> {
        self.engines.iter().chain(self.auto.iter()).find(|e| e.uri == uri)
    }
    /// Every platform: the registered ones and the nodes' own.
    pub fn all(&self) -> Vec<Entry> {
        let mut v = self.auto.clone();
        v.extend(self.engines.iter().cloned());
        v
    }
    /// The entry of an engine URI: its registration, else an ad hoc one.
    pub fn entry(&self, uri: &str) -> Entry {
        self.find(uri).cloned().unwrap_or_else(|| Entry { uri: uri.to_string(), name: default_name(uri), ..Entry::default() })
    }
    /// The engines a list reads: the registered ones, else the default engine.
    pub fn listed(&self) -> Vec<Entry> {
        if self.engines.is_empty() && self.auto.is_empty() {
            vec![self.entry(&default_engine())]
        } else {
            self.all()
        }
    }
    /// An object URI split into its engine (the longest registered URI
    /// that is its prefix, else the structural split) and the path after it.
    pub fn split(&self, uri: &str) -> Option<(Entry, String)> {
        // a node's own Podman: its engine and the path after it
        if let Some(n) = crate::estate::node_engine(uri) {
            return Some((self.entry(&n.uri), n.path));
        }
        let best = self.engines.iter().chain(self.auto.iter()).filter(|e| uri.len() > e.uri.len() + 1 && uri.starts_with(&e.uri) && uri.as_bytes()[e.uri.len()] == b'/').max_by_key(|e| e.uri.len());
        if let Some(e) = best {
            return Some((e.clone(), uri[e.uri.len() + 1..].trim_matches('/').to_string()));
        }
        if let Some(e) = self.find(uri.trim_end_matches('/')) {
            return Some((e.clone(), String::new()));
        }
        // an engine beside Podman, or a sandboxed, Wasm, HPC or non-Linux engine: its own URIs (<scheme>:///user|system, <scheme>://<host>)
        if let Some((e, p)) = vcft_engines::uri::split(uri).or_else(|| vcft_types::uri::split(uri)) {
            return Some((self.entry(&e), p));
        }
        // another provider's scheme: its engine is the scheme and authority
        if vcft_podman::uri::split(uri).is_none() {
            let (scheme, rest) = uri.split_once("://")?;
            let (auth, path) = rest.split_once('/').unwrap_or((rest, ""));
            let engine = format!("{scheme}://{auth}");
            return Some((self.entry(&engine), path.to_string()));
        }
        let (e, p) = vcft_podman::uri::split(uri)?;
        Some((self.entry(&e), p))
    }
}

/// The provider of an engine, or the scheme no provider has.
pub fn provider(uri: &str) -> Result<&'static providers::Provider, String> {
    providers::of(uri).ok_or_else(|| uri.split_once("://").map(|(s, _)| s.to_string()).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg() -> Registry {
        Registry {
            engines: vec![
                Entry { uri: "podman:///user".into(), name: "user".into(), ..Entry::default() },
                Entry { uri: "podman://h1?url=ssh://app@h1/run/user/1001/podman/podman.sock".into(), name: "h1-app".into(), ..Entry::default() },
            ],
            ..Registry::default()
        }
    }

    #[test]
    fn an_object_lies_on_its_registered_engine() {
        let r = reg();
        let (e, p) = r.split("podman:///user/web").unwrap();
        assert_eq!((e.name.as_str(), p.as_str()), ("user", "web"));
        let (e, p) = r.split("podman://h1?url=ssh://app@h1/run/user/1001/podman/podman.sock/pod/p1").unwrap();
        assert_eq!((e.name.as_str(), p.as_str()), ("h1-app", "pod/p1"), "the registered prefix decides");
        let (e, p) = r.split("podman://h9/volume/v").unwrap();
        assert_eq!((e.uri.as_str(), e.name.as_str(), p.as_str()), ("podman://h9", "h9", "volume/v"), "an unregistered engine is reached ad hoc");
        let (e, p) = r.split("docker://h2/web").unwrap();
        assert_eq!((e.uri.as_str(), p.as_str()), ("docker://h2", "web"));
        let (e, p) = r.split("podman:///user").unwrap();
        assert_eq!((e.name.as_str(), p.as_str()), ("user", ""));
    }

    // tests: list engines, show engine, add engine, remove engine
    #[test]
    fn the_registry_is_found_by_uri_and_reads_back_as_written() {
        let mut r = reg();
        assert_eq!(r.find("podman:///user").map(|e| e.name.as_str()), Some("user"));
        assert!(r.find("podman://h9").is_none());
        assert_eq!(r.listed().len(), 2, "the registered engines, not the default beside them");
        // an engine that is not registered is named by its host
        assert_eq!(r.entry("podman://h9").name, "h9");
        let back: Registry = serde_yaml::from_str(&serde_yaml::to_string(&r).unwrap()).unwrap();
        assert_eq!(back.engines, r.engines);
        // removed: gone from the list, the other stays
        r.engines.retain(|e| e.uri != "podman:///user");
        assert_eq!(r.listed().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["h1-app"]);
        assert_eq!(provider("podman://h1").unwrap().id, "podman");
        assert!(provider("nosuchscheme://x").is_err());
    }

    // tests: list engines, add engine
    #[test]
    fn default_names_are_the_host_or_the_mode() {
        assert_eq!(default_name("podman://h2"), "h2");
        assert_eq!(default_name("podman:///user"), "user");
        assert_eq!(default_name("podman:///system"), "system");
        assert_eq!(default_name("docker://h3"), "h3");
        assert_eq!(Registry::default().listed().len(), 1, "none registered: the default engine");
    }
}
