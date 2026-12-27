//! Parser facts for animation and keyframes references.
//!
//! These facts stay syntax-derived so diagnostics can consume animation names
//! without depending on later semantic graph construction.

use cstree::text::TextRange;
use omena_syntax::{
    StyleDialect, SyntaxKind as K, css_keyword, ident::decode_css_identifier_escapes,
};

use crate::{Token, matches_ignore_ascii_case};

use super::StyleFactSink;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAnimationFact {
    pub kind: ParsedAnimationFactKind,
    pub name: String,
    pub range: TextRange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ParsedAnimationFactKind {
    KeyframesDeclaration,
    AnimationNameReference,
}

/// A declaration can have unambiguous references and still contain an opaque
/// substitution. A partial list is useful for navigation, never for pruning.
#[derive(Default)]
struct AnimationReads {
    names: Vec<ParsedAnimationFact>,
    opaque: bool,
}

pub(crate) fn collect_animation_facts_from_sink(
    sink: &StyleFactSink<'_>,
) -> Vec<ParsedAnimationFact> {
    let mut animations = Vec::new();
    for node in sink.nodes() {
        match node.kind {
            K::KeyframesRule => {
                let tokens = sink.node_tokens(node);
                if let Some((_, rest)) = split_first_significant(tokens)
                    && let Some(fact) = keyframes_definition(rest, sink.dialect())
                {
                    animations.push(fact);
                }
            }
            K::Declaration => {
                if let Some(reads) = declaration_reads(sink.node_tokens(node), sink.dialect()) {
                    animations.extend(reads.names);
                }
            }
            _ => {}
        }
    }
    animations
}

fn split_first_significant<'a, 's>(
    tokens: &'a [Token<'s>],
) -> Option<(Token<'s>, &'a [Token<'s>])> {
    let i = tokens.iter().position(|t| !t.kind.is_trivia())?;
    Some((tokens[i], &tokens[i + 1..]))
}

pub(super) fn keyframes_definition(
    tokens: &[Token<'_>],
    dialect: StyleDialect,
) -> Option<ParsedAnimationFact> {
    let (name, rest) = split_first_significant(tokens)?;
    if split_first_significant(rest)
        .is_some_and(|(t, _)| t.kind != K::LeftBrace && t.kind != K::SassIndent)
    {
        return None;
    }
    let name_text = static_name(name, dialect)?;
    Some(ParsedAnimationFact {
        kind: ParsedAnimationFactKind::KeyframesDeclaration,
        name: name_text,
        range: name.range,
    })
}

/// Decode a single rule prelude using the same token boundaries as document facts.
/// Unknown names are ineligible as deletion candidates.
pub fn static_keyframes_name(prelude: &str) -> Option<String> {
    let (tokens, errors) = crate::tokenize(
        prelude,
        &crate::BuiltinDialectExtension::new(StyleDialect::Css),
    );
    if !errors.is_empty() || tokens.iter().any(|t| t.kind == K::LeftBrace) {
        return None;
    }
    keyframes_definition(&tokens, StyleDialect::Css).map(|f| f.name)
}

/// Complete names for one CSS declaration owned by a transform node. None
/// means that absence cannot be inferred from this declaration.
pub fn static_animation_reads(declaration: &str) -> Option<Vec<String>> {
    let (tokens, errors) = crate::tokenize(
        declaration,
        &crate::BuiltinDialectExtension::new(StyleDialect::Css),
    );
    if !errors.is_empty() {
        return None;
    }
    let reads = declaration_reads(&tokens, StyleDialect::Css)?;
    (!reads.opaque).then(|| reads.names.into_iter().map(|f| f.name).collect())
}

fn declaration_reads(tokens: &[Token<'_>], dialect: StyleDialect) -> Option<AnimationReads> {
    let mut reads = AnimationReads::default();
    let (property, rest) = split_first_significant(tokens)?;
    if property.kind != K::Ident {
        return Some(reads);
    }
    let name = decode_css_identifier_escapes(property.text);
    let shorthand = matches_ignore_ascii_case(
        &name,
        &[
            "animation",
            "-webkit-animation",
            "-moz-animation",
            "-o-animation",
            "-ms-animation",
        ],
    );
    if !shorthand
        && !matches_ignore_ascii_case(
            &name,
            &[
                "animation-name",
                "-webkit-animation-name",
                "-moz-animation-name",
                "-o-animation-name",
                "-ms-animation-name",
            ],
        )
    {
        return Some(reads);
    }
    let (colon, rest) = split_first_significant(rest)?;
    if colon.kind != K::Colon {
        return None;
    }
    let value = without_priority(rest);
    let mut item = Item::default();
    let mut index = 0;
    while let Some(&t) = value.get(index) {
        index += 1;
        if t.kind.is_trivia() {
            continue;
        }
        if t.kind == K::Comma {
            item.finish(&mut reads)?;
            item = Item::default();
            continue;
        }
        let start = index - 1;
        if is_interpolation(t.kind) {
            index = component_end(value, start)?;
            reads.opaque = true;
            item.occupied = true;
            continue;
        }
        if start > 0
            && matches!(
                value[start - 1].kind,
                K::ScssInterpolationEnd | K::LessInterpolationEnd
            )
            || value
                .get(index)
                .is_some_and(|next| is_interpolation(next.kind))
        {
            // Adjacent units and literal fragments form a single dynamic token.
            reads.opaque = true;
            item.occupied = true;
            continue;
        }
        if !shorthand && item.occupied {
            return None;
        }
        item.occupied = true;
        if is_ident(t.kind)
            && value
                .get(index)
                .is_some_and(|next| next.kind == K::LeftParen)
        {
            let end = component_end(value, index)?;
            let function = decode_css_identifier_escapes(t.text);
            if shorthand
                && matches_ignore_ascii_case(&function, &["steps", "linear", "cubic-bezier"])
            {
                item.claim(EASING)?;
            } else if matches_ignore_ascii_case(
                &function,
                &[
                    "var", "env", "attr", "if", "calc", "min", "max", "clamp", "round", "mod",
                    "rem",
                ],
            ) || dialect != StyleDialect::Css
            {
                reads.opaque = true;
            } else {
                return None;
            }
            index = end;
            continue;
        }
        if matches!(t.kind, K::ScssVariable | K::LessVariable)
            || (t.kind == K::String && interpolation_offset(t.text, dialect).is_some())
        {
            reads.opaque = true;
            continue;
        }
        if shorthand && item.other_component(t)? {
            continue;
        }
        item.claim(NAME)?;
        if is_ident(t.kind) && css_keyword(&decode_css_identifier_escapes(t.text)).equals("none") {
            continue;
        }
        item.name = Some(ParsedAnimationFact {
            kind: ParsedAnimationFactKind::AnimationNameReference,
            name: static_name(t, dialect)?,
            range: t.range,
        });
    }
    item.finish(&mut reads)?;
    Some(reads)
}

fn without_priority<'a, 's>(tokens: &'a [Token<'s>]) -> &'a [Token<'s>] {
    let Some(end) = tokens
        .iter()
        .rposition(|t| !t.kind.is_trivia() && t.kind != K::Semicolon)
    else {
        return &[];
    };
    let last = tokens[end];
    if last.kind == K::Important {
        return &tokens[..end];
    }
    if is_ident(last.kind)
        && css_keyword(&decode_css_identifier_escapes(last.text)).equals("important")
        && let Some(bang) = tokens[..end].iter().rposition(|t| !t.kind.is_trivia())
        && tokens[bang].text == "!"
    {
        return &tokens[..bang];
    }
    &tokens[..=end]
}

fn is_ident(kind: K) -> bool {
    matches!(kind, K::Ident | K::CustomPropertyName)
}
fn is_interpolation(kind: K) -> bool {
    matches!(kind, K::ScssInterpolationStart | K::LessInterpolationStart)
}
/// String tokens keep their quoting and escapes. An escaped marker is
/// literal text, and an escaped backslash does not escape the next marker.
pub(super) fn interpolation_offset(text: &str, dialect: StyleDialect) -> Option<usize> {
    let marker = match dialect {
        StyleDialect::Scss | StyleDialect::Sass => b'#',
        StyleDialect::Less => b'@',
        _ => return None,
    };
    let mut bytes = text.bytes().enumerate().peekable();
    while let Some((i, c)) = bytes.next() {
        if c == b'\\' {
            bytes.next();
        } else if c == marker && bytes.peek().is_some_and(|(_, b)| *b == b'{') {
            return Some(i);
        }
    }
    None
}

/// Recover only the suffix after the last balanced, unescaped
/// interpolation. Literal braces after it belong to the CSS name.
/// Tokenize the interpolation once, including nested strings and calls.
/// Unknown delimiters cannot prove an absent name.
pub(super) fn interpolation_suffix(text: &str, first: usize, dialect: StyleDialect) -> &str {
    let input = &text[first..];
    let (tokens, errors) = crate::tokenize(input, &crate::BuiltinDialectExtension::new(dialect));
    if !errors.is_empty() {
        return "";
    }
    let mut next = 0;
    let mut i = 0;
    loop {
        let Some(offset) = interpolation_offset(&input[next..], dialect) else {
            return &input[next..];
        };
        let marker = next + offset;
        while i < tokens.len() && usize::from(tokens[i].range.start()) < marker {
            i += 1;
        }
        if !tokens
            .get(i)
            .is_some_and(|t| usize::from(t.range.start()) == marker && is_interpolation(t.kind))
        {
            return "";
        }
        let Some(end) = component_end(&tokens, i) else {
            return "";
        };
        next = usize::from(tokens[end - 1].range.end());
        i = end;
    }
}

pub(super) fn component_end(tokens: &[Token<'_>], start: usize) -> Option<usize> {
    let mut stack = Vec::new();
    for (index, t) in tokens.iter().enumerate().skip(start) {
        match t.kind {
            K::ScssInterpolationStart => stack.push(K::ScssInterpolationEnd),
            K::LessInterpolationStart => stack.push(K::LessInterpolationEnd),
            K::LeftParen => stack.push(K::RightParen),
            K::LeftBracket => stack.push(K::RightBracket),
            K::RightParen | K::RightBracket | K::ScssInterpolationEnd | K::LessInterpolationEnd => {
                if stack.pop() != Some(t.kind) {
                    return None;
                }
                if stack.is_empty() {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
    }
    None
}

const NAME: u8 = 1;
const EASING: u8 = 2;
const ITERATION: u8 = 4;
const DIRECTION: u8 = 8;
const FILL: u8 = 16;
const PLAY: u8 = 32;
const DURATION: u8 = 64;
const DELAY: u8 = 128;

#[derive(Default)]
struct Item {
    occupied: bool,
    used: u8,
    name: Option<ParsedAnimationFact>,
}

impl Item {
    fn finish(self, reads: &mut AnimationReads) -> Option<()> {
        if !self.occupied {
            return None;
        }
        if let Some(name) = self.name {
            reads.names.push(name);
        }
        Some(())
    }
    fn claim(&mut self, slot: u8) -> Option<()> {
        if self.used & slot != 0 {
            return None;
        }
        self.used |= slot;
        Some(())
    }
    // CSS Animations §3.10: the first matching longhand slot wins. Only a
    // subsequent keyword can become the name. "none" in the name slot has
    // no reference, whereas a string containing the same text always does.
    fn other_component(&mut self, t: Token<'_>) -> Option<bool> {
        match t.kind {
            K::Dimension => {
                let unit = t.text.trim_start_matches(|c: char| {
                    c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'E' | 'e')
                });
                if !matches_ignore_ascii_case(&decode_css_identifier_escapes(unit), &["s", "ms"]) {
                    return None;
                }
                let slot = if self.used & DURATION == 0 && !t.text.starts_with('-') {
                    DURATION
                } else {
                    DELAY
                };
                self.claim(slot)?;
            }
            K::Number => {
                if t.text.starts_with('-') {
                    return None;
                }
                self.claim(ITERATION)?;
            }
            k if is_ident(k) => {
                let name = decode_css_identifier_escapes(t.text);
                let slot = if matches_ignore_ascii_case(
                    &name,
                    &[
                        "ease",
                        "ease-in",
                        "ease-out",
                        "ease-in-out",
                        "linear",
                        "step-start",
                        "step-end",
                    ],
                ) {
                    EASING
                } else if matches_ignore_ascii_case(
                    &name,
                    &["normal", "reverse", "alternate", "alternate-reverse"],
                ) {
                    DIRECTION
                } else if matches_ignore_ascii_case(
                    &name,
                    &["none", "backwards", "forwards", "both"],
                ) {
                    FILL
                } else if matches_ignore_ascii_case(&name, &["paused", "running"]) {
                    PLAY
                } else if css_keyword(&name).equals("infinite") {
                    ITERATION
                } else if css_keyword(&name).equals("auto") {
                    DURATION
                } else {
                    return Some(false);
                };
                if self.used & slot != 0 {
                    return Some(false);
                }
                self.claim(slot)?;
            }
            _ => return Some(false),
        }
        Some(true)
    }
}

fn static_name(token: Token<'_>, dialect: StyleDialect) -> Option<String> {
    if token.kind == K::String {
        let quote = token.text.chars().next()?;
        let inner = token.text.strip_prefix(quote)?.strip_suffix(quote)?;
        if inner.is_empty() || interpolation_offset(inner, dialect).is_some() {
            return None;
        }
        return Some(decode_css_identifier_escapes(inner).into_owned());
    }
    if !is_ident(token.kind) {
        return None;
    }
    let name = decode_css_identifier_escapes(token.text);
    if matches_ignore_ascii_case(
        &name,
        &[
            "initial",
            "inherit",
            "unset",
            "revert",
            "revert-layer",
            "revert-rule",
            "default",
            "none",
        ],
    ) {
        return None;
    }
    Some(name.into_owned())
}

#[cfg(test)]
mod tests {
    use super::ParsedAnimationFactKind;
    use crate::{StyleDialect, collect_style_facts};

    #[test]
    fn literal_suffix_after_interpolations_narrows_dynamic_keyframes() {
        use crate::{KeyframeDefinitionV0 as State, ParsedStyleDocumentV0};
        let doc = ParsedStyleDocumentV0::new(
            r##"@use "sass:string"; @keyframes "spin-#{string.unique-id()}-\#{1}"{ to{opacity:1} }"##,
            StyleDialect::Scss,
        );
        assert_eq!(doc.keyframe_definition("spin-foo"), State::Absent);
        assert!(matches!(
            doc.keyframe_definition("spin-foo-#{1}"),
            State::Possible { .. }
        ));
    }

    #[test]
    fn quoted_fragments_only_advance_past_balanced_markers() {
        use super::interpolation_suffix as suffix;
        for (s, expected) in [
            (r"#{f('}')}--#{g(2)}-\#{x}", "-\\#{x}"),
            (r"#{f('}')}--#{g(2)}-x}-", "-x}-"),
            (r"#{f(3)}-\\#{g(4)}-literal", "-literal"),
            ("#{n}-#{foo(-tail", ""),
        ] {
            assert_eq!(suffix(s, 0, StyleDialect::Scss), expected, "{s}");
        }
    }

    #[test]
    fn escaped_interpolation_in_a_quoted_name_is_a_literal_reference() {
        let css = r##"@keyframes "\#{1}" {to{opacity:1}} .a{animation-name:"\#{1}"}"##;
        let facts = collect_style_facts(css, StyleDialect::Scss);
        assert_eq!(
            facts
                .animations
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>(),
            ["#{1}", "#{1}"]
        );
        assert_eq!(
            super::interpolation_offset(r"\\#{1}", StyleDialect::Scss),
            Some(2)
        );
        assert_eq!(
            super::interpolation_offset(r"\@{n}", StyleDialect::Less),
            None
        );
        assert_eq!(super::interpolation_offset("#{n}", StyleDialect::Css), None);
    }

    #[test]
    fn less_duration_variables_retain_authored_names_without_granting_pruning() {
        for property in ["animation", "-webkit-animation"] {
            let declaration = format!("{property}: infiniteRotating @duration infinite linear");
            let style = format!(".spin {{ @duration: 0.6s; {declaration}; }}");
            let facts = collect_style_facts(&style, StyleDialect::Less);
            let reads = facts
                .animations
                .iter()
                .map(|fact| fact.name.as_str())
                .collect::<Vec<_>>();
            assert_eq!(reads, ["infiniteRotating"], "{property}");
            let (tokens, errors) = crate::tokenize(
                &declaration,
                &crate::BuiltinDialectExtension::new(StyleDialect::Less),
            );
            assert!(errors.is_empty());
            assert!(
                super::declaration_reads(&tokens, StyleDialect::Less)
                    .is_some_and(|r| r.opaque && r.names.len() == 1)
            );
        }
    }

    #[test]
    fn standalone_s_and_ms_keyframes_names_are_recognized_while_interpolated_suffixes_are_excluded()
    {
        let css = "@keyframes s { from { opacity: 0; } to { opacity: 1; } }\n.a { animation: 1s s; }\n.b { animation: 200ms ms; }\n";
        let facts = collect_style_facts(css, StyleDialect::Css);
        let refs = facts
            .animations
            .iter()
            .filter(|r| r.kind == ParsedAnimationFactKind::AnimationNameReference)
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>();
        assert!(
            refs.contains(&"s") && refs.contains(&"ms"),
            "standalone custom-ident `s`/`ms` must be recognized as animation names, got: {refs:?}"
        );

        let scss = ".c { animation: #{$dur}s spin; }\n";
        let scss_facts = collect_style_facts(scss, StyleDialect::Scss);
        let scss_refs = scss_facts
            .animations
            .iter()
            .filter(|r| r.kind == ParsedAnimationFactKind::AnimationNameReference)
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            scss_refs,
            vec!["spin"],
            "interpolation unit suffix `#{{$dur}}s` must not be parsed as animation name"
        );
    }
}

#[cfg(test)]
mod browser_controls {
    use super::*;
    #[test]
    fn components_occupy_shorthand_slots_before_becoming_names() {
        for (value, expected) in [
            ("1s ease step-end", "step-end"),
            ("reverse alternate", "alternate"),
            ("normal normal", "normal"),
            ("linear linear", "linear"),
            ("1s both both", "both"),
            ("running running", "running"),
            ("1s infinite infinite", "infinite"),
            ("1s 2 infinite", "infinite"),
            ("1s linear(0,1) ease", "ease"),
            ("auto 1s foo", "foo"),
            ("1s none forwards", "forwards"),
            ("1s none both paused", "both"),
            ("1s auto", "auto"),
            ("1s none backwards", "backwards"),
            ("1s 2s auto", "auto"),
            ("1s --time", "--time"),
            ("add 2s", "add"),
            ("1s replace", "replace"),
            ("accumulate 1s", "accumulate"),
            (r#"1s "none""#, "none"),
            (r"f\6f o 1s", "foo"),
            ("steps(2,start) 200ms ms", "ms"),
        ] {
            let source = format!(".a{{animation:{value}}}");
            let f = crate::collect_style_facts(&source, StyleDialect::Css);
            assert_eq!(f.animations.len(), 1, "{source}");
            assert_eq!(f.animations[0].name, expected, "{source}");
            assert_eq!(
                static_animation_reads(&format!("animation:{value}")),
                Some(vec![expected.to_owned()]),
                "{source}"
            );
        }
    }
    #[test]
    fn invalid_declarations_never_contribute_partial_arms() {
        for declaration in [
            "animation:1s foo, 2s bar baz",
            "animation:1s default",
            "animation:1s ease-in 1s 1s ghost",
            "animation-name:s 1s",
            "animation:1s scroll() foo",
            "animation:1s infinite 2",
            "animation-name:var(--name)",
        ] {
            let f = crate::collect_style_facts(&format!(".x{{{declaration}}}"), StyleDialect::Css);
            assert!(f.animations.is_empty(), "{declaration}");
            assert_eq!(static_animation_reads(declaration), None);
        }
    }
}

#[cfg(test)]
#[test]
fn ambiguous_animation_slots_match_cssom_and_do_not_manufacture_names() {
    assert_eq!(
        static_animation_reads("animation:1s forwards none"),
        Some(Vec::new())
    );
    for value in [
        "1s accumulate spin",
        "1s add spin",
        "1s replace spin",
        "1s -0.5s auto spin",
        "1s none forwards spin",
    ] {
        assert!(
            static_animation_reads(&format!("animation:{value}")).is_none(),
            "{value}"
        );
    }
}
