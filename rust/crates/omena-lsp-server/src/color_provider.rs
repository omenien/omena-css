//! `textDocument/documentColor` / `colorPresentation` for VARIABLE
//! REFERENCES: the built-in SCSS service already decorates color LITERALS,
//! so this provider fills exactly the gap it cannot — resolving `$token`
//! and `var(--token)` reference sites to their declared color values
//! through the same declaration-value semantics the hover uses (alias chains
//! and external token facts included). Literal sites are deliberately NOT
//! emitted here: two providers decorating the same range would double the
//! swatch.

use crate::external_sif_symbols::external_sif_sass_symbol_target_for_candidate;
use crate::protocol::document_uri_from_params;
use crate::state::{LspQueryReadView, LspStyleHoverCandidate, LspTextDocumentState};
use crate::style_hover_candidates_for_document;
use omena_query::{SassDirectiveV0, fold_sass_symbol_name};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Reference-site kinds this provider resolves. Declarations are excluded:
/// their value literal sits on the same line and already gets the built-in
/// swatch.
const COLOR_CANDIDATE_KINDS: &[&str] = &["sassVariableReference"];

/// documentColor fires on every edit; a degenerate document must stay
/// bounded even before the per-name memo kicks in.
const MAX_COLOR_CANDIDATES: usize = 2_048;

/// Cheap loop-side gate for the dispatch decision: does this document hold
/// ANY candidate `resolve_lsp_document_color` would resolve? Reads the
/// precomputed per-document candidates only — no parsing, no allocation —
/// so the loop can answer a trivially-empty documentColor synchronously
/// instead of paying the worker round-trip.
pub(crate) fn document_has_color_reference_candidates(
    state: &dyn LspQueryReadView,
    params: Option<&Value>,
) -> bool {
    let document_uri = document_uri_from_params(params);
    state
        .document(document_uri.as_str())
        .is_some_and(|document| {
            document.style_summary.is_some()
                && document
                    .style_candidates
                    .iter()
                    .any(|candidate| COLOR_CANDIDATE_KINDS.contains(&candidate.kind))
        })
}

pub(crate) fn resolve_lsp_document_color(
    state: &dyn LspQueryReadView,
    params: Option<&Value>,
) -> Value {
    let document_uri = document_uri_from_params(params);
    let Some(document) = state.document(document_uri.as_str()) else {
        return json!([]);
    };
    let Some((_, candidates)) = style_hover_candidates_for_document(document) else {
        return json!([]);
    };
    let color_candidates = candidates
        .iter()
        .filter(|candidate| COLOR_CANDIDATE_KINDS.contains(&candidate.kind))
        .take(MAX_COLOR_CANDIDATES)
        .collect::<Vec<_>>();
    if color_candidates.is_empty() {
        return json!([]);
    }
    // Any admitted dependency may contribute a literal. Include changes
    // to external interfaces, resolution policy, roots and membership.
    let cache_key = (
        document.version,
        crate::tide::TideInputKindV0::ALL.map(|kind| state.query_tide_ledger().mark(kind)),
    );
    if let Ok(cache) = state.query_document_color_cache().lock()
        && let Some((cached_key, cached)) = cache.get(document_uri.as_str())
        && *cached_key == cache_key
    {
        return cached.clone();
    }

    let mut lookups = SassColors::default();
    let local = crate::sass_binding_ranges(state, document);
    let mut informations = Vec::new();
    for candidate in color_candidates {
        let color = if local.origin(candidate.range).is_some() {
            local
                .static_value(candidate.range)
                .and_then(parse_css_color)
        } else if local.is_deferred(candidate.range) {
            None
        } else {
            let name = fold_sass_symbol_name(&candidate.identity_name());
            lookups.resolve(state, document, candidate, name)
        };
        if let Some([red, green, blue, alpha]) = color {
            informations.push(json!({
                "range": candidate.range,
                "color": {
                    "red": red,
                    "green": green,
                    "blue": blue,
                    "alpha": alpha,
                },
            }));
        }
    }
    let informations = json!(informations);
    if let Ok(mut cache) = state.query_document_color_cache().lock() {
        cache.insert(document_uri, (cache_key, informations.clone()));
        // The cache never outgrows the open-tab working set by much.
        if cache.len() > 64 {
            let stale = cache.keys().next().cloned();
            if let Some(stale) = stale {
                cache.remove(stale.as_str());
            }
        }
    }
    informations
}

