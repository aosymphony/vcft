//! `convert image` — an OCI image of a Podman engine becomes the file an HPC
//! runtime starts: a SIF (Apptainer, SingularityCE) or an Enroot squashfs.
//!
//! * sif — the engine saves the image as an OCI archive and `apptainer
//!   build` (else `singularity build`) makes the SIF of it: unprivileged, and
//!   from any engine, this node's or another's;
//! * enroot — `enroot import podman://<image>`: Enroot reads the calling
//!   account's own Podman and flattens the image itself. From a registry
//!   (`docker://`) it needs the file capabilities of its package
//!   `enroot+caps`; from Podman it needs none. Its clean-up takes its
//!   container away with `docker rm`, from Podman too: without a Docker the
//!   container would stay and the import end with 127. The import therefore
//!   finds a `docker` that is Podman, for this one call — started in `/`,
//!   since Enroot has deleted its working directory by then.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde_json::json;
use vcft_engines as en;

use crate::ops::{self, bad, engine_failed, refuse, registry, resolve, say, Ctx, Done};
use crate::{events, msgs, out};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Sif,
    Enroot,
}

impl Format {
    fn read(v: &str) -> Option<Format> {
        match v {
            "" | "sif" => Some(Format::Sif),
            "enroot" => Some(Format::Enroot),
            _ => None,
        }
    }
    fn ending(self) -> &'static str {
        match self {
            Format::Sif => "sif",
            Format::Enroot => "sqsh",
        }
    }
    /// The programs that make it, the first found is used.
    fn programs(self) -> &'static [&'static str] {
        match self {
            Format::Sif => &["apptainer", "singularity"],
            Format::Enroot => &["enroot"],
        }
    }
}

/// A program in the directories of vcft.engines.path, then on PATH.
fn found(path: &[PathBuf], names: &[&str]) -> Option<String> {
    let on_path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    names.iter().find_map(|n| path.iter().chain(on_path.iter()).map(|d| d.join(n)).find(|p| p.is_file())).map(|p| p.display().to_string())
}

/// The call that makes `to` of the image (`archive`: the image as saved).
fn make(format: Format, program: &str, image: &str, archive: &str, to: &str) -> Vec<String> {
    match format {
        Format::Sif => vec![program.into(), "build".into(), to.into(), format!("oci-archive:{archive}")],
        Format::Enroot => vec![program.into(), "import".into(), "--output".into(), to.into(), format!("podman://{image}")],
    }
}

