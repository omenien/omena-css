//! On-demand proposals from the rule that emitted a surviving diagnostic.
//! A wire diagnostic is never edit authority.
use super::shared::*;
use super::{OmenaQueryStyleDiagnosticsRequestV0, summarize_with_repairs};
use crate::OmenaQueryWorkspaceTextEditV0;

/// The host must still check workspace scope, document freshness and
/// non-overwriting file creation. A specifier is not a file system path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OmenaQueryStyleRepairV0 {
    CreateModule {
        specifier: String,
        candidates: Vec<String>,
    },
    Insert {
        label: String,
        edit: OmenaQueryWorkspaceTextEditV0,
    },
}

#[derive(Debug, PartialEq, Eq)]
enum RepairTarget {
    Module(String, Vec<String>),
    Selector(String, String),
    Value(String, String),
    Definition(String, String, String),
}

type Key = (&'static str, ParserRangeV0, String);
#[derive(Default)]
pub(in crate::style) struct Sites {
    records: BTreeMap<Key, Option<RepairTarget>>,
    documents: BTreeMap<String, Option<OmenaQueryStyleFactEntry>>,
}

fn key(diagnostic: &OmenaQueryStyleDiagnosticV0) -> Key {
    (
        diagnostic.code,
        diagnostic.range,
        diagnostic.message.clone(),
    )
}

impl Sites {
    pub(super) fn attach_documents(&mut self, entries: &[OmenaQueryStyleFactEntry]) {
        // Keep only shared handles. Duplicate identities are not editable.
        for entry in entries {
            self.documents
                .entry(entry.style_path.clone())
                .and_modify(|e| *e = None)
                .or_insert_with(|| Some(entry.clone()));
        }
    }

    fn record(&mut self, diagnostic: &OmenaQueryStyleDiagnosticV0, site: RepairTarget) {
        self.records
            .entry(key(diagnostic))
            .and_modify(|old| {
                if old.as_ref() != Some(&site) {
                    *old = None;
                }
            })
            .or_insert(Some(site));
    }

    pub(super) fn module(
        &mut self,
        d: Option<&OmenaQueryStyleDiagnosticV0>,
        specifier: &str,
        candidates: Vec<String>,
    ) {
        if let Some(d) = d {
            self.record(d, RepairTarget::Module(specifier.into(), candidates));
        }
    }

    pub(super) fn selector(
        &mut self,
        d: Option<&OmenaQueryStyleDiagnosticV0>,
        uri: &str,
        name: &str,
    ) {
        if let Some(d) = d
            && is_sass_member_identifier(name, false)
        {
            self.record(d, RepairTarget::Selector(uri.into(), name.into()));
        }
    }

    pub(super) fn value(&mut self, d: Option<&OmenaQueryStyleDiagnosticV0>, uri: &str, name: &str) {
        if let Some(d) = d
            && is_sass_member_identifier(name, false)
        {
            self.record(d, RepairTarget::Value(uri.into(), name.into()));
        }
    }

    pub(super) fn keyframes(&mut self, d: &OmenaQueryStyleDiagnosticV0, uri: &str, name: &str) {
        if is_sass_member_identifier(name, false) {
            self.record(
                d,
                RepairTarget::Definition(
                    uri.into(),
                    format!("@keyframes {name}"),
                    format!("@keyframes {name} {{\n}}"),
                ),
            );
        }
    }

    pub(super) fn symbol(
        &mut self,
        d: Option<&OmenaQueryStyleDiagnosticV0>,
        uri: &str,
        kind: &str,
        name: &str,
    ) {
        let Some(d) = d else { return };
        if !is_sass_member_identifier(name, kind == "variable") {
            return;
        }
        let (label, stub) = match kind {
            "variable" if uri.ends_with(".less") => (format!("@{name}"), format!("@{name}: ;")),
            "variable" if uri.ends_with(".scss") => (format!("${name}"), format!("${name}: ;")),
            "mixin" if uri.ends_with(".scss") => {
                (format!("@mixin {name}"), format!("@mixin {name}() {{\n}}"))
            }
            "function" if uri.ends_with(".scss") => (
                format!("@function {name}"),
                format!("@function {name}() {{\n  @return null;\n}}"),
            ),
            _ => return,
        };
        self.record(d, RepairTarget::Definition(uri.into(), label, stub));
    }
}

impl OmenaQueryStyleDiagnosticsRequestV0<'_> {
    /// Compute repair targets from the same parsed facts, resolution and
    /// suppression decisions that produced the current diagnostic.
    pub fn diagnostic_repairs(
        &self,
    ) -> Vec<(OmenaQueryStyleDiagnosticV0, OmenaQueryStyleRepairV0)> {
        let mut sites = Sites::default();
        let Some(summary) = summarize_with_repairs(self, Some(&mut sites)) else {
            return Vec::new();
        };
        summary
            .diagnostics
            .into_iter()
            .filter_map(|d| {
                let site = sites.records.remove(&key(&d)).flatten();
                let repair = project(&d, site, &sites.documents)?;
                Some((d, repair))
            })
            .collect()
    }
}

