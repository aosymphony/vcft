//! THE CALLS A CHANGE MAKES — podman's arguments after its connection
//! arguments, built without running anything, so a dry run shows them and
//! the run makes them.

fn v(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// A TOOL CONTAINER: one command of an image, run attached to its caller
/// and removed when it ends — a program the host has not installed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tool {
    pub image: String,
    /// the words after the image (the entrypoint's arguments, or the
    /// command where the image has none)
    pub args: Vec<String>,
    /// `none`, `host` or a network; empty = the engine's own
    pub network: String,
    /// the tool runs as the calling account, so it may write into a mounted
    /// directory of that account (rootless podman)
    pub keep_id: bool,
    /// as podman takes them (`/dir:/w:Z`)
    pub volumes: Vec<String>,
    /// `NAME=value`, or `NAME` alone: podman copies the value from its own
    /// environment, so a secret is on no command line
    pub env: Vec<String>,
    /// the caller writes to the tool's standard input
    pub stdin: bool,
}

pub fn tool(t: &Tool) -> Vec<String> {
    let mut a = v(&["run", "--rm"]);
    if t.stdin {
        a.push("--interactive".into());
    }
    if !t.network.is_empty() {
        a.extend(v(&["--network", &t.network]));
    }
    if t.keep_id {
        a.extend(v(&["--userns", "keep-id"]));
    }
    for x in &t.volumes {
        a.extend(v(&["--volume", x]));
    }
    for x in &t.env {
        a.extend(v(&["--env", x]));
    }
    a.push(t.image.clone());
    a.extend(t.args.iter().cloned());
    a
}

/// A container to create.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewContainer {
    pub name: String,
    pub image: String,
    /// a shell line (`sh -c`); empty = the image's own command
    pub command: String,
    /// the arguments of the image's own entrypoint; empty = the image's own
    pub args: Vec<String>,
    pub tty: bool,
    pub runtime: String,
    /// empty = no limit set (the engine has no cpu controller)
    pub cpus: String,
    pub memory: String,
    pub volumes: Vec<String>,
    pub networks: Vec<String>,
    pub publish: Vec<String>,
    pub env: Vec<String>,
    pub labels: Vec<(String, String)>,
    /// as podman takes them
    pub secrets: Vec<String>,
    /// podman's own options: (restart, always), (health-cmd, …)
    pub options: Vec<(String, String)>,
    pub pod: String,
}

pub fn create(c: &NewContainer) -> Vec<String> {
    let mut a = v(&["create", "--name", &c.name]);
    if c.tty {
        a.extend(v(&["--interactive", "--tty"]));
    }
    if !c.runtime.is_empty() {
        a.extend(v(&["--runtime", &c.runtime]));
    }
    if !c.cpus.is_empty() {
        a.extend(v(&["--cpus", &c.cpus]));
    }
    if !c.memory.is_empty() {
        a.extend(v(&["--memory", &c.memory]));
    }
    for x in &c.volumes {
        a.extend(v(&["--volume", x]));
    }
    for x in &c.networks {
        a.extend(v(&["--network", x]));
    }
    for x in &c.publish {
        a.extend(v(&["--publish", x]));
    }
    for x in &c.env {
        a.extend(v(&["--env", x]));
    }
    for (k, x) in &c.labels {
        a.extend(["--label".to_string(), format!("{k}={x}")]);
    }
    for x in &c.secrets {
        a.extend(v(&["--secret", x]));
    }
    for (k, x) in &c.options {
        // a switch (read-only=true) is one word
        if x.is_empty() {
            a.push(format!("--{k}"));
        } else {
            a.extend([format!("--{k}"), x.clone()]);
        }
    }
    if !c.pod.is_empty() {
        a.extend(v(&["--pod", &c.pod]));
    }
    a.push(c.image.clone());
    if !c.command.is_empty() {
        a.extend(v(&["sh", "-c", &c.command]));
    } else {
        a.extend(c.args.iter().cloned());
    }
    a
}

