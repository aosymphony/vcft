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

/// A size as typed (`4G`, `512M`, `512MiB`, `1T`) in KiB; a bare number is
/// refused — the unit says what is meant.
pub fn size_kib(s: &str) -> Result<u64, String> {
    let t = s.trim();
    let split = t.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(t.len());
    let (n, u) = t.split_at(split);
    let n: f64 = n.parse().map_err(|_| "not a size — a number and its unit (4G, 512M)".to_string())?;
    let f: f64 = match u.trim().to_ascii_lowercase().trim_end_matches("ib").trim_end_matches('b') {
        "" => return Err("a size needs its unit (4G, 512M)".into()),
        "k" => 1.0,
        "m" => 1024.0,
        "g" => 1024.0 * 1024.0,
        "t" => 1024.0 * 1024.0 * 1024.0,
        other => return Err(format!("unit {other:?}: K, M, G or T")),
    };
    let kib = (n * f).round() as u64;
    if kib == 0 {
        return Err("a size above zero".into());
    }
    Ok(kib)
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
        assert_eq!(size_kib("512M"), Ok(524_288));
        assert_eq!(size_kib("4G"), Ok(4_194_304));
        assert_eq!(size_kib("2GiB"), Ok(2_097_152));
        assert_eq!(size_kib("1.5G"), Ok(1_572_864));
        assert_eq!(size_kib("64k"), Ok(64));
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
