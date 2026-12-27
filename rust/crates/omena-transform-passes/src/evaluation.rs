//! The execution boundary owns both the native evaluation and the input it evaluated.
//! Wire results are reports. They cannot recreate an in-process evaluation.
use crate::model::*;
use crate::registry::{
    inline_css_imports, inline_css_imports_for_static_module_evaluation,
    restore_less_inline_literal_placeholders,
};
use omena_parser::StyleDialect as OmenaParserStyleDialect;
use omena_scss_eval::{
    OmenaScssEvalStaticStylesheetEvaluationV0,
    derive_static_stylesheet_module_evaluation as derive_omena_scss_eval_static_stylesheet_module_evaluation,
};
use std::{borrow::Cow, collections::BTreeMap, sync::Arc};
pub mod scss_module_rules;
mod scss_use_inlining;
pub use scss_use_inlining::derive_scss_use_aware_static_stylesheet_module_evaluation_source;
#[derive(Debug, Clone)]
pub struct StaticScssModuleUseEvaluation {
    pub source: String,
    pub use_rule_ordinal: usize,
    pub module_identity_key: String,
    pub namespace_kind: Option<&'static str>,
    pub namespace: Option<String>,
    pub module_output_css: String,
    pub variable_exports: BTreeMap<String, String>,
}

/// Bound to the evaluator input and its resolved imports. Only preparation from
/// source can issue this record. Public query calls always prepare their own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedStylesheetV0(Arc<PreparedStylesheet>);
#[derive(Debug, PartialEq, Eq)]
struct PreparedStylesheet {
    dialect: OmenaParserStyleDialect,
    source: String,
    inlined: Option<String>,
    imports: Vec<TransformImportInlineV0>,
    result: TransformModuleEvaluationV0,
}
impl PreparedStylesheetV0 {
    pub fn prepare(
        source: &str,
        dialect: OmenaParserStyleDialect,
        imports: &[TransformImportInlineV0],
        uses: &[StaticScssModuleUseEvaluation],
    ) -> Result<Option<Self>, omena_scss_eval::StableNodeKeyCollisionErrorV0> {
        let Some(result) = derive_static_stylesheet_module_evaluation_for_transform_context(
            source, dialect, imports, uses,
        )?
        else {
            return Ok(None);
        };
        let inlined = (!imports.is_empty())
            .then(|| inline_css_imports(source, dialect, imports).0)
            .filter(|css| css != source);
        Ok(Some(Self(Arc::new(PreparedStylesheet {
            dialect,
            source: source.to_owned(),
            inlined,
            imports: imports.to_vec(),
            result,
        }))))
    }
    pub fn evaluation(&self) -> &TransformModuleEvaluationV0 {
        &self.0.result
    }
    pub(crate) fn admits(
        &self,
        source: &str,
        dialect: OmenaParserStyleDialect,
        imports: &[TransformImportInlineV0],
        result: &TransformModuleEvaluationV0,
    ) -> bool {
        self.0.dialect == dialect
            && self.0.imports == imports
            && (self.0.source == source || self.0.inlined.as_deref() == Some(source))
            && &self.0.result == result
    }
}

fn derive_static_stylesheet_module_evaluation_for_transform_context(
    style_source: &str,
    dialect: OmenaParserStyleDialect,
    import_inlines: &[TransformImportInlineV0],
    scss_module_uses: &[StaticScssModuleUseEvaluation],
) -> Result<Option<TransformModuleEvaluationV0>, omena_scss_eval::StableNodeKeyCollisionErrorV0> {
    let import_aware_source = derive_import_aware_static_stylesheet_module_evaluation_source(
        style_source,
        dialect,
        import_inlines,
    );
    let evaluation_source = derive_scss_use_aware_static_stylesheet_module_evaluation_source(
        import_aware_source.source.as_ref(),
        dialect,
        scss_module_uses,
    );
    // @use ordinals for workspace modules belong to the authored source.
    // Only lower built-ins once these occurrences have been consumed.
    let evaluation_source = if matches!(
        dialect,
        OmenaParserStyleDialect::Scss | OmenaParserStyleDialect::Sass
    ) && evaluation_source.contains("sass:")
        && omena_parser::lex(evaluation_source.as_ref(), dialect)
            .tokens()
            .iter()
            .any(|t| t.kind == omena_syntax::SyntaxKind::AtKeyword && t.text == "@use")
    {
        let Some(reduced) =
            omena_scss_eval::prepare_static_sass_builtins(evaluation_source.as_ref(), dialect)
        else {
            return Ok(None);
        };
        Cow::Owned(reduced)
    } else {
        evaluation_source
    };
    if let Some(evaluation) =
        derive_static_stylesheet_module_evaluation(evaluation_source.as_ref(), dialect)?
    {
        let native_edit_output = evaluation.native_edit_output.as_deref().map(|output| {
            restore_less_inline_literal_placeholders(
                output,
                &import_aware_source.less_inline_literal_placeholders,
            )
        });
        let oracle = evaluation.oracle;
        return Ok(Some(TransformModuleEvaluationV0 {
            evaluator: evaluation.evaluator,
            product_output_source: evaluation.product_output_source,
            evaluated_css: restore_less_inline_literal_placeholders(
                evaluation.evaluated_css.as_str(),
                &import_aware_source.less_inline_literal_placeholders,
            ),
            native_edit_output,
            native_replacements: evaluation.native_replacements,
            native_edits: evaluation.native_edits,
            oracle,
        }));
    }
    Ok((evaluation_source.as_ref() != style_source).then(|| {
        let output = restore_less_inline_literal_placeholders(
            evaluation_source.as_ref(),
            &import_aware_source.less_inline_literal_placeholders,
        );
        TransformModuleEvaluationV0 {
            evaluator: static_stylesheet_module_system_evaluator_label(dialect).to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: output.clone(),
            native_edit_output: Some(output),
            native_replacements: Vec::new(),
            native_edits: Vec::new(),
            oracle: Some(static_stylesheet_module_system_zero_divergence_oracle()),
        }
    }))
}

