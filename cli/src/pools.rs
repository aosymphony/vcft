//! THE SUITE'S RESOURCE POOLS WHERE vcft MAKES OR DELETES A CONTAINER
//! (`create container`, `run container`, `delete container`): the
//! container's label `pool=<name>` names its pool. Its share is taken
//! before anything is pulled or made — refused above a limit, by the
//! suite's own sentence —, held when the container is there and given back
//! when it was not made or is deleted (`vvft_failover::pools`, `aoex vift
//! reserve share`). What is counted are its limits (`--cpus`, `--memory`, the
//! command's defaults where they are left out); a container with no limit at
//! all is refused: what has no limit cannot be counted. A part of a
//! CPU counts as a whole one. A dry run asks nothing and holds nothing.

use vvft_failover::pools::{self, Taken};

use crate::container::Spec;
use crate::ops::{bad, refuse, say, Ctx};

fn uri(target: Option<&String>) -> Option<String> {
    target.map(|t| t.trim().trim_end_matches('/').to_string()).filter(|t| !t.is_empty())
}

/// What a container's limits take of a pool: whole vCPUs (a part counts as
/// one) and MiB.
pub fn amounts(cpus: &str, memory: &str) -> (Option<u64>, Option<u64>) {
    (cpus.trim().parse::<f64>().ok().filter(|c| *c > 0.0).map(|c| c.ceil() as u64), crate::out::size_kib(memory.trim()).ok().map(|k| k.div_ceil(1024)))
}

/// `create container`, `run container`: its share of the pool its labels name.
pub fn new_one(ctx: &Ctx, target: Option<&String>, spec: &Spec) -> Result<Option<Taken>, u8> {
    let Some(t) = uri(target).filter(|_| !ctx.dry) else { return Ok(None) };
    let pool = crate::out::labels(&spec.labels).ok().map(|l| pools::pool_of(&l.into_iter().collect())).unwrap_or_default();
    let (cpus, memory_mib) = amounts(spec.cpus.map_or("", |c| c), spec.memory.map_or("", |m| m));
    if !pool.is_empty() && (cpus.is_none() || memory_mib.is_none()) {
        return Err(bad("label", &format!("pool={pool}"), "a container in a pool needs --cpus and --memory: what has no limit cannot be counted"));
    }
    pools::reserve(&t, "container", &pool, cpus, memory_mib, None).map_err(|e| refuse(ctx, &t, &e))
}

/// How the create ended. A share that could not be settled stays reserved:
/// said, and `aoex vift check pools` names it.
pub fn settled(taken: &Option<Taken>, made: bool) {
    if let (Some(t), Err(e)) = (taken, pools::settle(taken, "container", made)) {
        say(crate::msgs::SUMMARY, &[("target", &t.workload), ("summary", &format!("its share of the pool {} stays reserved ({e}) — `aoex vift check pools`", t.pool))]);
    }
}

/// `delete container`: its share is given back.
pub fn deleted(ctx: &Ctx, target: Option<&String>) {
    let Some(t) = uri(target).filter(|_| !ctx.dry) else { return };
    if let Err(e) = pools::release(&t) {
        say(crate::msgs::SUMMARY, &[("target", &t), ("summary", &format!("its share of a pool is not given back ({e}) — `aoex vift release share --workload {t}`"))]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: create container
    #[test]
    fn a_part_of_a_cpu_counts_as_a_whole_one_and_no_limit_is_no_amount() {
        assert_eq!(amounts("1.5", "512MiB"), (Some(2), Some(512)));
        assert_eq!(amounts("0.25", "1GiB"), (Some(1), Some(1024)));
        assert_eq!(amounts("", ""), (None, None));
    }
}
