//! THE PROVIDERS of vcft — the container engines it works with, by the
//! scheme of their endpoint URI, and the phase that builds each client
//! (docs/md/providers.md is the same table). An engine whose provider is not
//! built is registered and listed, greyed, with no containers: vcft never
//! pretends to manage what it cannot reach.

/// One provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provider {
    pub id: &'static str,
    pub title: &'static str,
    /// the URI schemes of its engines (`podman`, `docker` …)
    pub schemes: &'static [&'static str],
    /// 0 = its client is built; 1..=5 = the phase that builds it
    pub phase: u8,
}

pub const PROVIDERS: &[Provider] = &[
    Provider { id: "podman", title: "Podman", schemes: &["podman", "podman+ssh"], phase: 0 },
    Provider { id: "docker", title: "Docker Engine", schemes: &["docker"], phase: 1 },
    Provider { id: "kubernetes", title: "Kubernetes (OpenShift, OKD, K3s)", schemes: &["kubernetes", "k8s", "openshift", "okd", "k3s"], phase: 0 },
    Provider { id: "containerd", title: "containerd", schemes: &["containerd"], phase: 2 },
    Provider { id: "crio", title: "CRI-O", schemes: &["crio"], phase: 2 },
    Provider { id: "incus", title: "Incus", schemes: &["incus"], phase: 2 },
    Provider { id: "lxd", title: "LXD", schemes: &["lxd"], phase: 2 },
    Provider { id: "lxc", title: "LXC", schemes: &["lxc"], phase: 2 },
    Provider { id: "nspawn", title: "systemd-nspawn", schemes: &["nspawn"], phase: 2 },
    Provider { id: "proxmox-lxc", title: "Proxmox LXC", schemes: &["proxmox"], phase: 2 },
    Provider { id: "apptainer", title: "Apptainer / SingularityCE", schemes: &["apptainer", "sif"], phase: 2 },
    Provider { id: "wasmtime", title: "wasmtime", schemes: &["wasm"], phase: 2 },
    Provider { id: "openvz", title: "OpenVZ / Virtuozzo", schemes: &["openvz"], phase: 3 },
    Provider { id: "enroot", title: "Enroot, Charliecloud", schemes: &["enroot", "charliecloud"], phase: 3 },
];

/// The provider of an endpoint URI, by its scheme.
pub fn of(uri: &str) -> Option<&'static Provider> {
    let scheme = uri.split_once("://")?.0;
    PROVIDERS.iter().find(|p| p.schemes.contains(&scheme))
}

/// Every scheme vcft knows, for a refusal that lists them.
pub fn schemes() -> Vec<&'static str> {
    PROVIDERS.iter().flat_map(|p| p.schemes.iter().copied()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uri_names_its_provider_by_its_scheme() {
        assert_eq!(of("podman:///user/web").map(|p| (p.id, p.phase)), Some(("podman", 0)));
        assert_eq!(of("podman://h1/web").map(|p| p.id), Some("podman"));
        assert_eq!(of("docker://h1/web").map(|p| (p.id, p.phase)), Some(("docker", 1)));
        assert_eq!(of("incus://h2/default/db1").map(|p| p.phase), Some(2));
        assert_eq!(of("kubernetes://api.k8s:6443/shop/web-1/nginx").map(|p| (p.id, p.phase)), Some(("kubernetes", 0)));
        for scheme in ["k8s", "openshift", "okd", "k3s"] {
            assert_eq!(of(&format!("{scheme}://api")).map(|p| p.id), Some("kubernetes"), "{scheme}");
        }
        assert_eq!(of("nosuch://x/y"), None);
        assert_eq!(of("web"), None);
        let all = schemes();
        let mut uniq = all.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(all.len(), uniq.len(), "a scheme names one provider");
    }

    #[test]
    fn the_providers_document_lists_every_provider() {
        let doc = include_str!("../../../docs/md/providers.md");
        for p in PROVIDERS {
            let first = p.title.split(" (").next().unwrap_or(p.title).split(" / ").next().unwrap_or(p.title).split(", ").next().unwrap_or(p.title);
            assert!(doc.contains(first), "docs/md/providers.md lacks {}", p.title);
        }
    }
}
