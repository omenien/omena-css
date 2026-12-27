//! Admitted declaration fragments for @supports. This recognizes specific
//! property/grammar pairs, not keyword occurrences somewhere in a value.
use super::{
    StaticSupportsAssumptionV0 as Assumption, StaticSupportsEvalVerdictV0 as Verdict,
    SupportsTargetFeature as Feature, capability_supports_feature,
};
use omena_syntax::ident::PropertyNameV0;
use omena_value_lattice::{
    CssValueComponentKindV0 as K, CssValueComponentV0 as Token, css_value_component_stream,
    parse_numeric_value_with_unit, parse_relative_color_value, parse_static_srgb_color_with_alpha,
};

fn plain_color(t: &Token) -> bool {
    matches!(t.kind, K::Ident | K::Hash) && parse_static_srgb_color_with_alpha(&t.text).is_some()
}
fn numeric(t: &Token) -> bool {
    matches!(t.kind, K::Number | K::Percentage)
        && parse_numeric_value_with_unit(&t.text).is_some_and(|n| n.value.is_finite())
}
fn px(t: &Token) -> bool {
    match t.kind {
        K::Number => t.text.parse::<f64>() == Ok(0.0),
        K::Dimension => parse_numeric_value_with_unit(&t.text)
            .is_some_and(|n| n.unit == "px" && n.value.is_finite()),
        _ => false,
    }
}
fn simple_mix(args: &[Token], assumption: Assumption) -> bool {
    let has_method = matches!(args,[a,b,c,..] if matches!(a.kind,K::Ident) && a.text=="in" && matches!(b.kind,K::Ident) && matches!(b.text.as_str(),"srgb"|"srgb-linear") && matches!(c.kind,K::Comma));
    let syntax = match assumption {
        Assumption::Resolved { syntax, .. } => syntax,
        _ => Default::default(),
    };
    let stops = if has_method {
        &args[3..]
    } else if syntax.color_mix_default_space {
        args
    } else {
        return false;
    };
    let mut n = 0;
    let mut positive = false;
    for stop in stops.split(|t| matches!(t.kind, K::Comma)) {
        n += 1;
        match stop {
            [color] if plain_color(color) => positive = true,
            [color, percent] if plain_color(color) && matches!(percent.kind, K::Percentage) => {
                let Some(weight) = parse_numeric_value_with_unit(&percent.text) else {
                    return false;
                };
                if !(0.0..=100.).contains(&weight.value) {
                    return false;
                }
                positive |= weight.value > 0.;
            }
            _ => return false,
        }
    }
    (n == 2 || (n > 2 && syntax.color_mix_variadic)) && positive
}
fn color(t: &Token, assumption: Assumption) -> Option<Feature> {
    let K::Function { name, arguments } = &t.kind else {
        return None;
    };
    let a = arguments.as_slice();
    match name.as_str() {
        "light-dark" if matches!(a,[x,sep,y] if plain_color(x) && matches!(sep.kind,K::Comma) && plain_color(y)) => {
            Some(Feature::LightDark)
        }
        "color-mix" if simple_mix(a, assumption) => Some(Feature::ColorMix),
        "oklch" | "oklab"
            if a.len() == 3
                && a.iter().all(numeric)
                && matches!(a[1].kind, K::Number)
                && matches!(a[2].kind, K::Number)
                && (name != "oklab"
                    || !matches!(assumption,Assumption::Resolved{syntax,..} if !syntax.oklab)) =>
        {
            Some(Feature::OklchOklab)
        }
        "color" if matches!(a,[space,x,y,z] if ["srgb","display-p3"].iter().any(|k| omena_syntax::css_keyword(&space.text).equals(k)) && [x,y,z].iter().all(|v|matches!(v.kind,K::Number) && numeric(v))) => {
            Some(Feature::ColorFunction)
        }
        "rgb"
            if matches!(a,[from,origin,x,y,z] if omena_syntax::css_keyword(&from.text).equals("from") && plain_color(origin) && [x,y,z].iter().all(|v|["r","g","b"].iter().any(|k| omena_syntax::css_keyword(&v.text).equals(k)) || (matches!(v.kind,K::Number) && numeric(v))))
                && parse_relative_color_value(&t.text).is_some() =>
        {
            Some(Feature::RelativeColor)
        }
        _ => None,
    }
}
pub(super) fn declaration(property: &str, value: &str, assumption: Assumption) -> Verdict {
    let property = PropertyNameV0::from_authored(property);
    let Some(name) = property.as_standard_key() else {
        return Verdict::Unknown;
    };
    let name = name.as_str();
    let value = value.to_ascii_lowercase();
    let Ok(tokens) = css_value_component_stream(&value, 0) else {
        return Verdict::Unknown;
    };
    let [t] = tokens.as_slice() else {
        return Verdict::Unknown;
    };
    let feature = match name {
        "margin-inline-start" if px(t) => Some(Feature::LogicalProperties),
        "color" | "background-color" | "background" | "border-color" | "outline-color" => {
            color(t, assumption)
        }
        _ => None,
    };
    if let Some(feature) = feature {
        let can_use = match assumption {
            Assumption::ModernBrowser => true,
            Assumption::TargetCapability(cap) => capability_supports_feature(cap, feature),
            Assumption::Resolved { features, syntax } => {
                syntax.supports_rule && capability_supports_feature(features, feature)
            }
        };
        return if can_use {
            Verdict::AlwaysTrue
        } else {
            Verdict::Unknown
        };
    }
    // The explicit modern profile retains its finite, declared baseline.
    // The legacy target capability DTO has no field for -ms-grid or
    // support for @supports itself. Do not infer the same for a real UA.
    if matches!(assumption, Assumption::ModernBrowser)
        && matches!(
            (name, value.as_str()),
            ("display", "-ms-grid" | "-ms-flexbox" | "-ms-inline-grid") | ("-ms-ime-align", "auto")
        )
    {
        return Verdict::AlwaysFalse;
    }
    if !matches!(assumption, Assumption::ModernBrowser) {
        return Verdict::Unknown;
    }
    let baseline = match (name, &t.kind) {
        // CSS.supports tests syntactic validity. A syntactically valid var()
        // does not require an observed computed value or even a live binding.
        ("display", K::Function { name, arguments }) if name == "var" => {
            matches!(arguments.as_slice(),[key] if key.text.starts_with("--") && key.text.len()>2 &&
                key.text[2..].bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_')))
        }
        ("display", K::Ident) => matches!(
            value.as_str(),
            "grid" | "flex" | "block" | "none" | "inline" | "inline-grid" | "inline-flex"
        ),
        ("flex-wrap", K::Ident) => matches!(value.as_str(), "nowrap" | "wrap" | "wrap-reverse"),
        ("color" | "background-color", _) => plain_color(t),
        ("background-image", K::Function { name, arguments }) if name == "linear-gradient" => {
            matches!(arguments.as_slice(),[x,sep,y] if plain_color(x) && matches!(sep.kind,K::Comma) && plain_color(y))
        }
        ("width" | "height", K::Function { name, arguments }) if name == "min" => {
            matches!(arguments.as_slice(),[x,sep,y] if px(x)&&px(y)&& matches!(sep.kind,K::Comma))
        }
        ("width" | "height", _) => px(t) && !t.text.starts_with('-'),
        _ => false,
    };
    if baseline {
        Verdict::AlwaysTrue
    } else {
        Verdict::Unknown
    }
}
