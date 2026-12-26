//! Emit the versions actually addressable by the locked workspace resolver.
//! No inferred version list from a different browser data package.
use browserslist::{Opts, resolve};
use std::collections::{BTreeMap, BTreeSet};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("{}", serde_json::to_string(&catalog()?)?);
    Ok(())
}
#[test]
fn resolver_snapshot_matches_all_addressable_versions() -> Result<(), Box<dyn std::error::Error>> {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../data/resolver-versions.json"))?;
    assert_eq!(data["versions"], serde_json::to_value(catalog()?)?);
    Ok(())
}
type Catalog = BTreeMap<&'static str, BTreeSet<[u32; 2]>>;
fn catalog() -> Result<Catalog, Box<dyn std::error::Error>> {
    let mut versions = BTreeMap::new();
    for name in [
        "chrome", "edge", "firefox", "safari", "ios_saf", "opera", "op_mob", "and_chr", "and_ff",
        "samsung", "android",
    ] {
        let mut entries = BTreeSet::new();
        for entry in resolve(&[format!("{name} >= 0")], &Opts::default())? {
            if entry.name() != name {
                continue;
            }
            let mut parts = entry
                .version()
                .split('-')
                .next()
                .unwrap_or_default()
                .split('.');
            let Some(major) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            let minor = parts.next().unwrap_or("0").parse::<u32>()?;
            let version = if minor == 0 {
                major.to_string()
            } else {
                format!("{major}.{minor}")
            };
            if resolve(&[format!("{name} {version}")], &Opts::default()).is_ok_and(|items| {
                items
                    .iter()
                    .any(|v| v.name() == name && v.version() == entry.version())
            }) {
                entries.insert([major, minor]);
            }
        }
        if entries.is_empty() {
            return Err(format!("{name} has no resolvable versions").into());
        }
        versions.insert(name, entries);
    }
    Ok(versions)
}
