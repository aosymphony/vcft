//! THE PROVIDERS of vcft — the container engines it works with, by the
//! scheme of their endpoint URI, and the phase that builds each client
//! (docs/md/providers.md is the same table). An engine whose provider is not
//! built is registered and listed, greyed, with no containers: vcft never
//! pretends to manage what it cannot reach.

/// THE TYPE of a container engine — what kind of container it runs. The
/// platform list and the GUI group the engines by it; a provider's manifest
/// part names it as its subclass (class container).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Oci,
    Orchestrator,
    System,
    Hpc,
    Sandboxed,
    Wasm,
    NonLinux,
}

impl Type {
    /// Every type, in the order they are shown.
    pub const ALL: &'static [Type] = &[Type::Oci, Type::Orchestrator, Type::System, Type::Hpc, Type::Sandboxed, Type::Wasm, Type::NonLinux];
    /// oci · orchestrator · system · hpc · sandboxed · wasm · non-linux
    pub fn key(self) -> &'static str {
        match self {
            Type::Oci => "oci",
            Type::Orchestrator => "orchestrator",
            Type::System => "system",
            Type::Hpc => "hpc",
            Type::Sandboxed => "sandboxed",
            Type::Wasm => "wasm",
            Type::NonLinux => "non-linux",
        }
    }
    /// The heading of its group.
    pub fn title(self) -> &'static str {
        match self {
            Type::Oci => "OCI containers",
            Type::Orchestrator => "Container orchestrators",
            Type::System => "System containers",
            Type::Hpc => "HPC and scientific",
            Type::Sandboxed => "Sandboxed",
            Type::Wasm => "WebAssembly",
            Type::NonLinux => "Non-Linux",
        }
    }
}

/// One provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provider {
    pub id: &'static str,
    pub title: &'static str,
    /// the URI schemes of its engines (`podman`, `docker` …)
    pub schemes: &'static [&'static str],
    /// 0 = its client is built; 1..=5 = the phase that builds it
    pub phase: u8,
    /// the type of container its engines run (JSON `type`)
    pub ty: Type,
}