fn static_stylesheet_module_system_zero_divergence_oracle() -> TransformModuleEvaluationOracleV0 {
    TransformModuleEvaluationOracleV0 {
        mode: "oracleOnly".to_string(),
        product_output_source: "legacyEvaluatedCss".to_string(),
        divergence_count: 0,
        all_legacy_declaration_values_preserved: true,
        ..TransformModuleEvaluationOracleV0::default()
    }
}

struct StaticModuleEvaluationSource<'a> {
    source: Cow<'a, str>,
    less_inline_literal_placeholders: Vec<TransformLessInlineLiteralPlaceholderV0>,
}

fn derive_import_aware_static_stylesheet_module_evaluation_source<'a>(
    style_source: &'a str,
    dialect: OmenaParserStyleDialect,
    import_inlines: &[TransformImportInlineV0],
) -> StaticModuleEvaluationSource<'a> {
    if import_inlines.is_empty() {
        return StaticModuleEvaluationSource {
            source: Cow::Borrowed(style_source),
            less_inline_literal_placeholders: Vec::new(),
        };
    }
    let (inlined_source, mutation_count, less_inline_literal_placeholders) = if dialect
        == OmenaParserStyleDialect::Less
    {
        let (inlined_source, mutation_count, placeholders) =
            inline_css_imports_for_static_module_evaluation(style_source, dialect, import_inlines);
        (inlined_source, mutation_count, placeholders)
    } else {
        let (inlined_source, mutation_count) =
            inline_css_imports(style_source, dialect, import_inlines);
        (inlined_source, mutation_count, Vec::new())
    };
    if mutation_count == 0 {
        StaticModuleEvaluationSource {
            source: Cow::Borrowed(style_source),
            less_inline_literal_placeholders,
        }
    } else {
        StaticModuleEvaluationSource {
            source: Cow::Owned(inlined_source),
            less_inline_literal_placeholders,
        }
    }
}

fn static_stylesheet_module_system_evaluator_label(
    dialect: OmenaParserStyleDialect,
) -> &'static str {
    match dialect {
        OmenaParserStyleDialect::Scss | OmenaParserStyleDialect::Sass => {
            "omena-query-static-scss-module-system-evaluator"
        }
        OmenaParserStyleDialect::Less => "omena-query-static-less-module-system-evaluator",
        OmenaParserStyleDialect::Css => "omena-query-static-css-module-system-evaluator",
    }
}

