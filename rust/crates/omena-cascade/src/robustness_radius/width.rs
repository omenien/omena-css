//! Finite partition of the nonnegative width axis for each unit. A conjunction
//! is true on one inclusive interval. Test each boundary and both neighbours,
//! including fractional viewports between consecutive integer boundaries.
use super::*;
use crate::GuardedCascadeConditionKindV0;

#[derive(Default)]
pub(super) struct WidthPartition {
    groups: Vec<(Vec<usize>, BTreeSet<Vec<bool>>)>,
}

#[derive(Clone, Copy)]
struct Range {
    lo: u64,
    hi: u64,
}
impl Range {
    fn contains(self, x: u64) -> bool {
        self.lo <= x && x <= self.hi
    }
    fn empty(self) -> bool {
        self.lo > self.hi
    }
}

impl WidthPartition {
    pub(super) fn derive(
        fragment: &GuardedCascadeFragmentV0<CascadeKey>,
        atoms: &[String],
    ) -> (Self, GuardedCascadeRealisabilityModelV0) {
        let mut groups = BTreeMap::<String, Vec<(usize, Range)>>::new();
        for (i, atom) in atoms.iter().enumerate() {
            let mut kinds = fragment
                .candidates()
                .iter()
                .flat_map(|d| d.conditions())
                .filter(|c| c.atom() == atom)
                .peekable();
            if kinds.peek().is_some()
                && kinds.all(|c| c.kind() == GuardedCascadeConditionKindV0::Media)
                && let Some((unit, range)) = parse_width_bounds(atom)
            {
                groups.entry(unit).or_default().push((i, range));
            }
        }
        let mut model = GuardedCascadeRealisabilityModelV0 {
            derivation: "sameUnitWidthIntervalPartition",
            always_false_atoms: Vec::new(),
            implications: Vec::new(),
        };
        let mut partition = Self::default();
        for group in groups.values() {
            let mut points = BTreeSet::from([0]);
            for &(i, range) in group {
                if range.empty() {
                    model.always_false_atoms.push(atoms[i].clone());
                    continue;
                }
                for x in [range.lo, range.hi] {
                    points.extend([x.saturating_sub(1), x, x.saturating_add(1)]);
                }
                for &(j, other) in group {
                    if i != j && range.lo >= other.lo && range.hi <= other.hi {
                        model
                            .implications
                            .push(GuardedCascadeConditionImplicationV0 {
                                antecedent_atom: atoms[i].clone(),
                                consequent_atom: atoms[j].clone(),
                            });
                    }
                }
            }
            let patterns = points
                .into_iter()
                .map(|x| group.iter().map(|(_, r)| r.contains(x)).collect())
                .collect();
            partition
                .groups
                .push((group.iter().map(|(i, _)| *i).collect(), patterns));
        }
        (partition, model)
    }
    pub(super) fn admits(&self, assignment: &[bool]) -> bool {
        self.groups.iter().all(|(indices, patterns)| {
            patterns.iter().any(|pattern| {
                indices
                    .iter()
                    .zip(pattern)
                    .all(|(&i, &v)| assignment[i] == v)
            })
        })
    }
}

// Admit only a complete positive conjunction. Treat unsupported syntax, other
// features and unproven media kinds as independent propositional atoms.
fn parse_width_bounds(atom: &str) -> Option<(String, Range)> {
    let lower = atom.to_ascii_lowercase();
    let mut text = lower.trim_ascii();
    if let Some(rest) = text.strip_prefix("@media") {
        if !rest.starts_with([' ', '\t', '\n', '\r', '\x0c']) {
            return None;
        }
        text = rest.trim_ascii_start();
    }
    let mut unit = None;
    let mut range = Range {
        lo: 0,
        hi: u64::MAX,
    };
    loop {
        let (term, rest) = text.strip_prefix('(')?.split_once(')')?;
        let (key, value) = term.split_once(':')?;
        let value = value.trim_ascii();
        let n = value.bytes().take_while(u8::is_ascii_digit).count();
        let (digits, suffix) = value.split_at(n);
        if !matches!(suffix, "px" | "em" | "rem") || unit.is_some_and(|prev| prev != suffix) {
            return None;
        }
        unit = Some(suffix);
        let x = u64::from(digits.parse::<u32>().ok()?) * 2;
        match key.trim_ascii() {
            "min-width" => range.lo = range.lo.max(x),
            "max-width" => range.hi = range.hi.min(x),
            _ => return None,
        }
        if rest.is_empty() {
            return Some((suffix.to_owned(), range));
        }
        let after = rest.trim_ascii_start().strip_prefix("and")?;
        if after.trim_ascii_start() == after || rest.trim_ascii_start() == rest {
            return None;
        }
        text = after.trim_ascii_start();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn width_conjunction_grammar_consumes_the_entire_guard() {
        for text in [
            "@media (max-width: 768px), (min-width: 1200px)",
            "@media (max-width: 768px) or (min-width: 1200px)",
            "@media not (min-width: 1200px)",
            "@media (min-width: 20.5px)",
            "@media (min-width: 30px) and (orientation: portrait)",
            "@supports (min-width: 1200px)",
            "(min-width: 5px) and (max-width: 2em)",
        ] {
            assert!(parse_width_bounds(text).is_none(), "{text}");
        }
    }
}
