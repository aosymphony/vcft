//! THE BASE-IMAGE CATALOGUE — the official base images `create image
//! --source base:<name>` pulls: each a registry, a repository and a tag of
//! its publisher's own registry or Docker's official library. A tag moves;
//! its digest is resolved at the pull and verified, never written here
//! (docs/md/images.md).

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Base {
    /// the catalogue's name (`base:<name>`)
    pub name: &'static str,
    pub title: &'static str,
    /// the distribution (`ubuntu`, `debian` …)
    pub family: &'static str,
    pub registry: &'static str,
    pub repository: &'static str,
    pub tag: &'static str,
}

impl Base {
    /// `registry/repository:tag`
    pub fn reference(&self) -> String {
        format!("{}/{}:{}", self.registry, self.repository, self.tag)
    }
}

pub const CATALOG: &[Base] = &[
    Base { name: "ubuntu-24.04", title: "Ubuntu 24.04 LTS (Noble Numbat)", family: "ubuntu", registry: "docker.io", repository: "library/ubuntu", tag: "24.04" },
    Base { name: "ubuntu-22.04", title: "Ubuntu 22.04 LTS (Jammy Jellyfish)", family: "ubuntu", registry: "docker.io", repository: "library/ubuntu", tag: "22.04" },
    Base { name: "debian-12", title: "Debian 12 (bookworm)", family: "debian", registry: "docker.io", repository: "library/debian", tag: "12" },
    Base { name: "debian-12-slim", title: "Debian 12, the slim variant", family: "debian", registry: "docker.io", repository: "library/debian", tag: "12-slim" },
    Base { name: "alpine-3", title: "Alpine Linux 3, its newest release", family: "alpine", registry: "docker.io", repository: "library/alpine", tag: "3" },
    Base { name: "fedora-42", title: "Fedora 42", family: "fedora", registry: "registry.fedoraproject.org", repository: "fedora", tag: "42" },
    Base { name: "rockylinux-9", title: "Rocky Linux 9", family: "rockylinux", registry: "quay.io", repository: "rockylinux/rockylinux", tag: "9" },
    Base { name: "almalinux-9", title: "AlmaLinux OS 9", family: "almalinux", registry: "docker.io", repository: "library/almalinux", tag: "9" },
    Base { name: "opensuse-leap-15.6", title: "openSUSE Leap 15.6", family: "opensuse", registry: "registry.opensuse.org", repository: "opensuse/leap", tag: "15.6" },
];

/// A catalogue entry by its name (`ubuntu-24.04`, also `base:ubuntu-24.04`).
pub fn find(name: &str) -> Option<&'static Base> {
    let n = name.trim().strip_prefix("base:").unwrap_or(name.trim());
    CATALOG.iter().find(|b| b.name == n)
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: list base-images
    #[test]
    fn the_catalogue_names_each_once_and_its_reference_is_full() {
        let mut names: Vec<&str> = CATALOG.iter().map(|b| b.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), CATALOG.len());
        assert_eq!(find("base:ubuntu-24.04").map(|b| b.reference()), Some("docker.io/library/ubuntu:24.04".into()));
        for b in CATALOG {
            assert_eq!(crate::uri::full_reference(&b.reference()), b.reference(), "{} is written out in full", b.name);
        }
        for f in ["ubuntu", "debian", "alpine", "fedora", "rockylinux", "almalinux", "opensuse"] {
            assert!(CATALOG.iter().any(|b| b.family == f), "{f}");
        }
    }

    #[test]
    fn the_providers_document_lists_the_catalogue() {
        let doc = include_str!("../../../docs/md/providers.md");
        for b in CATALOG {
            assert!(doc.contains(&format!("| `{}` | `{}` |", b.name, b.reference())), "providers.md lacks {}", b.name);
        }
    }
}
