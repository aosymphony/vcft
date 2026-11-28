//! THE SHAPES OF A NODE — what podman answered on ao02 as the daemons'
//! account (aoadm, its own rootless Podman: the quadlets ao-greptime and
//! ao-collabora), recorded 2026-11-26 read-only (`podman ps -a`, `podman
//! container inspect` without its Config, `podman stats --no-stream`; the
//! images' long labels cut): the container table's fields are read from
//! them as they come.

use vcft_podman::json;

const PS: &str = include_str!("fixtures/ao02-aoadm-ps.json");
const INSPECT: &str = include_str!("fixtures/ao02-aoadm-inspect.json");
const STATS: &str = include_str!("fixtures/ao02-aoadm-stats.json");

// tests: list containers
#[test]
fn a_nodes_quadlets_are_read_with_their_start_digest_limits_and_use() {
    let cs = json::containers(PS).unwrap();
    assert_eq!(cs.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["ao-greptime", "ao-collabora"]);
    let g = &cs[0];
    assert_eq!(g.state, "running");
    assert!(g.started_at > 1_700_000_000, "the start as seconds since the epoch: {}", g.started_at);
    assert!(g.image.contains("@sha256:a10181273b94"), "the image by its digest: {}", g.image);
    assert_eq!(g.labels.get("PODMAN_SYSTEMD_UNIT").map(String::as_str), Some("ao-greptime.service"));
    assert_eq!(g.ports, ["127.0.0.1:4000->4000/tcp"]);
    // one inspect of them all: no limit set on either (the table says none)
    let ds = json::details(INSPECT).unwrap();
    assert_eq!(ds.len(), 2);
    assert_eq!(ds[0].image_digest, "sha256:a10181273b9400a30fbad6f5043b3d08e388c7d4ee30a7570e5f0241496e9ee1");
    assert!(ds.iter().all(|d| d.memory_bytes == 0 && d.cpus() == 0.0));
    // one stats of the running ones: by the short id, the use in numbers
    let st = json::stats(STATS).unwrap();
    let gs = st.iter().find(|s| s.name == "ao-greptime").unwrap();
    assert!(g.id.starts_with(&gs.id));
    assert!(gs.cpu().is_some_and(|c| c >= 0.0));
    assert!(gs.mem_bytes().is_some_and(|m| m > 100_000_000), "{:?}", gs.mem_usage);
    assert_eq!(json::podman_bytes("496.6MB"), Some(496_600_000));
    assert_eq!(json::podman_bytes("1.5GiB"), Some(1_610_612_736));
    assert_eq!(json::podman_bytes("0B"), Some(0));
    assert_eq!(json::podman_bytes("x"), None);
}