pub fn derive_static_stylesheet_module_evaluation(
    style_source: &str,
    dialect: OmenaParserStyleDialect,
) -> Result<Option<TransformModuleEvaluationV0>, omena_scss_eval::StableNodeKeyCollisionErrorV0> {
    let Some(evaluation) =
        derive_omena_scss_eval_static_stylesheet_module_evaluation(style_source, dialect)?
    else {
        return Ok(None);
    };
    // NOTE: `all_legacy_declaration_values_preserved` is a value-WELL-FORMEDNESS self-check on the
    // native-edit output (every native-emitted declaration value canonically round-trips). External
    // Sass/Less agreement is witnessed by the separate `externalDifferential` gate for its covered
    // fixture slices, not by this in-process adapter check. See `summarize_omena_scss_eval_oracle`.
    debug_assert!(
        evaluation.oracle.all_legacy_declaration_values_preserved,
        "native-emitted value failed canonical round-trip self-check"
    );
    let oracle = transform_module_evaluation_oracle(&evaluation);
    Ok(Some(TransformModuleEvaluationV0 {
        evaluator: evaluation.evaluator.to_string(),
        product_output_source: Some(evaluation.product_output_source.to_string()),
        evaluated_css: evaluation.evaluated_css,
        native_edit_output: Some(evaluation.native_edit_output),
        native_replacements: evaluation
            .resolved_replacements
            .into_iter()
            .map(transform_module_evaluation_native_replacement)
            .collect(),
        native_edits: evaluation
            .native_edits
            .into_iter()
            .map(transform_module_evaluation_native_edit)
            .collect(),
        oracle: Some(oracle),
    }))
}

fn transform_module_evaluation_native_replacement(
    replacement: omena_scss_eval::OmenaScssEvalResolvedReplacementV0,
) -> TransformModuleEvaluationNativeReplacementV0 {
    TransformModuleEvaluationNativeReplacementV0 {
        name: replacement.name,
        start: replacement.start,
        end: replacement.end,
        text: replacement.text,
        rendered_value: replacement.rendered_value,
        abstract_value: replacement.abstract_value,
        abstract_value_kind: replacement.abstract_value_kind.to_string(),
    }
}

fn transform_module_evaluation_native_edit(
    edit: omena_scss_eval::OmenaScssEvalStaticStylesheetNativeEditV0,
) -> TransformModuleEvaluationNativeEditV0 {
    TransformModuleEvaluationNativeEditV0 {
        start: edit.start,
        end: edit.end,
        replacement: edit.replacement,
        edit_kind: edit.edit_kind.to_string(),
        abstract_value: edit.abstract_value,
        abstract_value_kind: edit.abstract_value_kind.map(str::to_string),
    }
}

fn transform_module_evaluation_oracle(
    evaluation: &OmenaScssEvalStaticStylesheetEvaluationV0,
) -> TransformModuleEvaluationOracleV0 {
    TransformModuleEvaluationOracleV0 {
        mode: evaluation.oracle.mode.to_string(),
        product_output_source: evaluation.oracle.product_output_source.to_string(),
        legacy_declaration_value_count: evaluation.oracle.legacy_declaration_value_count,
        abstract_value_count: evaluation.oracle.values.len(),
        exact_value_count: evaluation.oracle.exact_value_count,
        raw_value_count: evaluation.oracle.raw_value_count,
        bottom_value_count: evaluation.oracle.bottom_value_count,
        top_value_count: evaluation.oracle.top_value_count,
        divergence_count: evaluation.oracle.divergence_count,
        all_legacy_declaration_values_preserved: evaluation
            .oracle
            .all_legacy_declaration_values_preserved,
        native_replacement_count: evaluation.replacement_count,
        native_replacement_legacy_reflection_count: evaluation
            .native_replacement_legacy_reflection_count,
        native_replacement_legacy_unreflected_count: evaluation
            .native_replacement_legacy_unreflected_count,
        native_value_reference_count: evaluation.value_resolution.reference_count,
        native_resolved_value_count: evaluation.value_resolution.resolved_count,
        native_raw_value_count: evaluation.value_resolution.raw_count,
        native_top_value_count: evaluation.value_resolution.top_count,
        native_cycle_count: evaluation.value_resolution.cycle_count,
        native_fuel_exhausted_count: evaluation.value_resolution.fuel_exhausted_count,
        native_unresolved_reference_count: evaluation.value_resolution.unresolved_reference_count,
        native_unsupported_dynamic_count: evaluation.value_resolution.unsupported_dynamic_count,
    }
}

pub fn materialize_transform_module_evaluation_native_edits(
    input_css: &str,
    native_edits: &[TransformModuleEvaluationNativeEditV0],
) -> Option<String> {
    if native_edits.is_empty() {
        return None;
    }

    let mut edits = native_edits.to_vec();
    edits.sort_by_key(|edit| edit.start);

    let mut previous_end = 0usize;
    for edit in &edits {
        if edit.start < previous_end
            || edit.start > edit.end
            || edit.end > input_css.len()
            || !input_css.is_char_boundary(edit.start)
            || !input_css.is_char_boundary(edit.end)
        {
            return None;
        }
        previous_end = edit.end;
    }

    let mut output = input_css.to_string();
    for edit in edits.iter().rev() {
        output.replace_range(edit.start..edit.end, edit.replacement.as_str());
    }
    Some(output)
}