fn project(
    d: &OmenaQueryStyleDiagnosticV0,
    site: Option<RepairTarget>,
    sources: &BTreeMap<String, Option<OmenaQueryStyleFactEntry>>,
) -> Option<OmenaQueryStyleRepairV0> {
    let document = |uri: &str| {
        if uri.ends_with(".sass") {
            return None;
        }
        let doc = sources.get(uri)?.as_ref()?.document();
        doc.parsed().errors().is_empty().then_some(doc)
    };
    let insert = |label, uri, range, new_text| {
        Some(OmenaQueryStyleRepairV0::Insert {
            label,
            edit: OmenaQueryWorkspaceTextEditV0 {
                uri,
                range,
                new_text,
            },
        })
    };
    if let Some(fix) = &d.create_custom_property {
        document(&fix.uri)?;
        let mut label = String::new();
        fix.property_name.write_into(&mut label).ok()?;
        return insert(label, fix.uri.clone(), fix.range, fix.new_text.clone());
    }
    match site? {
        RepairTarget::Module(specifier, candidates) => {
            Some(OmenaQueryStyleRepairV0::CreateModule {
                specifier,
                candidates,
            })
        }
        RepairTarget::Selector(uri, name) => {
            let fix = summarize_omena_query_missing_selector_diagnostic(
                &uri,
                document(&uri)?.text(),
                &name,
                d.range,
            )
            .create_selector?;
            insert(format!(".{name}"), uri, fix.range, fix.new_text)
        }
        RepairTarget::Value(uri, name) => {
            let doc = document(&uri)?;
            let (range, stub) = definition_site(doc, true, &format!("@value {name}: ;"))?;
            insert(format!("@value {name}"), uri, range, stub)
        }
        RepairTarget::Definition(uri, label, stub) => {
            let (range, stub) = definition_site(document(&uri)?, false, &stub)?;
            insert(label, uri, range, stub)
        }
    }
}