/// A line as words: blanks part them, single or double quotes group (and
/// are taken off); an open quote is an error.
pub fn words(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut open: Option<char> = None;
    let mut any = false;
    for ch in line.chars() {
        match open {
            Some(q) if ch == q => open = None,
            Some(_) => cur.push(ch),
            None if ch == '\'' || ch == '"' => {
                open = Some(ch);
                any = true;
            }
            None if ch.is_whitespace() => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            None => cur.push(ch),
        }
    }
    if open.is_some() {
        return Err("words, quotes closed".into());
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

pub fn start(name: &str) -> Vec<String> {
    v(&["start", name])
}
pub fn stop(name: &str, timeout: u64) -> Vec<String> {
    v(&["stop", "--time", &timeout.to_string(), name])
}
pub fn restart(name: &str, timeout: u64) -> Vec<String> {
    v(&["restart", "--time", &timeout.to_string(), name])
}
pub fn kill(name: &str, signal: &str) -> Vec<String> {
    v(&["kill", "--signal", signal, name])
}
pub fn pause(name: &str) -> Vec<String> {
    v(&["pause", name])
}
pub fn unpause(name: &str) -> Vec<String> {
    v(&["unpause", name])
}
/// delete (`force`: a running one, stopped at once)
pub fn rm(name: &str, force: bool) -> Vec<String> {
    let mut a = v(&["rm"]);
    if force {
        a.extend(v(&["--force", "--time", "0"]));
    }
    a.push(name.into());
    a
}
/// what starts a container by itself: `no`, `always`, `unless-stopped`, `on-failure[:n]`
pub fn restart_policy(name: &str, policy: &str) -> Vec<String> {
    v(&["update", "--restart", policy, name])
}
pub fn update(name: &str, cpus: &str, memory: &str) -> Vec<String> {
    let mut a = v(&["update"]);
    if !cpus.is_empty() {
        a.extend(v(&["--cpus", cpus]));
    }
    if !memory.is_empty() {
        a.extend(v(&["--memory", memory]));
    }
    a.push(name.into());
    a
}
/// the container's filesystem as an image, with labels
pub fn commit(name: &str, image: &str, labels: &[(String, String)]) -> Vec<String> {
    let mut a = v(&["commit", "--quiet"]);
    for (k, x) in labels {
        a.extend(["--change".to_string(), format!("LABEL {k}={x}")]);
    }
    a.extend(v(&[name, image]));
    a
}
/// a new container like `name`, from `image`, named `new`
pub fn clone(name: &str, new: &str, image: &str) -> Vec<String> {
    v(&["container", "clone", name, new, image])
}
pub fn rename(name: &str, new: &str) -> Vec<String> {
    v(&["rename", name, new])
}
/// CRIU: the running state exported to `archive`
pub fn checkpoint(name: &str, archive: &str, leave_running: bool) -> Vec<String> {
    let mut a = v(&["container", "checkpoint", "--export", archive, "--tcp-established", "--file-locks"]);
    if leave_running {
        a.push("--leave-running".into());
    }
    a.push(name.into());
    a
}
/// CRIU: a container made from `archive`, named `name`
pub fn restore(name: &str, archive: &str) -> Vec<String> {
    v(&["container", "restore", "--import", archive, "--name", name, "--tcp-established", "--file-locks"])
}

// ── images ─────────────────────────────────────────────────────────────

pub fn image_exists(reference: &str) -> Vec<String> {
    v(&["image", "exists", reference])
}
pub fn pull(reference: &str) -> Vec<String> {
    v(&["pull", "--quiet", reference])
}
pub fn tag(image: &str, name: &str) -> Vec<String> {
    v(&["tag", image, name])
}
pub fn untag(image: &str, name: &str) -> Vec<String> {
    v(&["untag", image, name])
}
pub fn push(image: &str, to: &str) -> Vec<String> {
    let mut a = v(&["push", "--quiet", image]);
    if !to.is_empty() && to != image {
        a.push(format!("docker://{to}"));
    }
    a
}
pub fn rmi(image: &str, force: bool) -> Vec<String> {
    let mut a = v(&["rmi"]);
    if force {
        a.push("--force".into());
    }
    a.push(image.into());
    a
}
pub fn build(context: &str, file: &str, tag: &str, args: &[String], labels: &[(String, String)]) -> Vec<String> {
    let mut a = v(&["build", "--quiet", "--tag", tag]);
    if !file.is_empty() {
        a.extend(["--file".to_string(), file.to_string()]);
    }
    for x in args {
        a.extend(v(&["--build-arg", x]));
    }
    for (k, x) in labels {
        a.extend(["--label".to_string(), format!("{k}={x}")]);
    }
    a.push(context.into());
    a
}
pub fn load(archive: &str) -> Vec<String> {
    v(&["load", "--input", archive])
}
pub fn save(image: &str, archive: &str) -> Vec<String> {
    v(&["save", "--format", "oci-archive", "--output", archive, image])
}
/// the archive a scanner reads
pub fn save_docker(image: &str, archive: &str) -> Vec<String> {
    v(&["save", "--format", "docker-archive", "--output", archive, image])
}
/// the untagged unused images (every unused one is `aoex vcft prune images
/// --all`'s own list); a snapshot's never — one taken before the family's
/// rename (its old label) neither (label filters of podman are exclusive:
/// an image is pruned only when it carries neither)
pub fn prune() -> Vec<String> {
    v(&["image", "prune", "--force", "--filter", "label!=ao.vcft.snapshot", "--filter", "label!=ao.csmg.snapshot"])
}

// ── volumes, networks, pods ────────────────────────────────────────────

pub fn volume_create(name: &str, labels: &[(String, String)]) -> Vec<String> {
    let mut a = v(&["volume", "create"]);
    for (k, x) in labels {
        a.extend(["--label".to_string(), format!("{k}={x}")]);
    }
    a.push(name.into());
    a
}
pub fn volume_rm(name: &str, force: bool) -> Vec<String> {
    let mut a = v(&["volume", "rm"]);
    if force {
        a.push("--force".into());
    }
    a.push(name.into());
    a
}
pub fn volume_export(name: &str, archive: &str) -> Vec<String> {
    v(&["volume", "export", "--output", archive, name])
}
pub fn volume_import(name: &str, archive: &str) -> Vec<String> {
    v(&["volume", "import", name, archive])
}
pub fn network_create(name: &str, subnet: &str, internal: bool, labels: &[(String, String)]) -> Vec<String> {
    let mut a = v(&["network", "create"]);
    if !subnet.is_empty() {
        a.extend(v(&["--subnet", subnet]));
    }
    if internal {
        a.push("--internal".into());
    }
    for (k, x) in labels {
        a.extend(["--label".to_string(), format!("{k}={x}")]);
    }
    a.push(name.into());
    a
}
pub fn network_rm(name: &str, force: bool) -> Vec<String> {
    let mut a = v(&["network", "rm"]);
    if force {
        a.push("--force".into());
    }
    a.push(name.into());
    a
}
/// a container taken off a network (it stays, as it is)
pub fn network_disconnect(network: &str, container: &str) -> Vec<String> {
    v(&["network", "disconnect", "--force", network, container])
}
pub fn pod_create(name: &str, publish: &[String], labels: &[(String, String)]) -> Vec<String> {
    let mut a = v(&["pod", "create", "--name", name]);
    for x in publish {
        a.extend(v(&["--publish", x]));
    }
    for (k, x) in labels {
        a.extend(["--label".to_string(), format!("{k}={x}")]);
    }
    a
}
pub fn pod_act(verb: &str, name: &str) -> Vec<String> {
    v(&["pod", verb, name])
}
pub fn pod_rm(name: &str, force: bool) -> Vec<String> {
    let mut a = v(&["pod", "rm"]);
    if force {
        a.extend(v(&["--force", "--time", "0"]));
    }
    a.push(name.into());
    a
}

/// The calls that take long (a pull, a build, a push, a load, a save, a
/// checkpoint): they get the long time limit.
pub fn is_long(call: &[String]) -> bool {
    matches!(call.first().map(String::as_str), Some("pull" | "build" | "push" | "load" | "save" | "commit" | "run"))
        || (call.first().map(String::as_str) == Some("container") && matches!(call.get(1).map(String::as_str), Some("checkpoint" | "restore" | "clone")))
        || (call.first().map(String::as_str) == Some("volume") && matches!(call.get(1).map(String::as_str), Some("export" | "import")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_container_is_attached_and_removed_when_it_ends() {
        let t = Tool {
            image: "localhost/tool:1".into(),
            args: v(&["--in", "/w/a b"]),
            network: "none".into(),
            keep_id: true,
            volumes: vec!["/t/x:/w:Z".into()],
            env: vec!["PASSWORD".into(), "LEVEL=2".into()],
            stdin: true,
        };
        assert_eq!(
            tool(&t),
            v(&["run", "--rm", "--interactive", "--network", "none", "--userns", "keep-id", "--volume", "/t/x:/w:Z", "--env", "PASSWORD", "--env", "LEVEL=2", "localhost/tool:1", "--in", "/w/a b"])
        );
        assert_eq!(tool(&Tool { image: "alpine".into(), ..Tool::default() }), v(&["run", "--rm", "alpine"]));
        assert_eq!(image_exists("alpine"), v(&["image", "exists", "alpine"]));
    }

    // tests: create container, run container
    #[test]
    fn a_container_to_create() {
        let c = NewContainer {
            name: "web".into(),
            image: "docker.io/library/ubuntu:24.04".into(),
            tty: true,
            cpus: "1".into(),
            memory: "1G".into(),
            publish: vec!["8080:80".into()],
            labels: vec![("env".into(), "test".into())],
            ..NewContainer::default()
        };
        assert_eq!(
            create(&c),
            v(&["create", "--name", "web", "--interactive", "--tty", "--cpus", "1", "--memory", "1G", "--publish", "8080:80", "--label", "env=test", "docker.io/library/ubuntu:24.04"])
        );
        let c2 = NewContainer { name: "x".into(), image: "alpine".into(), command: "sleep 60".into(), ..NewContainer::default() };
        assert_eq!(create(&c2), v(&["create", "--name", "x", "alpine", "sh", "-c", "sleep 60"]), "no limit where none is given; the command as a shell line");
        // the entrypoint's own arguments: words after the image, no shell
        let c3 = NewContainer { name: "db".into(), image: "greptime/greptimedb:1".into(), args: words("standalone start --http-addr 0.0.0.0:4000").unwrap(), ..NewContainer::default() };
        assert_eq!(create(&c3), v(&["create", "--name", "db", "greptime/greptimedb:1", "standalone", "start", "--http-addr", "0.0.0.0:4000"]));
        assert_eq!(words("a 'b c'  \"d e\" ''").unwrap(), v(&["a", "b c", "d e", ""]));
        assert!(words("a 'b").is_err() && words("  ").unwrap().is_empty());
    }

    // tests: delete container, update container, commit container, create snapshot, prune images, push image
    // tests: stop container, restart container, kill container, pause container, resume container, revert snapshot
    #[test]
    fn the_power_calls_carry_their_time_limit_and_signal() {
        assert_eq!(start("web"), v(&["start", "web"]));
        assert_eq!(stop("web", 3), v(&["stop", "--time", "3", "web"]));
        assert_eq!(restart("web", 2), v(&["restart", "--time", "2", "web"]));
        assert_eq!(kill("web", "TERM"), v(&["kill", "--signal", "TERM", "web"]));
        assert_eq!(pause("web"), v(&["pause", "web"]));
        assert_eq!(unpause("web"), v(&["unpause", "web"]));
        assert_eq!(clone("web", "web-vcft-revert", "localhost/vcft/web:reverted-s1"), v(&["container", "clone", "web", "web-vcft-revert", "localhost/vcft/web:reverted-s1"]));
        assert_eq!(rename("web-vcft-revert", "web"), v(&["rename", "web-vcft-revert", "web"]));
    }

    // tests: build image, load image, save image, tag image, delete image, pull image
    #[test]
    fn the_image_calls_name_their_archive_tag_and_context() {
        assert_eq!(pull("docker.io/library/ubuntu@sha256:aa"), v(&["pull", "--quiet", "docker.io/library/ubuntu@sha256:aa"]));
        assert_eq!(tag("localhost/a:1", "localhost/a:stable"), v(&["tag", "localhost/a:1", "localhost/a:stable"]));
        assert_eq!(untag("localhost/a:1", "localhost/a:stable"), v(&["untag", "localhost/a:1", "localhost/a:stable"]));
        assert_eq!(rmi("localhost/a:1", false), v(&["rmi", "localhost/a:1"]));
        assert_eq!(rmi("localhost/a:1", true), v(&["rmi", "--force", "localhost/a:1"]));
        assert_eq!(
            build("/srv/ctx", "Containerfile.prod", "localhost/a:1", &["V=1".to_string()], &[("team".into(), "a".into())]),
            v(&["build", "--quiet", "--tag", "localhost/a:1", "--file", "Containerfile.prod", "--build-arg", "V=1", "--label", "team=a", "/srv/ctx"])
        );
        assert_eq!(build("/srv/ctx", "", "localhost/a:1", &[], &[]), v(&["build", "--quiet", "--tag", "localhost/a:1", "/srv/ctx"]), "no --file: the context's own Containerfile");
        assert_eq!(load("/t/a.tar"), v(&["load", "--input", "/t/a.tar"]));
        assert_eq!(save("localhost/a:1", "/t/a.tar"), v(&["save", "--format", "oci-archive", "--output", "/t/a.tar", "localhost/a:1"]));
        assert_eq!(restart_policy("web", "on-failure:3"), v(&["update", "--restart", "on-failure:3", "web"]));
        assert_eq!(push("localhost/a:1", "localhost/a:1"), v(&["push", "--quiet", "localhost/a:1"]), "the same name: no destination");
        assert!(is_long(&pull("x")) && is_long(&build("c", "", "t", &[], &[])) && is_long(&save("i", "a")) && is_long(&load("a")) && !is_long(&tag("a", "b")));
    }

    // tests: create volume, delete volume, export volume, import volume, create network, delete network
    #[test]
    fn the_volume_and_network_calls() {
        assert_eq!(volume_create("data1", &[("env".into(), "test".into())]), v(&["volume", "create", "--label", "env=test", "data1"]));
        assert_eq!(volume_rm("data1", false), v(&["volume", "rm", "data1"]));
        assert_eq!(volume_rm("data1", true), v(&["volume", "rm", "--force", "data1"]));
        assert_eq!(volume_export("data1", "/t/v.tar"), v(&["volume", "export", "--output", "/t/v.tar", "data1"]));
        assert_eq!(volume_import("data1", "/t/v.tar"), v(&["volume", "import", "data1", "/t/v.tar"]));
        assert!(is_long(&volume_export("d", "a")) && is_long(&volume_import("d", "a")) && !is_long(&volume_create("d", &[])));
        assert_eq!(network_create("net1", "10.89.7.0/24", true, &[]), v(&["network", "create", "--subnet", "10.89.7.0/24", "--internal", "net1"]));
        assert_eq!(network_create("net1", "", false, &[("env".into(), "test".into())]), v(&["network", "create", "--label", "env=test", "net1"]), "no subnet: the engine's own");
        assert_eq!(network_rm("net1", true), v(&["network", "rm", "--force", "net1"]));
        assert_eq!(network_rm("net1", false), v(&["network", "rm", "net1"]));
    }

    // tests: create pod, start pod, stop pod, restart pod, delete pod, stop stack, delete stack
    #[test]
    fn the_pod_calls() {
        assert_eq!(pod_create("pod1", &["8080:80".to_string()], &[("env".into(), "test".into())]), v(&["pod", "create", "--name", "pod1", "--publish", "8080:80", "--label", "env=test"]));
        assert_eq!(pod_act("start", "pod1"), v(&["pod", "start", "pod1"]));
        assert_eq!(pod_act("stop", "pod1"), v(&["pod", "stop", "pod1"]));
        assert_eq!(pod_act("restart", "pod1"), v(&["pod", "restart", "pod1"]));
        assert_eq!(pod_rm("pod1", false), v(&["pod", "rm", "pod1"]));
        assert_eq!(pod_rm("pod1", true), v(&["pod", "rm", "--force", "--time", "0", "pod1"]), "a running pod goes at once");
    }

    #[test]
    fn the_other_calls() {
        assert_eq!(rm("web", true), v(&["rm", "--force", "--time", "0", "web"]));
        assert_eq!(rm("web", false), v(&["rm", "web"]));
        assert_eq!(update("web", "", "2G"), v(&["update", "--memory", "2G", "web"]));
        assert_eq!(commit("web", "localhost/vcft-snapshot/web:s1", &[("ao.vcft.snapshot".into(), "s1".into())]), v(&["commit", "--quiet", "--change", "LABEL ao.vcft.snapshot=s1", "web", "localhost/vcft-snapshot/web:s1"]));
        assert_eq!(checkpoint("web", "/a/c.tar.gz", true).last().unwrap(), "web");
        assert!(checkpoint("web", "/a/c.tar.gz", true).contains(&"--leave-running".to_string()));
        assert_eq!(prune(), v(&["image", "prune", "--force", "--filter", "label!=ao.vcft.snapshot", "--filter", "label!=ao.csmg.snapshot"]));
        assert_eq!(push("localhost/web:1", "quay.io/t/web:1"), v(&["push", "--quiet", "localhost/web:1", "docker://quay.io/t/web:1"]));
        assert!(is_long(&pull("alpine")) && is_long(&checkpoint("w", "a", true)) && !is_long(&start("w")));
    }
}
