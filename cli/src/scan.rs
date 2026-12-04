//! THE KNOWN VULNERABILITIES OF AN IMAGE (docs/md/image-scans.md): Trivy, run
//! as a container of this node's own Podman, reads the image's packages and
//! compares them with its vulnerability database. The image is read without a
//! network; only the database's update has one.
//!
//! A scan always says the date of the database. Without a database, or when
//! Trivy finds no package it knows, the image is NOT SCANNED — never clean.
//! The last scan of an image is kept in the estate's store, where the image
//! rules (checks.rs) read it.

use std::path::{Path, PathBuf};

use fndn_prim::value::Duration;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use vcft_lib_core::{self as core, surface::FAMILY};
use vcft_podman::{plan, uri, Engine};

use crate::checks::{Image, Rule};
use crate::ops::{self, registry, resolve, say, Ctx, Done};
use crate::{estate, events, msgs, out};

/// From the most severe down.
pub const SEVERITIES: [&str; 5] = ["critical", "high", "medium", "low", "unknown"];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub severity: String,
    pub package: String,
    pub installed: String,
    /// the version it is repaired in; empty = none yet
    pub fixed: String,
    pub title: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scan {
    pub image: String,
    pub id: String,
    pub digests: Vec<String>,
    pub at: String,
    pub by: String,
    pub scanner: String,
    /// when the vulnerability database was made
    pub database: String,
    pub os: String,
    /// its distribution is out of support: newer vulnerabilities are missing
    pub out_of_support: bool,
    pub packages: usize,
    pub findings: Vec<Finding>,
}

impl Scan {
    /// How many, from the most severe down.
    pub fn counts(&self) -> Vec<(&'static str, usize)> {
        SEVERITIES.iter().map(|s| (*s, self.findings.iter().filter(|f| f.severity == *s).count())).collect()
    }
    fn found(&self) -> String {
        let t: Vec<String> = self.counts().into_iter().filter(|(_, n)| *n > 0).map(|(s, n)| format!("{n} {s}")).collect();
        if t.is_empty() { "no known vulnerability".into() } else { t.join(", ") }
    }
    /// `2 critical, 1 high in 16 packages (database of …)`
    fn line(&self) -> String {
        format!("{} in {} package(s); database of {}{}", self.found(), self.packages, self.database, if self.out_of_support { format!("; {} is out of support: newer vulnerabilities are missing", self.os) } else { String::new() })
    }
    fn summary(&self) -> Value {
        json!({ "image": self.image, "id": self.id, "scanned": true, "at": self.at, "by": self.by, "scanner": self.scanner, "database": self.database, "os": self.os, "out_of_support": self.out_of_support, "packages": self.packages, "counts": self.counts().into_iter().map(|(s, n)| (s.to_string(), json!(n))).collect::<serde_json::Map<_, _>>() })
    }
}

/// What Trivy said of an image (its JSON): nothing it knows = an error.
pub fn read(trivy: &str) -> Result<Scan, String> {
    let v: Value = serde_json::from_str(trivy).map_err(|e| format!("the scanner's answer is not read: {e}"))?;
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let results = v["Results"].as_array().cloned().unwrap_or_default();
    let packages = results.iter().map(|r| r["Packages"].as_array().map_or(0, Vec::len)).sum();
    if packages == 0 {
        return Err("the scanner found no package it knows in the image".into());
    }
    let mut findings: Vec<Finding> = results
        .iter()
        .flat_map(|r| r["Vulnerabilities"].as_array().cloned().unwrap_or_default())
        .map(|f| Finding { id: s(&f, "VulnerabilityID"), severity: Some(s(&f, "Severity").to_lowercase()).filter(|x| SEVERITIES.contains(&x.as_str())).unwrap_or_else(|| "unknown".into()), package: s(&f, "PkgName"), installed: s(&f, "InstalledVersion"), fixed: s(&f, "FixedVersion"), title: s(&f, "Title") })
        .collect();
    findings.sort_by_key(|f| (SEVERITIES.iter().position(|s| *s == f.severity), f.package.clone(), f.id.clone()));
    let os = &v["Metadata"]["OS"];
    Ok(Scan { scanner: format!("Trivy {}", s(&v["Trivy"], "Version")), os: format!("{} {}", s(os, "Family"), s(os, "Name")).trim().into(), out_of_support: os["EOSL"] == true, packages, findings, ..Scan::default() })
}

// ── the scans kept ─────────────────────────────────────────────────────

fn dir() -> PathBuf {
    match estate::store() {
        Some(s) => s.join("vcft/scans"),
        None => ops::data_dir("", "vcft/scans"),
    }
}

