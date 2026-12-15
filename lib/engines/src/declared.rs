//! THE DECLARED ENGINES — known by their scheme, registered and listed, with
//! no client in this edition; the answer says why and what there is instead.

/// The answer of a declared engine's scheme.
pub fn answer(scheme: &str) -> &'static str {
    match scheme {
        "openvz" => "OpenVZ / Virtuozzo containers (vzlist, vzctl, prlctl on the node) are declared only: their client belongs to the Enterprise edition and is not built",
        _ => "this engine is declared only: no client is built",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_declared_engine_says_why() {
        for s in ["openvz"] {
            assert!(super::answer(s).contains("declared only"), "{s}");
        }
    }
}
