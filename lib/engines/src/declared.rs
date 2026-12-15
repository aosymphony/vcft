//! THE DECLARED ENGINES — known by their scheme, registered and listed, with
//! no client in this edition; the answer says why and what there is instead.

/// The answer of a declared engine's scheme.
pub fn answer(scheme: &str) -> &'static str {
    match scheme {
        "openvz" => "OpenVZ / Virtuozzo containers (vzlist, vzctl, prlctl on the node) are declared only: their client belongs to the Enterprise edition and is not built",
        "charliecloud" => "Charliecloud has no engine to ask: ch-run starts a container as a process of its job and nothing lists running ones — declared only",
        _ => "this engine is declared only: no client is built",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_declared_engine_says_why() {
        for s in ["openvz", "charliecloud"] {
            assert!(super::answer(s).contains("declared only"), "{s}");
        }
    }
}
