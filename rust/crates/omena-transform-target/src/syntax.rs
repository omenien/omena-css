//! Evaluates the generated BCD intervals for the same Distribs that own the
//! pass plan. Nothing here accepts serialized support evidence from callers.
use super::{BTreeMap, Deserialize, Distrib, OnceLock, Serialize};
use omena_transform_passes::{SupportsSyntaxV0, TransformTargetSyntaxPolicyV0 as Policy};
pub(super) const SOURCE: &str = include_str!("../data/syntax-intervals.json");
type Version = [u16; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TargetSupportReasonV0 {
    Full,
    Absent,
    Unknown,
    UnknownVersion,
    Unmapped,
    MissingInterval,
    Flag,
    Partial,
    Prefix,
    Alternative,
    OutsideInterval,
}
use TargetSupportReasonV0 as Status;

#[derive(Deserialize)]
struct Range {
    status: Status,
    from: Option<Version>,
    until: Option<Version>,
    prefix: Option<String>,
    #[serde(default)]
    noted: bool,
}
#[derive(Deserialize)]
struct Syntax {
    source: String,
    targets: BTreeMap<String, Vec<Range>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Intervals {
    schema_version: u16,
    source: String,
    version: String,
    sha256: String,
    rows: BTreeMap<String, Syntax>,
}
fn decode(raw: &str, selections: &str) -> Option<Intervals> {
    let catalog = serde_json::from_str::<serde_json::Value>(selections).ok()?;
    let bcd = catalog.pointer("/sourcePolicy/bcd")?;
    let v = serde_json::from_str::<Intervals>(raw).ok()?;
    (v.schema_version == 1
        && v.source == "@mdn/browser-compat-data"
        && !v.version.is_empty()
        && v.sha256.len() == 64
        && v.sha256.bytes().all(|x| x.is_ascii_hexdigit())
        && bcd.get("version")?.as_str()? == v.version
        && bcd.get("sha256")?.as_str()? == v.sha256
        && v.rows.values().all(|s| {
            s.source.starts_with("css.")
                && s.targets.values().flatten().all(|row| {
                    row.until
                        .is_none_or(|stop| row.from.is_some_and(|start| start < stop))
                })
        }))
    .then_some(v)
}

fn data() -> Option<&'static Intervals> {
    static TABLE: OnceLock<Option<Intervals>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            decode(
                SOURCE,
                include_str!("../data/compat-feature-selections.json"),
            )
        })
        .as_ref()
}

fn bounds(v: &str) -> Option<(Version, Version)> {
    fn point(v: &str) -> Option<Version> {
        let mut parts = v.split('.');
        let a = parts.next()?;
        let b = parts.next().unwrap_or("0");
        if parts.next().is_some() || !a.bytes().chain(b.bytes()).all(|x| x.is_ascii_digit()) {
            return None;
        }
        Some([a.parse().ok()?, b.parse().ok()?])
    }
    let (lo, hi) = v.split_once('-').unwrap_or((v, v));
    let (lo, hi) = (point(lo)?, point(hi)?);
    (lo <= hi).then_some((lo, hi))
}
pub(super) fn release(v: &str) -> Option<Version> {
    bounds(v).map(|v| v.0)
}

impl Syntax {
    fn entries(&self, d: &Distrib) -> Option<&[Range]> {
        self.targets.get(d.name()).map(Vec::as_slice)
    }
    fn at(&self, d: &Distrib) -> (Status, Option<Version>, bool) {
        let Some((version, end)) = bounds(d.version()) else {
            return (Status::UnknownVersion, None, false);
        };
        let Some(rows) = self.entries(d) else {
            return (Status::Unmapped, None, false);
        };
        let mut result = (Status::OutsideInterval, None, false);
        for row in rows {
            if row.from.is_none() && matches!(row.status, Status::Absent | Status::Unknown) {
                result = (row.status, None, false);
            }
            if row.contains(version) && row.contains(end) {
                result = (row.status, row.from, row.noted);
                if row.status == Status::Full {
                    break;
                }
            }
        }
        result
    }
    fn all(&self, targets: &[Distrib], no_note: bool) -> bool {
        !targets.is_empty()
            && targets.iter().all(|d| {
                let (status, _, noted) = self.at(d);
                status == Status::Full && !(no_note && noted)
            })
    }
}
impl Range {
    fn overlaps(&self, lo: Version, hi: Version) -> bool {
        self.from.is_some_and(|v| v <= hi) && self.until.is_none_or(|v| lo < v)
    }
    fn contains(&self, v: Version) -> bool {
        self.from.is_some_and(|start| v >= start) && self.until.is_none_or(|stop| v < stop)
    }
}