pub const PROVIDERS: &[Provider] = &[
    Provider { id: "podman", title: "Podman", schemes: &["podman", "podman+ssh", "podman+node"], phase: 0, ty: Type::Oci },
    Provider { id: "docker", title: "Docker Engine", schemes: &["docker", "docker+ssh"], phase: 0, ty: Type::Oci },
    Provider { id: "kubernetes", title: "Kubernetes (OpenShift, OKD, K3s)", schemes: &["kubernetes", "k8s", "openshift", "okd", "k3s"], phase: 0, ty: Type::Orchestrator },
    Provider { id: "containerd", title: "containerd", schemes: &["containerd", "containerd+cri"], phase: 0, ty: Type::Oci },
    Provider { id: "crio", title: "CRI-O", schemes: &["crio"], phase: 0, ty: Type::Oci },
    Provider { id: "incus", title: "Incus", schemes: &["incus"], phase: 0, ty: Type::System },
    Provider { id: "lxd", title: "LXD", schemes: &["lxd"], phase: 0, ty: Type::System },
    Provider { id: "lxc", title: "LXC", schemes: &["lxc"], phase: 0, ty: Type::System },
    Provider { id: "nspawn", title: "systemd-nspawn", schemes: &["nspawn"], phase: 0, ty: Type::System },
    Provider { id: "proxmox-lxc", title: "Proxmox LXC", schemes: &["proxmox"], phase: 0, ty: Type::System },
    Provider { id: "apptainer", title: "Apptainer / SingularityCE", schemes: &["apptainer", "sif"], phase: 0, ty: Type::Hpc },
    Provider { id: "wasmtime", title: "wasmtime", schemes: &["wasm"], phase: 0, ty: Type::Wasm },
    Provider { id: "openvz", title: "OpenVZ / Virtuozzo", schemes: &["openvz"], phase: 3, ty: Type::System },
    Provider { id: "docker-swarm", title: "Docker Swarm", schemes: &["swarm", "swarm+ssh"], phase: 0, ty: Type::Orchestrator },
    Provider { id: "nomad", title: "Nomad", schemes: &["nomad"], phase: 0, ty: Type::Orchestrator },
    Provider { id: "enroot", title: "Enroot", schemes: &["enroot"], phase: 0, ty: Type::Hpc },
    Provider { id: "podman-hpc", title: "podman-hpc", schemes: &["podman-hpc"], phase: 0, ty: Type::Hpc },
    Provider { id: "charliecloud", title: "Charliecloud", schemes: &["charliecloud"], phase: 0, ty: Type::Hpc },
    Provider { id: "sarus", title: "Sarus", schemes: &["sarus"], phase: 0, ty: Type::Hpc },
    Provider { id: "shifter", title: "Shifter", schemes: &["shifter"], phase: 0, ty: Type::Hpc },
    Provider { id: "gvisor", title: "gVisor", schemes: &["gvisor"], phase: 0, ty: Type::Sandboxed },
    Provider { id: "kata-containers", title: "Kata Containers", schemes: &["kata"], phase: 0, ty: Type::Sandboxed },
    Provider { id: "firecracker", title: "Firecracker", schemes: &["firecracker"], phase: 0, ty: Type::Sandboxed },
    Provider { id: "wasmedge", title: "WasmEdge", schemes: &["wasmedge"], phase: 0, ty: Type::Wasm },
    Provider { id: "spin", title: "Spin", schemes: &["spin"], phase: 0, ty: Type::Wasm },
    Provider { id: "freebsd-jails", title: "FreeBSD jails", schemes: &["jail"], phase: 0, ty: Type::NonLinux },
    Provider { id: "solaris-zones", title: "Solaris / illumos zones", schemes: &["zone"], phase: 0, ty: Type::NonLinux },
    Provider { id: "windows-containers", title: "Windows containers", schemes: &["windows"], phase: 0, ty: Type::NonLinux },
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
        assert_eq!(of("docker://h1/web").map(|p| (p.id, p.phase)), Some(("docker", 0)));
        assert_eq!(of("docker+ssh://app@h1/web").map(|p| p.id), Some("docker"));
        assert_eq!(of("proxmox://pve1/pve/200").map(|p| (p.id, p.phase)), Some(("proxmox-lxc", 0)));
        assert_eq!(of("incus://h2/default/db1").map(|p| p.phase), Some(0));
        assert_eq!(of("containerd+cri:///system").map(|p| p.id), Some("containerd"));
        assert_eq!(of("openvz://n1/101").map(|p| p.phase), Some(3), "declared: no client");
        assert_eq!(of("kubernetes://api.k8s:6443/shop/web-1/nginx").map(|p| (p.id, p.phase, p.ty)), Some(("kubernetes", 0, Type::Orchestrator)));
        for scheme in ["k8s", "openshift", "okd", "k3s"] {
            assert_eq!(of(&format!("{scheme}://api")).map(|p| p.id), Some("kubernetes"), "{scheme}");
        }
        assert_eq!(of("jail://bsd1/web").map(|p| (p.id, p.phase, p.ty)), Some(("freebsd-jails", 0, Type::NonLinux)));
        assert_eq!(of("gvisor:///user/sb1").map(|p| p.ty.key()), Some("sandboxed"));
        assert_eq!(of("spin:///user/shop").map(|p| p.ty.key()), Some("wasm"));
        assert_eq!(of("nosuch://x/y"), None);
        assert_eq!(of("web"), None);
        let all = schemes();
        let mut uniq = all.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(all.len(), uniq.len(), "a scheme names one provider");
    }

    #[test]
    fn every_provider_has_its_type_and_every_type_its_heading() {
        assert_eq!(of("podman:///user").map(|p| p.ty), Some(Type::Oci));
        assert_eq!(of("proxmox://pve1").map(|p| p.ty.key()), Some("system"));
        assert_eq!(of("apptainer://h/x").map(|p| p.ty.title()), Some("HPC and scientific"));
        assert_eq!(Type::ALL.iter().map(|t| t.key()).collect::<Vec<_>>(), ["oci", "orchestrator", "system", "hpc", "sandboxed", "wasm", "non-linux"]);
    }

    #[test]
    fn the_engines_beside_podman_have_their_type() {
        let ty = |u: &str| of(u).map(|p| p.ty.key());
        assert_eq!((ty("containerd:///user"), ty("containerd+cri:///system"), ty("crio:///system")), (Some("oci"), Some("oci"), Some("oci")));
        assert_eq!((ty("incus://h"), ty("lxd://h"), ty("lxc:///user"), ty("nspawn:///system"), ty("openvz://n")), (Some("system"), Some("system"), Some("system"), Some("system"), Some("system")));
        assert_eq!((ty("apptainer:///user"), ty("enroot:///user"), ty("charliecloud:///user"), ty("wasm:///user")), (Some("hpc"), Some("hpc"), Some("hpc"), Some("wasm")));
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
