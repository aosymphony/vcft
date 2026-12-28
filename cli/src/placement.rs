//! THE SUITE'S PLACEMENT RULES WHERE vcft MAKES OR MOVES A CONTAINER OR A
//! POD (`create container`, `run container`, `migrate container`, `migrate pod`; a failover holds them by the copy in
//! the failover state): a host a must rule forbids is refused, what a should
//! rule would have otherwise is said (`vvft_failover::rules::Known`). Where
//! everything runs is the estate inventory's.

use vvft_failover::rules::{self, Known, Placed};

use crate::ops::{refuse, say, Ctx, Done};

/// The rules in force; without one nothing more is read. A pod is one
/// workload, as the suite counts it: `<engine>/pod/<name>`.
pub fn known() -> Known {
    rules::known(|| {
        let i = crate::estate::estm_store()?.inventory().0;
        let at = |uri: &str, node: &str| if node.is_empty() { estm_lib::model::host_of(uri) } else { node.to_string() };
        let mut all: Vec<Placed> = i.vms.iter().map(|v| Placed { id: v.uri.clone(), name: v.name.clone(), labels: v.labels.clone(), node: at(&v.uri, &v.node) }).collect();
        for c in &i.containers {
            let (id, name) = if c.pod.is_empty() { (c.uri.clone(), c.name.clone()) } else { (format!("{}/pod/{}", c.platform, c.pod), c.pod.clone()) };
            if !all.iter().any(|p| p.id == id) {
                all.push(Placed { id, name, labels: c.labels.clone(), node: at(&c.uri, &c.node) });
            }
        }
        Ok(all)
    })
}

/// `create container`: a host a must rule forbids is refused before anything is
/// made, a should rule is said.
pub fn new_one(ctx: &Ctx, uri: &str, name: &str, labels: &std::collections::BTreeMap<String, String>, node: &str) -> Done {
    let me = Placed { id: uri.into(), name: name.into(), labels: labels.clone(), node: String::new() };
    let Some(c) = known().check(&me, node) else { return Ok(()) };
    let detail = c["detail"].as_str().unwrap_or("");
    if c["ok"] == false {
        return Err(refuse(ctx, uri, detail));
    }
    say(crate::msgs::SUMMARY, &[("target", uri), ("summary", detail)]);
    Ok(())
}