pub(super) fn evidence(table: &str, target: &Distrib) -> (Status, Option<Version>, bool) {
    let Some(row) = data().and_then(|d| d.rows.get(table)) else {
        return (Status::MissingInterval, None, false);
    };
    row.at(target)
}

pub(super) fn policy(targets: &[Distrib]) -> Policy {
    let Some(dataset) = data() else {
        return Policy::default();
    };
    policy_with(dataset, targets)
}

fn policy_with(dataset: &Intervals, targets: &[Distrib]) -> Policy {
    let all = |key: &str| dataset.rows.get(key).is_some_and(|s| s.all(targets, false));
    let optional = dataset.rows.get("mixRequiresSpace").is_some_and(|s| {
        !targets.is_empty()
            && targets.iter().all(|target| {
                let Some((v, end)) = bounds(target.version()) else {
                    return false;
                };
                s.entries(target).is_some_and(|rows| {
                    rows.iter()
                        .any(|r| r.status == Status::Full && r.until.is_some_and(|stop| v >= stop))
                        && !rows
                            .iter()
                            .any(|r| r.overlaps(v, end) || r.status == Status::Unknown)
                })
            })
    });
    let mut p = Policy {
        supports: SupportsSyntaxV0 {
            supports_rule: all("supportsRule"),
            color_mix_default_space: optional && all("color_mix"),
            color_mix_variadic: all("mixVariadic") && all("color_mix"),
            oklab: all("oklab"),
        },
        selector_is: all("selectorIs"),
        selector_where: all("selectorWhere"),
        selector_has: all("selectorHas"),
        space_rgb: all("spaceRgb"),
        // A fallback must not shadow a native declaration on any member of a mixed set.
        any_color_scheme: ["scheme", "light_dark"].iter().any(|key| {
            dataset.rows.get(*key).is_none_or(|row| {
                targets
                    .iter()
                    .any(|d| !matches!(row.at(d).0, Status::Absent | Status::OutsideInterval))
            })
        }),
        known_targets: !targets.is_empty()
            && targets.iter().all(|t| {
                release(t.version()).is_some()
                    && dataset
                        .rows
                        .get("supportsRule")
                        .is_some_and(|s| s.entries(t).is_some())
            }),
        ..Default::default()
    };
    if !p.known_targets {
        return Policy::default();
    }
    for (key, row) in &dataset.rows {
        if let Some(value) = key.strip_prefix("value:")
            && row.all(targets, true)
        {
            p.unprefixed_values.insert(value.to_owned());
        }
        // Prefixes for a display value name a different grammar from the
        // flex shorthand. Keep the interval and spelling of each value.
        let display_value = match key.as_str() {
            "flexbox" => Some("flex"),
            "inlineFlex" => Some("inline-flex"),
            _ => None,
        };
        let Some(property) = display_value.or_else(|| key.strip_prefix("property:")) else {
            continue;
        };
        if row.all(targets, true) {
            if display_value.is_none() {
                p.unprefixed_properties.insert(
                    omena_syntax::ident::PropertyNameV0::canonical_standard_key(property),
                );
            }
            continue;
        }
        for target in targets {
            if row.at(target).0 == Status::Full {
                continue;
            }
            let (Some(entries), Some((version, end))) =
                (row.entries(target), bounds(target.version()))
            else {
                continue;
            };
            for r in entries {
                if r.overlaps(version, end)
                    && r.status == Status::Prefix
                    && let Some(prefix) = r.prefix.as_deref()
                    && matches!(prefix, "-webkit-" | "-moz-" | "-ms-")
                {
                    if display_value.is_some() {
                        p.prefixed_display_values
                            .insert(format!("{prefix}{property}"));
                    } else {
                        p.required_prefixes.insert(format!("{prefix}{property}"));
                    }
                }
            }
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use omena_transform_cst::{StyleDialect, TransformPassKind};
    use omena_transform_passes::{
        TransformExecutionContextV0, check_static_supports_conditions,
        execute_transform_passes_on_source_with_dialect_and_context,
    };
    const SELECTIONS: &str = include_str!("../data/compat-feature-selections.json");

    #[test]
    fn the_reviewed_pin_is_checked_before_admission() {
        let Some(dataset) = decode(SOURCE, SELECTIONS) else {
            unreachable!("generator must produce a valid table")
        };
        for changed in [
            SOURCE.replacen(&dataset.sha256, &"0".repeat(64), 1),
            SOURCE.replacen(&dataset.version, "future", 1),
            SOURCE.replacen("@mdn/browser-compat-data", "other", 1),
        ] {
            assert!(decode(&changed, SELECTIONS).is_none());
            assert_ne!(
                super::super::target_source_digest(&changed),
                super::super::target_source_digest(SOURCE)
            );
        }
        assert_eq!(bounds("15.2-15.3"), Some(([15, 2], [15, 3])));
        for v in ["TP", "15.2-unknown", "15.3-15.1", "15.1.2", "15.2-15.3-16"] {
            assert!(bounds(v).is_none());
        }
    }

    fn observe(
        dataset: &Intervals,
        query: &str,
        condition: &str,
    ) -> Result<(bool, String), String> {
        let d = super::super::resolve_browserslist(&[query], &super::super::Opts::default())
            .map_err(|e| e.to_string())?;
        let syntax = policy_with(dataset, &d);
        let mut ctx = TransformExecutionContextV0 {
            resolved_target_syntax: Some(std::sync::Arc::new(syntax)),
            ..Default::default()
        };
        let cap = ctx.supports_target_capability.get_or_insert_default();
        cap.supports_color_mix = dataset
            .rows
            .get("color_mix")
            .is_some_and(|r| r.all(&d, false));
        let source = format!("@supports (color:{condition}) {{ .probe {{color:green}} }}");
        let checked = check_static_supports_conditions(&source, StyleDialect::Css, &ctx);
        let [guard] = checked.as_slice() else {
            return Err(format!("lost guard {source}"));
        };
        let out = execute_transform_passes_on_source_with_dialect_and_context(
            &source,
            StyleDialect::Css,
            &[TransformPassKind::SupportsStaticEval],
            &ctx,
        );
        assert_eq!(
            guard.witness.provenance_preserved,
            !out.output_css.contains("@supports")
        );
        assert!(out.output_css.contains("color:green"));
        Ok((guard.witness.provenance_preserved, out.output_css))
    }

    #[test]
    fn omission_requires_an_ended_restriction_for_every_release() -> Result<(), String> {
        let mix = "color-mix(red,blue)";
        let explicit = "color-mix(in srgb,red,blue)";
        let current = decode(SOURCE, SELECTIONS).ok_or("invalid current source")?;
        // BCD 8.1.12 had no requires_color_interpolation_method subfeature.
        // Its absence cannot prove the syntax is supported.
        let mut prior = decode(SOURCE, SELECTIONS).ok_or("missing projection")?;
        prior.rows.remove("mixRequiresSpace");
        for q in [
            "chrome 144",
            "chrome 145",
            "firefox 147",
            "chrome 145, safari 26.1",
        ] {
            for value in [mix, explicit] {
                let old = observe(&prior, q, value)?;
                let now = observe(&current, q, value)?;
                eprintln!("historical projection {q} {value} {old:?} -> {now:?}");
                assert_eq!(old.0, value == explicit);
                assert_eq!(
                    now.0,
                    value == explicit || matches!(q, "chrome 145" | "firefox 147")
                );
            }
        }
        let mut changed = decode(SOURCE, SELECTIONS).ok_or("missing projection")?;
        let restriction = changed
            .rows
            .get_mut("mixRequiresSpace")
            .and_then(|r| r.targets.get_mut("chrome"))
            .and_then(|v| v.first_mut())
            .ok_or("missing interval")?;
        restriction.until = Some([146, 0]);
        assert!(!observe(&changed, "chrome 145", mix)?.0);
        assert!(observe(&changed, "chrome 146", mix)?.0);
        assert_eq!(
            observe(&changed, "chrome 145", explicit)?,
            observe(&current, "chrome 145", explicit)?
        );
        for status in [
            Status::Partial,
            Status::Flag,
            Status::Alternative,
            Status::Prefix,
            Status::Unknown,
        ] {
            let row = changed
                .rows
                .get_mut("color_mix")
                .and_then(|r| r.targets.get_mut("chrome"))
                .and_then(|v| v.first_mut())
                .ok_or("missing interval")?;
            row.status = status;
            assert!(!observe(&changed, "chrome 145, firefox 147", explicit)?.0);
        }
        changed.rows.remove("color_mix");
        assert!(!observe(&changed, "chrome 145", explicit)?.0);
        let editorial = format!("{SOURCE}\n");
        assert_ne!(
            super::super::target_source_digest(&editorial),
            super::super::target_source_digest(SOURCE)
        );
        let copy = decode(&editorial, SELECTIONS).ok_or("editorial delta")?;
        assert_eq!(
            observe(&copy, "chrome 145", mix)?,
            observe(&current, "chrome 145", mix)?
        );
        Ok(())
    }
}