fn all() -> Result<Vec<Scan>, String> {
    let d = dir();
    let at = |e: std::io::Error| format!("{}: {e}", d.display());
    let entries = match std::fs::read_dir(&d) {
        Ok(r) => r.collect::<Result<Vec<_>, _>>().map_err(at)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(at(e)),
    };
    let mut l = entries.iter().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).map(|p| one(&p)).collect::<Result<Vec<_>, _>>()?;
    l.sort_by(|a, b| a.image.cmp(&b.image).then(b.at.cmp(&a.at)));
    Ok(l)
}

fn one(p: &Path) -> Result<Scan, String> {
    let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))
}

fn of(i: &Image) -> Option<Result<Scan, String>> {
    i.digests.iter().map(|d| dir().join(format!("{}.json", d.replace(':', "-")))).find(|p| p.exists()).map(|p| one(&p))
}

/// DOES THE IMAGE KEEP TO ITS RULE: scanned with a database that is not too
/// old, and nothing of the rule's severity found?
pub fn check(i: &Image, r: &Rule) -> Result<(), String> {
    let s = of(i).ok_or("it is not scanned (`aoex vcft scan image`)")??;
    let age = Duration::parse(&r.scan_age).map_err(|_| format!("the rule's scan age `{}` is no duration", r.scan_age))?.as_secs();
    let made = fndn_prim::time::parse_rfc3339(&s.database).map_err(|_| format!("its scan names no date of the vulnerability database ({})", s.database))?;
    let now = fndn_prim::time::parse_rfc3339(&events::now()).unwrap_or(i64::MAX);
    if now - made > age as i64 {
        return Err(format!("its scan is older than {}: the vulnerability database is of {} (`aoex vcft scan image`)", r.scan_age, s.database));
    }
    let from = SEVERITIES.iter().position(|x| *x == r.severity).unwrap_or(0);
    if s.findings.iter().any(|f| SEVERITIES.iter().position(|x| *x == f.severity).is_some_and(|p| p <= from)) {
        return Err(format!("it has known vulnerabilities: {} (database of {})", s.found(), s.database));
    }
    Ok(())
}

// ── the scanner ────────────────────────────────────────────────────────

