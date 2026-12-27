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
    documents: BTreeMap<String, Option<RepairDocument>>,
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
                .or_insert_with(|| {
                    Some(RepairDocument {
                        entry: entry.clone(),
                        anchors: Default::default(),
                    })
                });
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
    sources: &BTreeMap<String, Option<RepairDocument>>,
) -> Option<OmenaQueryStyleRepairV0> {
    let document = |uri: &str| {
        if uri.ends_with(".sass") {
            return None;
        }
        let doc = sources.get(uri)?.as_ref()?;
        doc.entry
            .document()
            .parsed()
            .errors()
            .is_empty()
            .then_some(doc)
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
            let doc = document(&uri)?;
            let fix =
                source_refs::summarize_omena_query_missing_selector_diagnostic_with_line_index(
                    &uri,
                    doc.entry.document().text(),
                    doc.entry.document_line_index(),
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

// The entry owns exactly one input revision. Never consult another
// revision's positions or rescan this tree for each diagnostic.
struct RepairDocument {
    entry: OmenaQueryStyleFactEntry,
    anchors: std::cell::OnceCell<Option<DefinitionAnchors>>,
}

struct DefinitionAnchors {
    declaration: InsertionPoint,
    value: InsertionPoint,
    newline: &'static str,
}

struct InsertionPoint {
    position: ParserPositionV0,
    leading_break: bool,
    trailing_breaks: usize,
}

// Anchor on complete top-level statements. Inserting before @charset,
// @use or @namespace invalidates the program. Never infer their extent
// from lines, semicolons in strings, or the text of the diagnostic.
fn definition_anchors(doc: &RepairDocument) -> Option<DefinitionAnchors> {
    let document = doc.entry.document();
    use omena_syntax::SyntaxKind as Kind;
    let source = document.text();
    let mut offset = source
        .strip_prefix('\u{feff}')
        .map_or(0, |rest| source.len() - rest.len());
    let mut last_binding = 0;
    for node in document.parsed().syntax().descendants() {
        let prelude = matches!(
            node.kind(),
            Kind::CharsetRule
                | Kind::NamespaceRule
                | Kind::ImportRule
                | Kind::ScssUseRule
                | Kind::ScssForwardRule
        );
        let binding = matches!(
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
        if binding {
            last_binding = last_binding.max(end);
        } else {
            offset = offset.max(end);
        }
    }
    let point = |at: usize, value: bool| {
        let trailing = at == 0 || (at < source.len() && !source[at..].starts_with(['\r', '\n']));
        InsertionPoint {
            position: parser_position_for_byte_offset_with_line_index(
                source,
                doc.entry.document_line_index(),
                at,
            ),
            leading_break: at > 0 && !source[..at].ends_with(['\n', '\u{feff}']),
            trailing_breaks: usize::from(trailing)
                + usize::from(trailing && !value && !source[at..].trim().is_empty()),
        }
    };
    Some(DefinitionAnchors {
        declaration: point(offset, false),
        value: point(offset.max(last_binding), true),
        newline: if source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        },
    })
}

fn definition_site(
    doc: &RepairDocument,
    value: bool,
    stub: &str,
) -> Option<(ParserRangeV0, String)> {
    let anchors = doc
        .anchors
        .get_or_init(|| definition_anchors(doc))
        .as_ref()?;
    let point = if value {
        &anchors.value
    } else {
        &anchors.declaration
    };
    let newline = anchors.newline;
    let mut text = String::new();
    if point.leading_break {
        text.push_str(newline);
    }
    text.push_str(&stub.replace('\n', newline));
    for _ in 0..point.trailing_breaks {
        text.push_str(newline);
    }
    Some((
        ParserRangeV0 {
            start: point.position,
            end: point.position,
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
    fn fact_entries_share_resident_coordinates_after_the_owner_is_dropped() {
        let source = "/* 🌊 */\r\n.button { color: red }";
        let resident = ResidentStyleV0::new("A.module.scss", source, OmenaParserStyleDialect::Scss);
        LINE_INDEX_BUILD_COUNT.set(0);
        let entry = resident.entry().clone();
        assert!(std::ptr::eq(
            entry.document_line_index(),
            resident.line_index()
        ));
        drop(resident);
        let end = end_of_source_range_with_line_index(source, entry.document_line_index());
        assert_eq!(end.start.line, 1);
        assert_eq!(end.start.character, ".button { color: red }".len());
        assert_eq!(LINE_INDEX_BUILD_COUNT.get(), 1);
    }

    #[test]
    fn repairs_share_target_index_across_selector_and_definition_sites() {
        let base = scss("B", "/* 🐚 */ @value known: red;\r\n.alive {}");
        let mut counts = Vec::new();
        for n in [1, 32] {
            let mut source = String::new();
            for i in 0..n {
                source.push_str(&format!("@value tone{i} from './B.module.scss';\n"));
            }
            source.push_str(".a { composes: ghost from './B.module.scss'; }");
            LINE_INDEX_BUILD_COUNT.set(0);
            let edits = insertions(proposals(&[scss("A", &source), base.clone()]));
            counts.push(LINE_INDEX_BUILD_COUNT.get());
            assert_eq!(edits.len(), n + 1);
            let end = "/* 🐚 */ @value known: red;".encode_utf16().count();
            for edit in edits {
                assert_eq!(edit.uri, base.style_path);
                if edit.new_text.contains(".ghost") {
                    assert_eq!(edit.range.start.line, 1);
                    assert_eq!(edit.range.start.character, ".alive {}".len());
                } else {
                    assert_eq!(edit.range.start.line, 0);
                    assert_eq!(edit.range.start.character, end);
                }
            }
        }
        assert_eq!(counts[0], counts[1]);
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
