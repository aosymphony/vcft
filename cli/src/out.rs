//! Text for a person: aligned tables, sizes with their unit.

/// An aligned table: the heads, then one line per row.
pub fn table(heads: &[&str], rows: &[Vec<String>]) -> String {
    let mut w: Vec<usize> = heads.iter().map(|h| h.chars().count()).collect();
    for r in rows {
        for (i, c) in r.iter().enumerate() {
            if i < w.len() {
                w[i] = w[i].max(c.chars().count());
            }
        }
    }
    let line = |cells: Vec<String>| {
        cells
            .iter()
            .enumerate()
            .map(|(i, c)| if i + 1 == cells.len() { c.clone() } else { format!("{c:<width$}", width = w[i]) })
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
            .to_string()
    };
    let mut out = vec![line(heads.iter().map(|h| h.to_string()).collect())];
    out.extend(rows.iter().map(|r| line(r.clone())));
    out.join("\n")
}

/// Bytes with a binary unit (`1.5 GiB`).
pub fn bytes(b: u64) -> String {
    const U: &[&str] = &["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i + 1 < U.len() {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else if v >= 100.0 || (v - v.round()).abs() < 0.05 {
        format!("{:.0} {}", v, U[i])
    } else {
        format!("{v:.1} {}", U[i])
    }
}

/// A size as typed, in KiB (rounded up): `fndn_prim::value::Bytes` — the
/// unit is a must and says what it means (`4GiB` = 4 × 2^30, `4GB` = 4 ×
/// 10^9, any case); a bare letter (`4G`) and a bare number are refused,
/// naming both spellings. Zero is refused.
pub fn size_kib(s: &str) -> Result<u64, String> {
    let b = fndn_prim::value::Bytes::parse(s).map_err(|e| e.to_string())?.get();
    if b == 0 {
        return Err("a size above zero".into());
    }
    Ok(b.div_ceil(1024))
}

/// A memory limit as typed, in the engine's own form (podman's and docker's
/// `--memory`: `1GiB` → `1g`, Bytes::to_tool(Podman)); empty stays empty.
pub fn engine_memory(s: &str) -> String {
    match fndn_prim::value::Bytes::parse(s) {
        Ok(b) if !s.trim().is_empty() => b.to_tool(fndn_prim::value::Tool::Podman),
        _ => s.to_string(),
    }
}

/// `k=v` labels; `k=` (an empty value) is kept as a removal.
pub fn labels(given: &[String]) -> Result<Vec<(String, String)>, String> {
    given
        .iter()
        .map(|l| {
            let (k, v) = l.split_once('=').ok_or_else(|| format!("{l}: a label is k=v"))?;
            let k = k.trim();
            if k.is_empty() || k.chars().any(|c| c.is_whitespace() || c == '"' || c == '<' || c == '>' || c == '&') {
                return Err(format!("{l}: a label's key is one word"));
            }
            Ok((k.to_string(), v.trim().to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_need_their_unit() {
        assert_eq!(size_kib("512MiB"), Ok(524_288));
        assert_eq!(size_kib("4gib"), Ok(4_194_304));
        assert!(size_kib("4G").unwrap_err().contains("4GiB"));
        assert_eq!((engine_memory("1GiB"), engine_memory("1536MiB"), engine_memory("")), ("1g".to_string(), "1536m".to_string(), String::new()));
        assert_eq!(size_kib("2GiB"), Ok(2_097_152));
        assert_eq!(size_kib("1.5GiB"), Ok(1_572_864));
        assert_eq!(size_kib("64KiB"), Ok(64));
        assert!(size_kib("1024").is_err());
        assert!(size_kib("4X").is_err());
        assert!(size_kib("0M").is_err());
        assert!(size_kib("G").is_err());
    }

    #[test]
    fn bytes_and_tables_read_well() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(1_073_741_824), "1 GiB");
        assert_eq!(bytes(1_610_612_736), "1.5 GiB");
        let t = table(&["NAME", "STATE"], &[vec!["web01".into(), "running".into()], vec!["db".into(), "shut off".into()]]);
        assert_eq!(t, "NAME   STATE\nweb01  running\ndb     shut off");
    }

    #[test]
    fn labels_are_key_value_pairs() {
        assert_eq!(labels(&["env=prod".into(), "x=".into()]).unwrap(), vec![("env".into(), "prod".into()), ("x".into(), String::new())]);
        assert!(labels(&["noequals".into()]).is_err());
        assert!(labels(&["a b=c".into()]).is_err());
    }
}