// A color request may use admitted text and reviewed external interfaces.
// Do not load additional documents from disk just to decorate a reference.
const MAX_COLOR_WALK_DOCUMENTS: usize = 64;
type Color = Option<[f64; 4]>;
#[derive(Default)]
struct SassColors {
    reads: BTreeMap<(Option<String>, String), Color>,
    routes: BTreeMap<(String, String, SassDirectiveV0), Option<String>>,
    touched: BTreeSet<String>,
}

impl SassColors {
    fn resolve(
        &mut self,
        state: &dyn LspQueryReadView,
        doc: &LspTextDocumentState,
        candidate: &LspStyleHoverCandidate,
        name: String,
    ) -> Color {
        if !omena_query::sass_member_reference_allowed(candidate.namespace.as_deref(), &name) {
            return None;
        }
        let key = (candidate.namespace.clone(), name);
        if let Some(cached) = self.reads.get(&key) {
            return *cached;
        }
        let value = self.imported(state, doc, candidate, &key.1);
        self.reads.insert(key, value);
        value
    }

    fn imported(
        &mut self,
        state: &dyn LspQueryReadView,
        doc: &LspTextDocumentState,
        candidate: &LspStyleHoverCandidate,
        name: &str,
    ) -> Color {
        let ranges = crate::sass_binding_ranges(state, doc);
        let sources = ranges.member_imports(candidate.namespace.as_deref());
        let mut selected = None;
        for &(source, directive) in &sources {
            if ranges.configured_source(source) {
                return None;
            }
            if let Some(module) = self.admitted(state, doc, source, directive) {
                let mut active = BTreeSet::new();
                if let Some(value) = self.exported(state, module, name, &mut active)? {
                    if selected.is_some() {
                        return None;
                    }
                    selected = Some(value);
                }
            } else if sources.len() == 1 {
                return external_sif_sass_symbol_target_for_candidate(state, doc, candidate)?
                    .value_repr
                    .as_deref()
                    .and_then(parse_css_color);
            } else {
                return None;
            }
        }
        selected
    }

    fn admitted<'a>(
        &mut self,
        state: &'a dyn LspQueryReadView,
        doc: &LspTextDocumentState,
        source: &str,
        directive: SassDirectiveV0,
    ) -> Option<&'a LspTextDocumentState> {
        let uri = self
            .routes
            .entry((doc.uri.clone(), source.to_owned(), directive))
            .or_insert_with(|| crate::resolve_lsp_sass_uri(state, doc, source, directive))
            .as_deref()?;
        if crate::foreign_style_identity::is_foreign_style_document_uri(uri) {
            return None;
        }
        state.document(uri)
    }

    // The outer Option records whether the walk was complete. An ambiguous
    // path, cycle or missing input cannot be treated as an empty module.
    fn exported(
        &mut self,
        state: &dyn LspQueryReadView,
        doc: &LspTextDocumentState,
        name: &str,
        active: &mut BTreeSet<String>,
    ) -> Option<Color> {
        self.touched.insert(doc.uri.clone());
        if self.touched.len() > MAX_COLOR_WALK_DOCUMENTS || !active.insert(doc.uri.clone()) {
            return None;
        }
        let bindings = crate::sass_binding_ranges(state, doc);
        let mut selected = if let Some(definition) = bindings.exported("variable", name) {
            Some(parse_css_color(bindings.static_value(definition)?)?)
        } else {
            None
        };
        for (source, original) in bindings.forwarded_member_sources("variable", name) {
            if bindings.configured_source(source) {
                return None;
            }
            let target = self.admitted(state, doc, source, SassDirectiveV0::Module)?;
            if let Some(value) = self.exported(state, target, &original, active)? {
                if selected.is_some() {
                    return None;
                }
                selected = Some(value);
            }
        }
        active.remove(&doc.uri);
        Some(selected)
    }
}