// Anchor on complete top-level statements. Inserting before @charset,
// @use or @namespace invalidates the program. Never infer their extent
// from lines, semicolons in strings, or the text of the diagnostic.
fn definition_site(
    document: &omena_parser::ParsedStyleDocumentV0,
    value: bool,
    stub: &str,
) -> Option<(ParserRangeV0, String)> {
    use omena_syntax::SyntaxKind as Kind;
    let source = document.text();
    let mut offset = source
        .strip_prefix('\u{feff}')
        .map_or(0, |rest| source.len() - rest.len());
    for node in document.parsed().syntax().descendants() {
        let prelude = matches!(
            node.kind(),
            Kind::CharsetRule
                | Kind::NamespaceRule
                | Kind::ImportRule
                | Kind::ScssUseRule
                | Kind::ScssForwardRule
        );
        let binding = value
            && matches!(
                node.kind(),
                Kind::CssModuleExportBlock | Kind::CssModuleImportBlock
            );
        if !(prelude || binding) {
            continue;
        }
        if !node.ancestors().skip(1).all(|p| {
            matches!(
                p.kind(),
                Kind::Root
                    | Kind::Stylesheet
                    | Kind::ScssStylesheet
                    | Kind::LessStylesheet
                    | Kind::RuleList
            )
        }) {
            if prelude {
                return None;
            }
            continue;
        }
        let end = usize::from(node.text_range().end());
        if !source.get(..end)?.trim_end().ends_with(';') {
            if binding {
                continue;
            }
            return None;
        }
        offset = offset.max(end);
    }
    let pos = parser_position_for_byte_offset(source, offset);
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let stub = stub.replace('\n', newline);
    let mut text = String::new();
    if offset > 0 && !source[..offset].ends_with(['\n', '\u{feff}']) {
        text.push_str(newline)
    }
    text.push_str(&stub);
    if offset == 0 || (offset < source.len() && !source[offset..].starts_with(['\r', '\n'])) {
        text.push_str(newline);
        if !value && !source[offset..].trim().is_empty() {
            text.push_str(newline)
        }
    }
    Some((
        ParserRangeV0 {
            start: pos,
            end: pos,
        },
        text,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OmenaQueryDiagnosticSuppressionModeV0;

    fn proposals(sources: &[OmenaQueryStyleSourceInputV0]) -> Vec<OmenaQueryStyleRepairV0> {
        OmenaQueryStyleDiagnosticsRequestV0 {
            target_style_path: &sources[0].style_path,
            style_sources: sources,
            source_documents: &[],
            package_manifests: &[],
            classname_transform: None,
            external_mode: super::super::OmenaQueryExternalModuleModeV0::Auto,
            external_sifs: &[],
            resolution_inputs: &Default::default(),
            suppression_mode: OmenaQueryDiagnosticSuppressionModeV0::Apply,
            source_corpus_complete: false,
        }
        .diagnostic_repairs()
        .into_iter()
        .map(|(_, repair)| repair)
        .collect()
    }

    fn scss(name: &str, text: &str) -> OmenaQueryStyleSourceInputV0 {
        OmenaQueryStyleSourceInputV0 {
            style_path: format!("file:///workspace/{name}.module.scss"),
            style_source: text.to_string(),
        }
    }

    fn insertions(repairs: Vec<OmenaQueryStyleRepairV0>) -> Vec<OmenaQueryWorkspaceTextEditV0> {
        let count = repairs.len();
        let edits = repairs
            .into_iter()
            .filter_map(|r| match r {
                OmenaQueryStyleRepairV0::Insert { edit, .. } => Some(edit),
                OmenaQueryStyleRepairV0::CreateModule { .. } => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(count, edits.len(), "unexpected file creation");
        edits
    }

    #[test]
    fn repair_uses_statement_boundaries_and_preserves_the_module_prelude() {
        let prelude = "/* 🌊 */ @use 'sass:math';";
        let mut styles = [scss(
            "A",
            &format!("{prelude}\r\n.a {{ animation: fade 2s; color: $missing; }}"),
        )];
        let repairs = proposals(&styles);
        assert_eq!(repairs.len(), 2, "{repairs:?}");
        for edit in insertions(repairs) {
            assert_eq!(edit.range.start, edit.range.end);
            assert_eq!(edit.range.start.line, 0);
            assert_eq!(edit.range.start.character, prelude.encode_utf16().count());
            assert!(edit.new_text.starts_with("\r\n"));
        }
        styles[0] = scss("A", ".a { color: other.$missing; }");
        assert!(
            proposals(&styles).is_empty(),
            "never create a local declaration for a namespaced read"
        );
        styles[0] = scss(
            "A",
            "/* omena-ignore-next-line missingKeyframes [reason: 'external'] */\n.a { animation-name: fade; }",
        );
        assert!(proposals(&styles).is_empty());
    }

    #[test]
    fn repairs_follow_remote_names_not_aliases_and_use_latest_targets() {
        let mut styles = [
            scss(
                "A",
                "@value remote as mine from './B.module.scss'; .a { composes: ghost from './B.module.scss'; color:mine; }",
            ),
            scss("B", "@value known: red;\n.alive {}"),
        ];
        let repairs = proposals(&styles);
        assert_eq!(repairs.len(), 2, "{repairs:?}");
        let mut applied = styles[1].style_source.clone();
        let mut edits = insertions(repairs);
        assert!(edits.iter().all(|edit| edit.uri == styles[1].style_path));
        edits.sort_by_key(|edit| std::cmp::Reverse(edit.range));
        for edit in edits {
            let start = edit.range.start;
            let offset = applied
                .split_inclusive('\n')
                .take(start.line)
                .map(str::len)
                .sum::<usize>()
                + start.character;
            applied.insert_str(offset, &edit.new_text);
        }
        assert_eq!(
            applied,
            "@value known: red;\n@value remote: ;\n.alive {}\n\n.ghost {\n}\n"
        );
        styles[1].style_source = applied.replace("remote: ;", "remote: blue;");
        assert!(proposals(&styles).is_empty());
    }
}