impl TransformModuleEvaluationV0 {
    /// Compatibility for explicit external values. A DTO can bind a scalar to
    /// a variable token in a declaration. It cannot replace the stylesheet.
    fn replay_explicit_values(
        &self,
        source: &str,
        dialect: OmenaParserStyleDialect,
    ) -> Option<String> {
        use crate::helpers::tokens::{token_end, token_start};
        use omena_syntax::SyntaxKind;
        if self.native_edits.is_empty() {
            return None;
        }
        let lexed = omena_parser::lex(source, dialect);
        if !lexed.errors().is_empty() {
            return None;
        }
        let declarations = omena_parser::collect_parser_declaration_syntax_facts(source, dialect);
        for edit in &self.native_edits {
            let index = lexed
                .tokens()
                .binary_search_by_key(&edit.start, token_start)
                .ok()?;
            let token = &lexed.tokens()[index];
            if edit.edit_kind != "valueReplacement"
                || token_end(token) != edit.end
                || !matches!(
                    (dialect, token.kind),
                    (
                        OmenaParserStyleDialect::Scss | OmenaParserStyleDialect::Sass,
                        SyntaxKind::ScssVariable
                    ) | (
                        OmenaParserStyleDialect::Less,
                        SyntaxKind::LessVariable | SyntaxKind::AtKeyword
                    )
                )
                || !declarations.iter().any(|decl| {
                    !decl.selector_contexts.is_empty()
                        && decl.value_span.start <= edit.start
                        && edit.end <= decl.value_span.end
                })
            {
                return None;
            }
            let value = omena_parser::lex(&edit.replacement, OmenaParserStyleDialect::Css);
            if !value.errors().is_empty()
                || !matches!(value.tokens(),[t] if matches!(t.kind,SyntaxKind::Ident | SyntaxKind::Hash | SyntaxKind::Number | SyntaxKind::Dimension | SyntaxKind::Percentage | SyntaxKind::String)
                && token_start(t)==0 && token_end(t)==edit.replacement.len())
            {
                return None;
            }
        }
        materialize_transform_module_evaluation_native_edits(source, &self.native_edits)
    }
    pub(crate) fn checked_product_output(
        &self,
        source: &str,
        dialect: OmenaParserStyleDialect,
        context: &TransformExecutionContextV0,
    ) -> Option<String> {
        if !self.may_consume_native_product_output() {
            return None;
        }
        let output = if let Some(prepared) = &context.prepared_stylesheet {
            if !prepared.admits(source, dialect, &context.import_inlines, self) {
                return None;
            }
            self.native_edit_output.clone()?
        } else {
            self.replay_explicit_values(source, dialect)?
        };
        (self
            .native_edit_output
            .as_ref()
            .is_none_or(|native| *native == output)
            && self.native_output_matches_retained_oracle(&output))
        .then_some(output)
    }
}

impl TransformExecutionSummaryV0 {
    /// Reports may retain source when a pass is unavailable. Hosts promising
    /// CSS must additionally validate the actual product, including after a
    /// later transform. Plain CSS in a Sass file needs no evaluation.
    pub fn validate_sass_output(&self, path: &str) -> Result<(), String> {
        use omena_parser::StyleDialect::{Sass, Scss};
        use omena_syntax::SyntaxKind;
        if !matches!(omena_parser::dialect_for_path(path), Scss | Sass)
            || !self.requested_pass_ids.contains(&"scss-module-evaluate")
        {
            return Ok(());
        }
        let tokens = omena_parser::lex(&self.output_css, Scss);
        let unresolved = tokens.contains_sass_module_read()
            || tokens.tokens().iter().any(|t| match t.kind {
                SyntaxKind::AtKeyword => matches!(
                    t.text.as_str(),
                    "@use"
                        | "@forward"
                        | "@mixin"
                        | "@include"
                        | "@extend"
                        | "@return"
                        | "@at-root"
                        | "@content"
                        | "@if"
                        | "@else"
                        | "@each"
                        | "@for"
                        | "@while"
                        | "@error"
                        | "@debug"
                        | "@warn"
                ),
                SyntaxKind::ScssVariable
                | SyntaxKind::ScssInterpolationStart
                | SyntaxKind::ScssSilentComment
                | SyntaxKind::ScssPlaceholder => true,
                _ => false,
            });
        if unresolved
            || !omena_parser::parse(&self.output_css, OmenaParserStyleDialect::Css)
                .errors()
                .is_empty()
        {
            return Err(format!(
                "Cannot emit {path}: scss-module-evaluate did not produce CSS; supply the preprocessed input from a Sass provider"
            ));
        }
        Ok(())
    }
}