#[cfg(test)]
mod line_index_tests {
    #[test]
    fn shared_index_value_extraction_matches_the_query_hover_oracle() {
        let engine = omena_query::OmenaWorkspaceEngineV0::default();
        for (source, expected) in [
            ("$accent: #ff0066;\n", Some("#ff0066")),
            ("$accent: rgb(1 2 3) !default;\n", Some("rgb(1 2 3)")),
            ("$accent: ;\n", None),
            ("$a: #123; $accent: #456;\n", Some("#456")),
        ] {
            let bindings = engine.sass_binding_ranges("/style.scss", source);
            let actual = bindings
                .exported("variable", "accent")
                .and_then(|range| bindings.static_value(range));
            assert_eq!(actual, expected, "{source}");
            let position = omena_query::ParserPositionV0 {
                line: 0,
                character: source.find("$accent").unwrap_or_default(),
            };
            let hover =
                omena_query::summarize_omena_query_style_hover_render_parts_for_hover_position(
                    source,
                    "sassVariableDeclaration",
                    "$accent",
                    position,
                );
            assert_eq!(hover.value.as_deref(), expected, "{source}");
        }
    }
}

/// `textDocument/colorPresentation`: the label the editor writes back when
/// the user picks a color from the swatch. The reference site itself must
/// keep its variable name, so the presentation is the plain hex of the
/// picked color — the editor only shows it; replacing a token reference
/// with a literal stays an explicit user action.
pub(crate) fn resolve_lsp_color_presentation(params: Option<&Value>) -> Value {
    let Some(color) = params.and_then(|value| value.get("color")) else {
        return json!([]);
    };
    let component = |name: &str| -> f64 {
        color
            .get(name)
            .and_then(Value::as_f64)
            .unwrap_or_default()
            .clamp(0.0, 1.0)
    };
    let to_byte = |value: f64| -> u8 { (value * 255.0).round().clamp(0.0, 255.0) as u8 };
    let (red, green, blue, alpha) = (
        to_byte(component("red")),
        to_byte(component("green")),
        to_byte(component("blue")),
        to_byte(component("alpha")),
    );
    let label = if alpha == u8::MAX {
        format!("#{red:02x}{green:02x}{blue:02x}")
    } else {
        format!("#{red:02x}{green:02x}{blue:02x}{alpha:02x}")
    };
    json!([{ "label": label }])
}

/// Parse the CSS color forms a token value realistically takes: hex
/// (#rgb/#rgba/#rrggbb/#rrggbbaa), rgb()/rgba(), hsl()/hsla(). Anything
/// else — named colors, gradients, further variable aliases — yields no
/// swatch rather than a guess.
pub(crate) fn parse_css_color(value: &str) -> Option<[f64; 4]> {
    let value = value.trim().trim_end_matches("!default").trim();
    if let Some(hex) = value.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    let lower = value.to_ascii_lowercase();
    for (prefix, is_hsl) in [
        ("rgba(", false),
        ("rgb(", false),
        ("hsla(", true),
        ("hsl(", true),
    ] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let body = rest.strip_suffix(')')?;
            return parse_color_function(body, is_hsl);
        }
    }
    None
}

fn parse_hex_color(hex: &str) -> Option<[f64; 4]> {
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let nibble = |index: usize| u8::from_str_radix(&hex[index..=index], 16).ok();
    let byte = |index: usize| u8::from_str_radix(&hex[index..index + 2], 16).ok();
    let channels = match hex.len() {
        3 | 4 => {
            let mut channels = [255u8; 4];
            for (slot, channel) in channels.iter_mut().take(hex.len()).enumerate() {
                let value = nibble(slot)?;
                *channel = value << 4 | value;
            }
            channels
        }
        6 | 8 => {
            let mut channels = [255u8; 4];
            for (slot, channel) in channels.iter_mut().take(hex.len() / 2).enumerate() {
                *channel = byte(slot * 2)?;
            }
            channels
        }
        _ => return None,
    };
    Some([
        f64::from(channels[0]) / 255.0,
        f64::from(channels[1]) / 255.0,
        f64::from(channels[2]) / 255.0,
        f64::from(channels[3]) / 255.0,
    ])
}

fn parse_color_function(body: &str, is_hsl: bool) -> Option<[f64; 4]> {
    let parts = body
        .replace(['/', ','], " ")
        .split_whitespace()
        .map(str::to_string)
        .collect::<Vec<_>>();
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let alpha = if parts.len() == 4 {
        parse_alpha_component(parts[3].as_str())?
    } else {
        1.0
    };
    if is_hsl {
        let hue = parts[0].trim_end_matches("deg").parse::<f64>().ok()?;
        let saturation = parse_percent_component(parts[1].as_str())?;
        let lightness = parse_percent_component(parts[2].as_str())?;
        let [red, green, blue] = hsl_to_rgb(hue, saturation, lightness);
        return Some([red, green, blue, alpha]);
    }
    let channel = |part: &str| -> Option<f64> {
        if let Some(percent) = part.strip_suffix('%') {
            Some((percent.parse::<f64>().ok()? / 100.0).clamp(0.0, 1.0))
        } else {
            Some((part.parse::<f64>().ok()? / 255.0).clamp(0.0, 1.0))
        }
    };
    Some([
        channel(parts[0].as_str())?,
        channel(parts[1].as_str())?,
        channel(parts[2].as_str())?,
        alpha,
    ])
}