/// A file that is gone when it is no longer needed.
/// An image saved for the scanner; its file goes with it.
pub struct Archive(pub PathBuf);
impl Drop for Archive {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub struct Scanner {
    own: Engine,
    cache: PathBuf,
}

impl Scanner {
    pub fn new() -> Result<Scanner, String> {
        let own = Engine::new("podman:///user", ops::tools()).ok_or("this node has no Podman of its own")?;
        Ok(Scanner { own, cache: ops::data_dir("", "vcft/trivy") })
    }
    fn setting(key: &str) -> String {
        core::setting(&FAMILY, key).unwrap_or_default().trim().to_string()
    }
    /// a call of Trivy; `image` = the archive it reads, without a network
    pub fn call(&self, image: Option<&Path>, args: &[&str]) -> Vec<String> {
        let mut a: Vec<String> = ["run", "--rm", "--security-opt", "label=disable", "--volume"].map(String::from).to_vec();
        a.push(format!("{}:/cache", self.cache.display()));
        if let Some(p) = image {
            a.extend(["--network".into(), "none".into(), "--volume".into(), format!("{}:/image.tar:ro", p.display())]);
        }
        a.push(Self::setting("vcft.scanner.image"));
        a.extend(["image", "--cache-dir", "/cache", "--quiet"].map(String::from));
        if image.is_some() {
            a.extend(["--input", "/image.tar", "--cache-backend", "memory"].map(String::from));
        }
        a.extend(args.iter().map(|s| s.to_string()));
        a
    }
    fn update(&self, what: &str) -> Vec<String> {
        let mut a = self.call(None, &[what]);
        let from = Self::setting("vcft.scanner.database");
        if what == "--download-db-only" && !from.is_empty() {
            a.extend(["--db-repository".into(), from]);
        }
        a
    }
    fn vulnerabilities(&self, p: &Path) -> Vec<String> {
        self.call(Some(p), &["--skip-db-update", "--skip-java-db-update", "--offline-scan", "--scanners", "vuln", "--list-all-pkgs", "--format", "json"])
    }
    pub fn run(&self, call: &[String]) -> Result<String, String> {
        self.own.call(call).map_err(|e| e.message)
    }
    /// The database as it is now: its date. An update that fails leaves the
    /// one that is here, if there is one.
    fn database(&self) -> Result<String, String> {
        std::fs::create_dir_all(&self.cache).map_err(|e| format!("{}: {e}", self.cache.display()))?;
        let lock = std::fs::File::create(self.cache.join("lock")).map_err(|e| e.to_string())?;
        lock.lock().map_err(|e| e.to_string())?;
        let tried = self.run(&self.update("--download-db-only"));
        let m = std::fs::read_to_string(self.cache.join("db/metadata.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let date = m.and_then(|m| m["UpdatedAt"].as_str().and_then(|d| fndn_prim::time::parse_rfc3339(d).ok())).map(events::rfc3339);
        match (date, tried) {
            (Some(d), Ok(_)) => Ok(d),
            (Some(d), Err(e)) => {
                say(msgs::DATABASE_OLD, &[("date", &d), ("reason", &e)]);
                Ok(d)
            }
            (None, Err(e)) => Err(format!("there is no vulnerability database: {e}")),
            (None, Ok(_)) => Err("there is no vulnerability database".into()),
        }
    }
    pub fn saved(&self, engine: &Engine, name: &str) -> Result<Archive, String> {
        std::fs::create_dir_all(&self.cache).map_err(|e| format!("{}: {e}", self.cache.display()))?;
        let a = Archive(self.cache.join(format!("image-{}.tar", std::process::id())));
        let _ = std::fs::remove_file(&a.0);
        engine.call(&plan::save_docker(name, &a.0.display().to_string())).map_err(|e| e.message)?;
        Ok(a)
    }
    fn scan(&self, engine: &Engine, name: &str, database: &str) -> Result<Scan, String> {
        let i = Image::of(engine, name)?;
        let a = self.saved(engine, name)?;
        let call = self.vulnerabilities(&a.0);
        let said = match self.run(&call) {
            // the Java archives of an image need their own database
            Err(e) if e.contains("Java DB") => {
                self.run(&self.update("--download-java-db-only")).map_err(|e| format!("the database of the Java archives is not there: {e}"))?;
                self.run(&call)?
            }
            r => r?,
        };
        let mut s = read(&said)?;
        let id = engine.image(name).map_err(|e| e.message)?.id;
        s.id = Some(format!("sha256:{}", id.trim_start_matches("sha256:"))).filter(|d| i.digests.contains(d)).or_else(|| i.digests.first().cloned()).unwrap_or(id);
        (s.image, s.digests, s.database, s.at, s.by) = (i.name, i.digests, database.into(), events::now(), events::caller());
        estate::store_there()?;
        let d = dir();
        std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        invt_lib::store::write_atomic(&d.join(format!("{}.json", s.id.replace(':', "-"))), &serde_json::to_string(&s).map_err(|e| e.to_string())?)?;
        Ok(s)
    }
}

fn not_scanned(ctx: &Ctx, uri: &str, why: &str) -> u8 {
    say(msgs::NOT_SCANNED, &[("image", uri), ("reason", why)]);
    events::record(&ctx.command, uri, "failed", &format!("not scanned: {why}"));
    ctx.report(&json!({ "ok": false, "target": uri, "scanned": false, "reason": why }), "");
    1
}

fn report(ctx: &Ctx, uri: &str, s: &Scan) {
    let rows: Vec<Vec<String>> = s.findings.iter().map(|f| vec![f.severity.clone(), f.id.clone(), f.package.clone(), f.installed.clone(), if f.fixed.is_empty() { "—".into() } else { f.fixed.clone() }, f.title.chars().take(70).collect()]).collect();
    let mut v = s.summary();
    v["ok"] = json!(true);
    v["target"] = json!(uri);
    v["summary"] = json!(s.line());
    v["findings"] = json!(s.findings);
    let head = format!("{} ({}, {}): {}", s.image, s.os, s.scanner, s.line());
    ctx.report(&v, &if rows.is_empty() { head } else { format!("{}\n{head}", out::table(&["SEVERITY", "VULNERABILITY", "PACKAGE", "INSTALLED", "REPAIRED IN", "WHAT"], &rows)) });
}

// ── the commands ───────────────────────────────────────────────────────

pub fn image(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let on = resolve(&reg, target, "image")?;
    on.engine.image(&on.name).map_err(|e| ops::engine_failed(&ctx.command, &on.uri, &on.entry.uri, "image", &on.name, &e))?;
    let no = |e: String| not_scanned(ctx, &on.uri, &e);
    let x = Scanner::new().map_err(no)?;
    if ctx.dry {
        return ops::preview(ctx, &x.own, &on.uri, &[x.update("--download-db-only"), x.vulnerabilities(&x.cache.join("image.tar"))], "", "the image would be scanned and the result kept");
    }
    let s = x.database().and_then(|d| x.scan(&on.engine, &on.name, &d)).map_err(no)?;
    say(msgs::SCANNED, &[("image", &s.image), ("found", &s.line())]);
    events::record(&ctx.command, &on.uri, "ok", &s.line());
    report(ctx, &on.uri, &s);
    Ok(())
}

pub fn images(ctx: &Ctx, target: Option<&String>) -> Done {
    let reg = registry()?;
    let (e, x) = ops::engine_of(&reg, target)?;
    let mut names: Vec<String> = x.images().map_err(|f| ops::engine_failed(&ctx.command, &e.uri, &e.uri, "images", "", &f))?.into_iter().filter(|m| !m.dangling).map(|m| m.names.first().cloned().unwrap_or(m.id)).collect();
    names.sort();
    let no = |why: String| not_scanned(ctx, &e.uri, &why);
    let s = Scanner::new().map_err(no)?;
    if ctx.dry {
        return ops::preview(ctx, &s.own, &e.uri, &[s.update("--download-db-only")], "", &format!("{} image(s) would be scanned: {}", names.len(), names.join(", ")));
    }
    let date = s.database().map_err(no)?;
    let (mut rows, mut list, mut failed) = (Vec::new(), Vec::new(), 0);
    for n in &names {
        match s.scan(&x, n, &date) {
            Ok(r) => {
                list.push(r.summary());
                rows.push(vec![n.clone(), r.line()]);
            }
            Err(why) => {
                failed += 1;
                say(msgs::NOT_SCANNED, &[("image", n), ("reason", &why)]);
                list.push(json!({ "image": n, "scanned": false, "reason": why }));
                rows.push(vec![n.clone(), format!("NOT SCANNED: {why}")]);
            }
        }
    }
    let said = format!("{} image(s) scanned, {failed} not", names.len() - failed);
    events::record(&ctx.command, &e.uri, if failed == 0 { "ok" } else { "failed" }, &said);
    ctx.report(&json!({ "ok": failed == 0, "engine": e.uri, "database": date, "summary": said, "images": list }), &format!("{}\n{said}; database of {date}", out::table(&["IMAGE", "FOUND"], &rows)));
    if failed == 0 { Ok(()) } else { Err(1) }
}

pub fn list(ctx: &Ctx) -> Done {
    let l = all().map_err(|e| crate::update::failed(ctx, "the scans", &e))?;
    let rows: Vec<Vec<String>> = l.iter().map(|s| vec![s.image.clone(), s.found(), s.packages.to_string(), s.database.clone(), s.at.clone()]).collect();
    ctx.report(&json!({ "scans": l.iter().map(Scan::summary).collect::<Vec<_>>() }), &if rows.is_empty() { "no image is scanned".into() } else { out::table(&["IMAGE", "FOUND", "PACKAGES", "DATABASE OF", "SCANNED"], &rows) });
    Ok(())
}

pub fn show(ctx: &Ctx, target: Option<&String>) -> Done {
    // by its name: also one that is on another node, or on none now
    if let Some(t) = target.map(|t| t.trim()).filter(|t| uri::is_reference(t) && !t.contains("://")) {
        let l = all().map_err(|e| crate::update::failed(ctx, t, &e))?;
        if let Some(s) = l.iter().find(|s| s.image == uri::full_reference(t)) {
            report(ctx, t, s);
            return Ok(());
        }
    }
    let reg = registry()?;
    let on = resolve(&reg, target, "image")?;
    let no = |e: &str| crate::update::failed(ctx, &on.uri, e);
    let i = Image::of(&on.engine, &on.name).map_err(|e| no(&e))?;
    let s = of(&i).ok_or_else(|| no("it is not scanned (`aoex vcft scan image`)"))?.map_err(|e| no(&e))?;
    report(ctx, &on.uri, &s);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: scan image, scan images, list scans, show scan
    #[test]
    fn a_scan_counts_what_was_found_and_nothing_known_is_no_scan() {
        let t = r#"{"Trivy":{"Version":"0.76.2"},"Metadata":{"OS":{"Family":"alpine","Name":"3.18","EOSL":true}},"Results":[{"Packages":[{},{}],"Vulnerabilities":[{"VulnerabilityID":"CVE-1","Severity":"LOW","PkgName":"a","InstalledVersion":"1"},{"VulnerabilityID":"CVE-2","Severity":"CRITICAL","PkgName":"b","InstalledVersion":"1","FixedVersion":"2"}]}]}"#;
        let s = read(t).unwrap();
        assert_eq!((s.found().as_str(), s.packages, s.findings[0].id.as_str()), ("1 critical, 1 low", 2, "CVE-2"));
        assert!(s.line().contains("out of support") && s.scanner == "Trivy 0.76.2");
        assert!(read(r#"{"Results":[]}"#).unwrap_err().contains("no package"));
        assert!(read("no").is_err());
    }
}
