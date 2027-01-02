//! THE HISTORY OF AN ENGINE'S FIGURES — while `watch events` follows a
//! Podman engine it reads, every `vcft.stats.every` seconds, what the
//! engine's containers use (`podman stats`: CPU, memory, processes) and
//! writes it into the observability store with every other figure of the
//! estate (`fndn_prim::call::obsv`, `aoex obsv write ingest`): the
//! measurement `vcft_container`, its tags `engine` and `container`, its
//! fields `cpu_percent` (of one CPU), `mem_bytes` and `pids` — the metrics
//! `vcft_container_cpu_percent`, `vcft_container_mem_bytes`,
//! `vcft_container_pids` there, drawn by the suite's dashboard.
//!
//! The setting `vcft.stats.store` says whether: `none` (the default; vcft
//! keeps no history of its own) or `obsv`. A sample the store does not take
//! is lost and said once — vcft has no second place for it. Engines that
//! are followed by their lists or by Docker's stream are not sampled.

use fndn_prim::call::obsv;
use vcft_podman::json::Stats;

fn setting(key: &str) -> Option<String> {
    vcft_lib_core::setting(&vcft_lib_core::surface::FAMILY, key).map(|v| v.trim().to_string())
}

/// The seconds between two samples; 0 = none (also where the store is none).
pub fn every() -> u64 {
    if setting("vcft.stats.store").as_deref() != Some("obsv") {
        return 0;
    }
    setting("vcft.stats.every").and_then(|v| v.parse().ok()).filter(|n| (0..=3600).contains(n)).unwrap_or(300)
}

/// What the engine's containers use now, as obsv takes it.
pub fn samples(engine: &str, at: i64, stats: &[Stats]) -> Vec<obsv::Sample> {
    stats
        .iter()
        .filter(|s| !s.name.trim().is_empty())
        .map(|s| {
            obsv::Sample::new("vcft_container", at)
                .tag("engine", engine)
                .tag("container", s.name.trim())
                .field("cpu_percent", s.cpu())
                .field("mem_bytes", s.mem_bytes().map(|b| b as f64))
                .field("pids", s.pids.trim().parse::<f64>().ok())
        })
        .collect()
}

/// Read the engine once and write it. Err = why nothing was kept (an engine
/// that is not reached is the event stream's to say: Ok).
pub fn record(engine: &vcft_podman::Engine) -> Result<(), String> {
    let Ok(stats) = engine.stats(&[]) else { return Ok(()) };
    kept(obsv::write(&samples(&engine.uri, fndn_prim::time::now_unix(), &stats)))
}

fn kept(w: obsv::Written) -> Result<(), String> {
    match w {
        obsv::Written::Stored(_) => Ok(()),
        obsv::Written::Absent(why) => Err(format!("the setting vcft.stats.store is obsv and obsv is not installed here ({why})")),
        obsv::Written::Failed(why) => Err(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: watch events
    #[test]
    fn what_the_containers_use_becomes_lines_of_the_store() {
        let st = |name: &str, cpu: &str, mem: &str, pids: &str| Stats { name: name.into(), cpu_percent: cpu.into(), mem_usage: mem.into(), pids: pids.into(), ..Stats::default() };
        let l = samples("podman:///user", 1000, &[st("web01", "12.5%", "496.6MB / 1GB", "7"), st("idle", "--", "", ""), st("", "1%", "1MB / 1GB", "1")]);
        let lines: Vec<String> = l.iter().filter_map(obsv::Sample::line).collect();
        // a container without a figure is no line; one without a name is none
        assert_eq!(lines, ["vcft_container,engine=podman:///user,container=web01 cpu_percent=12.5,mem_bytes=496600000,pids=7 1000"]);
        assert_eq!(kept(obsv::Written::Stored(1)), Ok(()));
        assert_eq!(kept(obsv::Written::Failed("no store".into())), Err("no store".into()));
        assert!(kept(obsv::Written::Absent("no aoex-obsv".into())).unwrap_err().contains("not installed here"));
    }
}