fn parse_alpha_component(part: &str) -> Option<f64> {
    if let Some(percent) = part.strip_suffix('%') {
        Some((percent.parse::<f64>().ok()? / 100.0).clamp(0.0, 1.0))
    } else {
        Some(part.parse::<f64>().ok()?.clamp(0.0, 1.0))
    }
}

fn parse_percent_component(part: &str) -> Option<f64> {
    Some((part.strip_suffix('%')?.parse::<f64>().ok()? / 100.0).clamp(0.0, 1.0))
}

fn hsl_to_rgb(hue: f64, saturation: f64, lightness: f64) -> [f64; 3] {
    let hue = hue.rem_euclid(360.0) / 60.0;
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let secondary = chroma * (1.0 - (hue.rem_euclid(2.0) - 1.0).abs());
    let (red, green, blue) = match hue as u32 {
        0 => (chroma, secondary, 0.0),
        1 => (secondary, chroma, 0.0),
        2 => (0.0, chroma, secondary),
        3 => (0.0, secondary, chroma),
        4 => (secondary, 0.0, chroma),
        _ => (chroma, 0.0, secondary),
    };
    let match_lightness = lightness - chroma / 2.0;
    [
        (red + match_lightness).clamp(0.0, 1.0),
        (green + match_lightness).clamp(0.0, 1.0),
        (blue + match_lightness).clamp(0.0, 1.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_forms() -> Result<(), &'static str> {
        assert_eq!(
            parse_css_color("#09ab49").ok_or("6-digit hex")?,
            [9.0 / 255.0, 171.0 / 255.0, 73.0 / 255.0, 1.0],
        );
        assert_eq!(parse_css_color("#fff").ok_or("3-digit hex")?, [1.0; 4]);
        assert_eq!(
            parse_css_color("#00000080").ok_or("8-digit hex")?[3],
            128.0 / 255.0,
        );
        assert_eq!(
            parse_css_color("#09ab49 !default").ok_or("default suffix")?[1],
            171.0 / 255.0
        );
        assert!(
            parse_css_color("#12345").is_none(),
            "5 digits is not a color"
        );
        assert!(
            parse_css_color("$green500").is_none(),
            "aliases yield no swatch"
        );
        Ok(())
    }

    #[test]
    fn parses_functional_forms() -> Result<(), &'static str> {
        assert_eq!(
            parse_css_color("rgb(9, 171, 73)").ok_or("rgb")?,
            [9.0 / 255.0, 171.0 / 255.0, 73.0 / 255.0, 1.0],
        );
        assert_eq!(
            parse_css_color("rgba(255, 0, 0, 0.5)").ok_or("rgba")?[3],
            0.5
        );
        assert_eq!(
            parse_css_color("rgb(100% 0% 0% / 25%)").ok_or("space syntax")?,
            [1.0, 0.0, 0.0, 0.25],
        );
        let [red, green, blue, alpha] = parse_css_color("hsl(120, 100%, 50%)").ok_or("hsl")?;
        assert!(red.abs() < 1e-9 && (green - 1.0).abs() < 1e-9 && blue.abs() < 1e-9);
        assert_eq!(alpha, 1.0);
        assert!(parse_css_color("linear-gradient(#fff, #000)").is_none());
        Ok(())
    }

    #[test]
    fn presentation_renders_hex_labels() {
        let presentation = resolve_lsp_color_presentation(Some(&serde_json::json!({
            "color": {"red": 9.0 / 255.0, "green": 171.0 / 255.0, "blue": 73.0 / 255.0, "alpha": 1.0},
        })));
        assert_eq!(presentation[0]["label"], "#09ab49");
        let translucent = resolve_lsp_color_presentation(Some(&serde_json::json!({
            "color": {"red": 0.0, "green": 0.0, "blue": 0.0, "alpha": 0.5},
        })));
        assert_eq!(translucent[0]["label"], "#00000080");
    }
}
