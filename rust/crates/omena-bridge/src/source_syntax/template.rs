//! One markup scan provides literal class spans and the expression islands
//! used by the script parser. Only the latter participate in JS binding.
use super::*;
use std::borrow::Cow;

#[derive(Default)]
pub(crate) struct TemplateClasses {
    pub literals: Vec<ParserByteSpanV0>,
    expressions: Vec<ParserByteSpanV0>,
}

pub(crate) fn project<'a>(
    path: &str,
    source: &'a str,
    language: Option<&str>,
) -> (Cow<'a, str>, TemplateClasses) {
    let projected = project_source_for_language(path, source, language);
    let Some(scope) = template_source_scan_scope(path, source, language) else {
        return (projected, TemplateClasses::default());
    };
    let mut suppressed = tag_content_ranges(source, "<script", "</script>");
    suppressed.extend(tag_content_ranges(source, "<style", "</style>"));
    let astro = is_astro_source(path, language);
    if astro {
        suppressed.extend(crate::source_language::astro_frontmatter_range(source));
    }
    suppressed.sort_unstable();
    let mut classes = TemplateClasses::default();
    let svelte = is_svelte_source(path, language);
    let vue = is_vue_source(path, language);
    let server = is_server_template_source(path, language);
    let mut skip = suppressed.into_iter().peekable();
    let bytes = source.as_bytes();
    let mut cursor = 0;
    while let Some(relative) = source[cursor..].find('<') {
        let start = cursor + relative;
        cursor = start + 1;
        while skip.peek().is_some_and(|(_, end)| *end <= start) {
            skip.next();
        }
        if let Some(&(begin, end)) = skip.peek()
            && start >= begin
        {
            cursor = end;
            continue;
        }
        if source[start..].starts_with("<!--") {
            cursor = source[start + 4..]
                .find("-->")
                .map_or(source.len(), |i| start + 4 + i + 3);
            continue;
        }
        if !byte_in_optional_ranges(start, scope.as_ranges())
            || !bytes.get(cursor).is_some_and(u8::is_ascii_alphabetic)
        {
            continue;
        }
        while bytes
            .get(cursor)
            .is_some_and(|b| !b.is_ascii_whitespace() && !matches!(b, b'>' | b'/' | b'<'))
        {
            cursor += 1;
        }
        loop {
            cursor = skip_ascii_whitespace_bytes(bytes, cursor);
            match bytes.get(cursor) {
                None | Some(b'<' | b'>') => break,
                Some(b'/') => {
                    cursor += 1;
                    continue;
                }
                Some(b'{') if !server => {
                    cursor = matching_js_block_end(source, cursor, b'{', b'}')
                        .map_or(source.len(), |i| i + 1);
                    continue;
                }
                _ => {}
            }
            let name_start = cursor;
            while bytes.get(cursor).is_some_and(|b| {
                !b.is_ascii_whitespace() && !matches!(b, b'=' | b'>' | b'<' | b'/')
            }) {
                cursor += 1;
            }
            let name = &source[name_start..cursor];
            cursor = skip_ascii_whitespace_bytes(bytes, cursor);
            if bytes.get(cursor) != Some(&b'=') {
                continue;
            }
            cursor = skip_ascii_whitespace_bytes(bytes, cursor + 1);
            let braced = bytes.get(cursor) == Some(&b'{') && !server;
            let span = if braced {
                let Some(end) = matching_js_block_end(source, cursor, b'{', b'}') else {
                    cursor = source.len();
                    break;
                };
                let span = ParserByteSpanV0 {
                    start: cursor + 1,
                    end,
                };
                cursor = end + 1;
                span
            } else {
                let Some((begin, end)) = template_attribute_value_span(bytes, cursor) else {
                    cursor = source.len();
                    break;
                };
                cursor = end + usize::from(begin > cursor);
                ParserByteSpanV0 { start: begin, end }
            };
            if span.start >= span.end || !byte_in_optional_ranges(name_start, scope.as_ranges()) {
                continue;
            }
            let plain = name.eq_ignore_ascii_case("class");
            let directive = (astro && name == "class:list")
                || (svelte
                    && name
                        .strip_prefix("class:")
                        .is_some_and(|s| !s.is_empty() && !s.contains(':')));
            let bound = vue && matches!(name, ":class" | "v-bind:class");
            if (braced && (plain || directive) && (astro || svelte || vue)) || bound {
                classes.expressions.push(span);
            } else if plain
                && !braced
                && (server
                    || is_static_template_class_attribute_value(source, span.start, span.end))
            {
                classes.literals.push(span);
            }
        }
    }
    if classes.expressions.is_empty() {
        return (projected, classes);
    }
    // Delimit each expression as a statement in erased markup. The exact
    // UTF-8 offsets (including offsets after a non-BMP scalar) remain valid
    // against the original source. Never overwrite an observed script.
    let mut text = projected.into_owned();
    for span in &classes.expressions {
        let (start, end) = (span.start, span.end);
        if start < 2
            || end >= text.len()
            || text.as_bytes()[start - 2..=end]
                .iter()
                .any(|b| !b.is_ascii_whitespace())
        {
            continue;
        }
        text.replace_range(start - 2..start, ";(");
        text.replace_range(start..end, &source[start..end]);
        let terminated = text.as_bytes().get(end + 1) == Some(&b' ');
        if terminated {
            text.replace_range(end..end + 2, ");");
        } else {
            text.replace_range(end..=end, ")");
        }
    }
    (Cow::Owned(text), classes)
}
