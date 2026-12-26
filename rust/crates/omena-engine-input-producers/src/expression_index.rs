//! Expression ids are local to the source which declared them. An entry with
//! two owners or two observations is ambiguous even if their values agree.
use std::collections::BTreeMap;

use crate::{ClassExpressionInputV2, EngineInputV2, TypeFactEntryV2};

#[derive(Default)]
struct Evidence<'a> {
    declaration: Option<&'a ClassExpressionInputV2>,
    observation: Option<&'a TypeFactEntryV2>,
    ambiguous: bool,
}

#[derive(Default)]
pub struct ExpressionIndex<'a> {
    entries: BTreeMap<(&'a str, &'a str), Evidence<'a>>,
}

impl EngineInputV2 {
    pub fn expression_index(&self) -> ExpressionIndex<'_> {
        let mut index = ExpressionIndex::default();
        for source in &self.sources {
            for expression in &source.document.class_expressions {
                let entry = index
                    .entries
                    .entry((&source.file_path, &expression.id))
                    .or_default();
                entry.ambiguous |= entry.declaration.replace(expression).is_some();
            }
        }
        for fact in &self.type_facts {
            let entry = index
                .entries
                .entry((&fact.file_path, &fact.expression_id))
                .or_default();
            entry.ambiguous |= entry.observation.replace(fact).is_some();
        }
        index
    }
}

impl<'a> ExpressionIndex<'a> {
    pub fn get(&self, owner: &str, id: &str) -> Option<&'a ClassExpressionInputV2> {
        self.entries
            .get(&(owner, id))
            .filter(|entry| !entry.ambiguous)?
            .declaration
    }

    pub fn pair(
        &self,
        owner: &str,
        id: &str,
    ) -> Option<(&'a ClassExpressionInputV2, &'a TypeFactEntryV2)> {
        let entry = self
            .entries
            .get(&(owner, id))
            .filter(|entry| !entry.ambiguous)?;
        Some((entry.declaration?, entry.observation?))
    }

    pub fn unresolved_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|((path, id), e)| {
                path.trim().is_empty()
                    || id.trim().is_empty()
                    || e.ambiguous
                    || e.declaration.is_none()
                    || e.observation.is_none()
            })
            .count()
    }
}