pub fn image(ctx: &Ctx, target: Option<&String>, format: Option<&String>, to: Option<&String>) -> Done {
    let f = text(format);
    let format = Format::read(&f).ok_or_else(|| bad("format", &f, "sif · enroot"))?;
    let reg = registry()?;
    let on = resolve(&reg, target, "image")?;
    let img = on.engine.image(&on.name).map_err(|e| engine_failed(&ctx.command, &on.uri, &on.entry.uri, "image", &on.name, &e))?;
    if format == Format::Enroot && on.entry.uri != "podman:///user" {
        return Err(refuse(ctx, &on.uri, "Enroot imports from the Podman of the account that runs it: pull the image there (aoex vcft pull image --target podman:///user) and convert that one"));
    }
    let set: en::Settings = crate::engines::settings();
    let Some(program) = found(&set.path, format.programs()) else {
        return Err(refuse(ctx, &on.uri, &format!("{} makes the {} file and is not here: it is searched in vcft.engines.path, then on PATH", format.programs().join(" or "), format.ending())));
    };
    let given = text(to);
    let to = if given.is_empty() { PathBuf::from(ops::default_archive(&on.name)).with_extension(format.ending()).display().to_string() } else { given };
    if !to.starts_with('/') || to.contains("://") {
        return Err(bad("archive", &to, "an absolute path of this host"));
    }
    if Path::new(&to).exists() {
        return Err(refuse(ctx, &on.uri, &format!("{to} is already there: delete it or name another file (--archive)")));
    }
    // a name an image has: by its id only Podman itself finds it
    let name = img.repo_tags.first().cloned().unwrap_or_else(|| on.name.clone());
    // the archive beside the file it becomes, gone with the command
    let archive = format!("{to}.oci.tar");
    let save = (format == Format::Sif).then(|| vcft_podman::plan::save(&on.name, &archive));
    let call = make(format, &program, &name, &archive, &to);
    if ctx.dry {
        let mut calls: Vec<en::Call> = save.iter().map(|s| on.engine.line(s)).collect();
        calls.push(call);
        return crate::engines::preview(ctx, &on.uri, &calls, "", &format!("the image would become {to}"));
    }
    if let Some(d) = Path::new(&to).parent() {
        std::fs::create_dir_all(d).map_err(|e| failed(ctx, &on.uri, &format!("{}: {e}", d.display())))?;
    }
    if let Some(s) = &save {
        if let Err(e) = ops::run_calls(ctx, &on.engine, &on.uri, std::slice::from_ref(s)) {
            let _ = std::fs::remove_file(&archive);
            return Err(e);
        }
    }
    let mut c = std::process::Command::new(&call[0]);
    c.args(&call[1..]).stdin(Stdio::null());
    let names = PathBuf::from(format!("{to}.path"));
    if format == Format::Enroot {
        let podman = found(&set.path, &["podman"]).ok_or_else(|| failed(ctx, &on.uri, "no podman on PATH: enroot import reads the image through it"))?;
        stand_in(&names, &podman).map_err(|e| failed(ctx, &on.uri, &format!("{}: {e}", names.display())))?;
        let old = std::env::var_os("PATH").unwrap_or_default();
        c.env("PATH", std::env::join_paths(std::iter::once(names.clone()).chain(std::env::split_paths(&old))).unwrap_or(old));
    }
    let done = c.output();
    let _ = std::fs::remove_file(&archive);
    if format == Format::Enroot {
        let _ = std::fs::remove_dir_all(&names);
    }
    let why = match &done {
        Err(e) => Some(format!("{program}: {e}")),
        Ok(o) if !o.status.success() || !Path::new(&to).is_file() => {
            let said = String::from_utf8_lossy(&o.stderr);
            Some(format!("{program}: {}", why(&said)))
        }
        Ok(_) => None,
    };
    if let Some(why) = why {
        // half a file is no image
        let _ = std::fs::remove_file(&to);
        return Err(failed(ctx, &on.uri, &why));
    }
    let size = std::fs::metadata(&to).map(|m| m.len()).unwrap_or(0);
    say(msgs::SAVED, &[("kind", "image"), ("target", &on.uri), ("archive", &to), ("size", &out::bytes(size))]);
    events::record(&ctx.command, &on.uri, "ok", &format!("converted to {to}"));
    ctx.report(&json!({ "ok": true, "target": on.uri, "format": format.ending(), "file": to, "bytes": size }), &format!("image {} converted to {to} ({})", on.name, out::bytes(size)));
    Ok(())
}

/// The directory with a `docker` that is this Podman.
fn stand_in(dir: &Path, podman: &str) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir)?;
    let f = dir.join("docker");
    std::fs::write(&f, format!("#!/bin/sh\ncd / && exec {} \"$@\"\n", command_spec::dry_run::quoted(&[podman.to_string()])))?;
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755))
}

/// What a program said went wrong: its error lines, else its last three.
fn why(said: &str) -> String {
    let lines: Vec<&str> = said.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let errors: Vec<&str> = lines.iter().copied().filter(|l| l.contains("ERROR") || l.contains("FATAL")).collect();
    let from = if errors.is_empty() { &lines[lines.len().saturating_sub(3)..] } else { &errors[..] };
    from.join("; ")
}

fn text(v: Option<&String>) -> String {
    v.map(|v| v.trim().to_string()).unwrap_or_default()
}

fn failed(ctx: &Ctx, target: &str, reason: &str) -> u8 {
    say(msgs::FAILED, &[("command", &ctx.command), ("target", target), ("reason", reason)]);
    events::record(&ctx.command, target, "failed", reason);
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: convert image
    #[test]
    fn each_format_has_its_program_and_its_call() {
        assert_eq!(Format::read(""), Some(Format::Sif));
        assert_eq!(Format::read("incus"), None);
        assert_eq!(make(Format::Sif, "apptainer", "docker.io/library/alpine:3.20", "/x/a.sif.oci.tar", "/x/a.sif").join(" "), "apptainer build /x/a.sif oci-archive:/x/a.sif.oci.tar");
        assert_eq!(make(Format::Enroot, "enroot", "docker.io/library/alpine:3.20", "", "/x/a.sqsh").join(" "), "enroot import --output /x/a.sqsh podman://docker.io/library/alpine:3.20");
        assert_eq!(why("[INFO] x\n[ERROR] no such image\nbye\n"), "[ERROR] no such image");
        assert_eq!(why("a\nb\nc\nd\n"), "b; c; d");
    }
}
