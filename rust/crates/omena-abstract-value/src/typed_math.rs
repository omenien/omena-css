//! CSS Values 4 §10.9. This is a type calculation, not evaluation or a
//! browser-target certificate. The component stream retains group boundaries
//! and the original bytes between tokens, including escapes and comments.
use crate::{
    CssValueGrammarLocusV0 as Locus,
    registered_property::{ANGLE_UNITS, LENGTH_UNITS, RESOLUTION_UNITS, TIME_UNITS},
};
use omena_syntax::ident::{PropertyNameV0, decode_css_identifier_escapes};
use omena_value_lattice::{
    CssValueComponentKindV0 as Kind, CssValueComponentV0 as Token, css_value_component_stream,
    is_container_query_length_unit, numeric_prefix_end,
};
use serde::{Deserialize, Serialize};

const MAX_BYTES: usize = 64 * 1024;
const MAX_COMPONENTS: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CssMathBaseV0 {
    Length,
    Angle,
    Time,
    Frequency,
    Resolution,
    Flex,
    Percent,
}
use CssMathBaseV0 as Base;

/// In order: length, angle, time, frequency, resolution, flex, percentage.
/// An empty map denotes a number. A hint survives cancellation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CssMathTypeV0 {
    pub powers: [i16; 7],
    pub percent_hint: Option<Base>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CssMathContextV0 {
    LengthPercentage,
    Length,
    Number,
    Integer,
    NumberOrPercentage,
    Percentage,
    Time,
    Angle,
    Resolution,
    Frequency,
    Flex,
}
use CssMathContextV0 as Context;
use CssMathTypeV0 as Ty;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CssMathReasonV0 {
    InvalidSyntax,
    OperatorWhitespace,
    ArgumentCount,
    IncompatibleSum,
    IncompatibleContext,
    Substitution,
    UnsupportedFunction,
    UnsupportedUnit,
    UnsupportedContext,
    TokenStream,
    Budget,
    ImplementationDisagreement,
}
use CssMathReasonV0 as Why;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CssMathJudgementV0 {
    Valid {
        context: Context,
        result: Ty,
    },
    Invalid {
        context: Context,
        result: Option<Ty>,
        reason: Why,
        locus: Locus,
    },
    Unknown {
        context: Option<Context>,
        reason: Why,
        locus: Locus,
    },
}
use CssMathJudgementV0 as Judgement;

impl Ty {
    fn base(b: Base) -> Self {
        let mut t = Self::default();
        t.powers[b as usize] = 1;
        t
    }
    fn hinted(b: Base) -> Self {
        Self {
            percent_hint: Some(b),
            ..Self::base(b)
        }
    }
    fn is(self, b: Base) -> bool {
        self.powers == Self::base(b).powers
    }
    // Each leaf inherits the *same* top-level calculation context. Percentages
    // already have that context's dimension and hint. A second non-null hint
    // cannot occur, and no operand can request a different conversion here.
    fn combine(mut self, right: Self, op: &Token) -> Result<Self, Issue> {
        self.percent_hint = self.percent_hint.or(right.percent_hint);
        match op.text.as_str() {
            "+" | "-" | "," if self.powers != right.powers => {
                return Err(issue(Why::IncompatibleSum, op));
            }
            "*" | "/" => {
                let sign = if op.text == "/" { -1 } else { 1 };
                // The traversal budget bounds every absolute exponent to 1024.
                for (left, r) in self.powers.iter_mut().zip(right.powers) {
                    *left += sign * r;
                }
            }
            _ => {}
        }
        Ok(self)
    }
}

impl Context {
    pub(crate) fn reference(name: &str) -> Option<Self> {
        Some(match name {
            "number" => Self::Number,
            "integer" => Self::Integer,
            "length" => Self::Length,
            "percentage" => Self::Percentage,
            "length-percentage" => Self::LengthPercentage,
            "alpha-value" => Self::NumberOrPercentage,
            "angle" => Self::Angle,
            "time" => Self::Time,
            "resolution" => Self::Resolution,
            "frequency" => Self::Frequency,
            "flex" => Self::Flex,
            _ => return None,
        })
    }
    // Entire one-function values only. The registry handles alternatives,
    // multi-value grammars, positions and nested contexts independently.
    pub(crate) fn property(property: &PropertyNameV0) -> Option<Self> {
        Some(match property.canonical_name() {
            "width"
            | "height"
            | "min-width"
            | "min-height"
            | "max-width"
            | "max-height"
            | "inline-size"
            | "block-size"
            | "top"
            | "right"
            | "bottom"
            | "left"
            | "inset"
            | "padding"
            | "padding-left"
            | "padding-right"
            | "padding-top"
            | "padding-bottom"
            | "margin"
            | "margin-left"
            | "margin-right"
            | "margin-top"
            | "margin-bottom"
            | "font-size"
            | "text-indent"
            | "column-gap"
            | "row-gap"
            | "gap"
            | "border-radius"
            | "flex-basis"
            | "margin-block-start"
            | "margin-inline-start"
            | "margin-block-end"
            | "margin-inline-end"
            | "padding-inline-start"
            | "padding-inline-end"
            | "padding-block-start"
            | "padding-block-end" => Self::LengthPercentage,
            "border-width"
            | "border-top-width"
            | "border-left-width"
            | "border-bottom-width"
            | "border-right-width"
            | "outline-width"
            | "outline-offset"
            | "perspective" => Self::Length,
            "opacity" | "scale" | "fill-opacity" | "stroke-opacity" | "stop-opacity"
            | "flood-opacity" => Self::NumberOrPercentage,
            "z-index" | "order" | "column-count" | "orphans" | "widows" => Self::Integer,
            "flex-grow" | "flex-shrink" | "animation-iteration-count" => Self::Number,
            "animation-duration"
            | "animation-delay"
            | "transition-duration"
            | "transition-delay" => Self::Time,
            "rotate" => Self::Angle,
            _ => return None,
        })
    }
    pub(crate) fn registered(syntax: &str) -> Option<Self> {
        let name = syntax.trim().strip_prefix('<')?.strip_suffix('>')?;
        let ctx = Self::reference(name)?;
        (!matches!(ctx, Self::Flex | Self::Frequency | Self::NumberOrPercentage)).then_some(ctx)
    }
    fn accepts(self, t: Ty) -> bool {
        if t.percent_hint.is_some()
            && !matches!(
                self,
                Self::LengthPercentage | Self::Percentage | Self::NumberOrPercentage
            )
        {
            return false;
        }
        match self {
            Self::Number | Self::Integer => t.powers == [0; 7],
            Self::NumberOrPercentage => t.is(Base::Percent) || t.powers == [0; 7],
            Self::LengthPercentage | Self::Length => t.is(Base::Length),
            Self::Percentage => t.is(Base::Percent),
            Self::Time => t.is(Base::Time),
            Self::Angle => t.is(Base::Angle),
            Self::Resolution => t.is(Base::Resolution),
            Self::Frequency => t.is(Base::Frequency),
            Self::Flex => t.is(Base::Flex),
        }
    }
}

/// Bare zero can be accepted where a <length> is expected. A function with
/// a <number> result has no such exception, even when its value is zero.
pub fn css_property_accepts_calculated_number_v0(property: &str) -> bool {
    let property = PropertyNameV0::from_authored(property);
    Context::property(&property).is_some_and(|context| context.accepts(Ty::default()))
        || matches!(
            property.canonical_name(),
            "line-height" | "grid-row" | "grid-column"
        )
}

fn locus(t: &Token) -> Locus {
    Locus {
        start: t.span.start,
        end: t.span.end,
    }
}
struct Issue(Why, Locus);
fn issue(why: Why, t: &Token) -> Issue {
    Issue(why, locus(t))
}
fn math_name(t: &Token) -> Option<&str> {
    match &t.kind {
        Kind::Function { name, .. }
            if matches!(name.as_str(), "calc" | "min" | "max" | "clamp") =>
        {
            Some(name)
        }
        _ => None,
    }
}

fn transform_slots(name: &str) -> Option<(Context, bool)> {
    Some(match name {
        "translate" | "translatex" | "translatey" => {
            (Context::LengthPercentage, name == "translate")
        }
        "translatez" => (Context::Length, false),
        "rotate" | "rotatex" | "rotatey" | "rotatez" | "skew" | "skewx" | "skewy" => {
            (Context::Angle, name == "skew")
        }
        "scale" | "scalex" | "scaley" | "scalez" => (Context::NumberOrPercentage, name == "scale"),
        _ => return None,
    })
}

/// A recognized CSS transform head alone has no authority over the
/// argument types. Require a complete argument list and use each slot's
/// calculation context. A different signature falls back to the registry.
pub(crate) fn typed_transform_arguments(name: &str, args: &[Token]) -> bool {
    let Some((context, pair)) = transform_slots(name) else {
        return false;
    };
    let accepts = |t: &Token| {
        if math_name(t).is_some() {
            return matches!(judge_component(context, t), Judgement::Valid { .. });
        }
        if !matches!(t.kind, Kind::Number | Kind::Dimension | Kind::Percentage) {
            return false;
        }
        if matches!(t.kind, Kind::Number) && t.text.parse::<f64>() == Ok(0.) {
            return true;
        }
        let mut tree = Calculation::new(context);
        tree.operand(t).is_ok_and(|ty| context.accepts(ty))
    };
    match args {
        [x] => accepts(x),
        [x, comma, y] if pair && matches!(comma.kind, Kind::Comma) => accepts(x) && accepts(y),
        _ => false,
    }
}

fn space_between(parent: &Token, left: &Token, right: &Token) -> bool {
    let start = left.span.end - parent.span.start;
    let end = right.span.start - parent.span.start;
    let mut gap = &parent.text[start..end];
    while let Some(other) = gap.strip_prefix("/*") {
        let Some((_, rest)) = other.split_once("*/") else {
            return false;
        };
        gap = rest;
    }
    matches!(
        gap.as_bytes().first(),
        Some(b' ' | b'\t' | b'\r' | b'\n' | b'\x0c')
    )
}

struct Calculation {
    context: Context,
    division: bool,
    flex: bool,
    percent: bool,
    physical: bool,
}

impl Calculation {
    fn new(context: Context) -> Self {
        Self {
            context,
            division: false,
            flex: false,
            percent: false,
            physical: false,
        }
    }

    fn operand(&mut self, token: &Token) -> Result<Ty, Issue> {
        match &token.kind {
            Kind::Number => Ok(Ty::default()),
            Kind::Percentage => {
                self.percent = true;
                Ok(Ty::hinted(if self.context == Context::LengthPercentage {
                    Base::Length
                } else {
                    Base::Percent
                }))
            }
            Kind::Dimension => {
                let i = numeric_prefix_end(&token.text)
                    .ok_or_else(|| issue(Why::TokenStream, token))?;
                let unit = decode_css_identifier_escapes(&token.text[i..]).to_ascii_lowercase();
                let unit = unit.as_str();
                self.physical = true;
                Ok(Ty::base(
                    if LENGTH_UNITS.contains(&unit) || is_container_query_length_unit(unit) {
                        Base::Length
                    } else if ANGLE_UNITS.contains(&unit) {
                        Base::Angle
                    } else if TIME_UNITS.contains(&unit) {
                        Base::Time
                    } else if RESOLUTION_UNITS.contains(&unit) {
                        Base::Resolution
                    } else if matches!(unit, "hz" | "khz") {
                        Base::Frequency
                    } else if unit == "fr" {
                        self.flex = true;
                        Base::Flex
                    } else {
                        return Err(issue(Why::UnsupportedUnit, token));
                    },
                ))
            }
            Kind::Ident
                if matches!(
                    decode_css_identifier_escapes(&token.text)
                        .to_ascii_lowercase()
                        .as_str(),
                    "pi" | "e" | "infinity" | "-infinity" | "nan"
                ) =>
            {
                Ok(Ty::default())
            }
            Kind::Function { arguments, .. } => {
                let name =
                    math_name(token).ok_or_else(|| issue(Why::UnsupportedFunction, token))?;
                let mut count = 0;
                let mut result: Option<Ty> = None;
                let mut start = 0;
                for end in (0..=arguments.len())
                    .filter(|&i| i == arguments.len() || matches!(arguments[i].kind, Kind::Comma))
                {
                    count += 1;
                    let part = &arguments[start..end];
                    if !(name == "clamp"
                        && matches!(count, 1 | 3)
                        && matches!(part,[t] if matches!(t.kind,Kind::Ident)&&decode_css_identifier_escapes(&t.text).eq_ignore_ascii_case("none")))
                    {
                        let next = self.sum(token, part)?;
                        result = Some(if let Some(left) = result {
                            left.combine(next, &arguments[start - 1])?
                        } else {
                            next
                        });
                    }
                    start = end + 1;
                }
                if (name == "clamp" && count != 3) || (name == "calc" && count != 1) {
                    return Err(issue(Why::ArgumentCount, token));
                }
                result.ok_or_else(|| issue(Why::ArgumentCount, token))
            }
            Kind::Parenthesized { values } => self.sum(token, values),
            _ => Err(issue(Why::InvalidSyntax, token)),
        }
    }

    // Stream the typed tree in precedence order. Signs belong to numeric
    // tokens, not to arbitrary groups. A sum consumes its entire slice.
    fn sum(&mut self, parent: &Token, values: &[Token]) -> Result<Ty, Issue> {
        let mut cursor = 0;
        let mut total = self.product(parent, values, &mut cursor)?;
        while let Some(op) = values.get(cursor) {
            if !matches!(op.text.as_str(), "+" | "-") {
                return Err(issue(Why::InvalidSyntax, op));
            }
            let next = values
                .get(cursor + 1)
                .ok_or_else(|| issue(Why::InvalidSyntax, op))?;
            if !space_between(parent, &values[cursor - 1], op) || !space_between(parent, op, next) {
                return Err(issue(Why::OperatorWhitespace, op));
            }
            cursor += 1;
            let term = self.product(parent, values, &mut cursor)?;
            total = total.combine(term, op)?;
        }
        Ok(total)
    }
    fn product(
        &mut self,
        parent: &Token,
        values: &[Token],
        cursor: &mut usize,
    ) -> Result<Ty, Issue> {
        let Some(first) = values.get(*cursor) else {
            return Err(issue(Why::InvalidSyntax, parent));
        };
        *cursor += 1;
        let mut term = self.operand(first)?;
        while let Some(op) = values
            .get(*cursor)
            .filter(|op| matches!(op.text.as_str(), "*" | "/"))
        {
            let next = values
                .get(*cursor + 1)
                .ok_or_else(|| issue(Why::InvalidSyntax, op))?;
            *cursor += 2;
            self.division |= op.text == "/";
            term = term.combine(self.operand(next)?, op)?;
        }
        Ok(term)
    }
}

/// Consult the complete tree first. Even a later substitution can change the
/// token sequence or expose a fallback. A bad prefix cannot override that fact.
fn prerequisites(token: &Token) -> Result<(), Issue> {
    if token.text.len() > MAX_BYTES {
        return Err(issue(Why::Budget, token));
    }
    let mut left = MAX_COMPONENTS;
    let mut stack = vec![std::slice::from_ref(token)];
    while let Some(tokens) = stack.pop() {
        left = left
            .checked_sub(tokens.len())
            .ok_or_else(|| issue(Why::Budget, token))?;
        for t in tokens {
            match &t.kind {
                Kind::Function { name, .. } if matches!(name.as_str(), "var" | "env" | "attr") => {
                    return Err(issue(Why::Substitution, t));
                }
                Kind::Function { arguments, .. } => stack.push(arguments),
                Kind::Parenthesized { values }
                | Kind::Bracketed { values }
                | Kind::Braced { values } => stack.push(values),
                _ => {}
            }
        }
    }
    Ok(())
}

pub(crate) fn judge_component(context: Context, token: &Token) -> Judgement {
    let mut tree = Calculation::new(context);
    match prerequisites(token).and_then(|()| tree.operand(token)) {
        Err(Issue(Why::IncompatibleSum, locus))
            if context == Context::NumberOrPercentage
                && tree.percent
                && tree.physical
                && tree.division =>
        {
            Judgement::Unknown {
                context: Some(context),
                reason: Why::ImplementationDisagreement,
                locus,
            }
        }
        Err(Issue(reason, locus)) => match reason {
            Why::InvalidSyntax
            | Why::OperatorWhitespace
            | Why::ArgumentCount
            | Why::IncompatibleSum => Judgement::Invalid {
                context,
                result: None,
                reason,
                locus,
            },
            _ => Judgement::Unknown {
                context: Some(context),
                reason,
                locus,
            },
        },
        // Keep the target-sensitive fragment observational. A flex cancellation
        // is not interoperable. Percent/length division in an alpha context is
        // accepted by some engines even though the exponents do not cancel.
        Ok(result)
            if (tree.flex && context.accepts(result))
                || (context == Context::NumberOrPercentage
                    && tree.percent
                    && tree.physical
                    && tree.division
                    && !context.accepts(result)) =>
        {
            Judgement::Unknown {
                context: Some(context),
                reason: Why::ImplementationDisagreement,
                locus: locus(token),
            }
        }
        Ok(result) if context.accepts(result) => Judgement::Valid { context, result },
        Ok(result) => Judgement::Invalid {
            context,
            result: Some(result),
            reason: Why::IncompatibleContext,
            locus: locus(token),
        },
    }
}

pub(crate) fn whole_math(context: Option<Context>, tokens: &[Token]) -> Option<Judgement> {
    let [token] = tokens else {
        return None;
    };
    math_name(token)?;
    Some(match context {
        Some(ctx) => judge_component(ctx, token),
        None => Judgement::Unknown {
            context,
            reason: Why::UnsupportedContext,
            locus: locus(token),
        },
    })
}

// Only report a failed premise when *all* positions in the shorthand
// use the same calculation context. Never infer validity of its siblings.
pub(crate) fn invalid_component(property: &PropertyNameV0, tokens: &[Token]) -> Option<Judgement> {
    if property.canonical_name() == "transform" {
        return inspect_slots(property, tokens).filter(|j| matches!(j, Judgement::Invalid { .. }));
    }
    let context = Context::property(property)?;
    let pending = |t: &Token| {
        matches!(&t.kind,Kind::Function{name,..}
        if matches!(name.as_str(),"var"|"attr"|"env"))
    };
    if tokens.len() < 2 || !uniform_slots(property) || tokens.iter().any(pending) {
        return None;
    }
    tokens.iter().find_map(|t| {
        math_name(t)?;
        let result = judge_component(context, t);
        matches!(result, Judgement::Invalid { .. }).then_some(result)
    })
}

fn uniform_slots(property: &PropertyNameV0) -> bool {
    matches!(
        property.canonical_name(),
        "margin" | "padding" | "gap" | "inset" | "border-radius" | "border-width"
    )
}

// A transform signature fixes each slot's type, including unitless zero
// outside a calculation. An unknown signature cannot grant validity to
// another slot. A single result cannot represent different result types.
fn inspect_slots(property: &PropertyNameV0, tokens: &[Token]) -> Option<Judgement> {
    let mut slots = Vec::new();
    if uniform_slots(property) {
        let context = Context::property(property)?;
        for t in tokens {
            if math_name(t).is_some() {
                slots.push((context, t));
            }
        }
    } else if property.canonical_name() == "transform" {
        for t in tokens {
            let Kind::Function { name, arguments } = &t.kind else {
                return None;
            };
            let (context, pair) = transform_slots(name)?;
            match arguments.as_slice() {
                [_] => (),
                [_, comma, _] if pair && matches!(comma.kind, Kind::Comma) => (),
                _ => return None,
            }
            for a in arguments {
                if math_name(a).is_some() {
                    slots.push((context, a));
                }
            }
        }
    }
    let mut slots = slots.into_iter();
    let (ctx, first) = slots.next()?;
    let mut result = judge_component(ctx, first);
    for (context, token) in slots {
        if matches!(result, Judgement::Invalid { .. }) {
            break;
        }
        let next = judge_component(context, token);
        if matches!(next, Judgement::Invalid { .. }) {
            return Some(next);
        }
        if next != result {
            result = Judgement::Unknown {
                context: None,
                reason: Why::UnsupportedContext,
                locus: locus(token),
            };
        }
    }
    Some(result)
}

/// At a use site, report embedded arithmetic as well as a single whole
/// calculation. A positive slot judgement requires a valid enclosing value.
/// This is a consumer of the grammar, never used by the grammar itself.
pub fn inspect_css_math_use_v0(property: &str, value: &str) -> Option<Judgement> {
    if let result @ Some(_) = type_css_math_v0(property, value) {
        return result;
    }
    if !value.contains('(') {
        return None;
    }
    let property = PropertyNameV0::from_authored(property);
    let tokens = css_value_component_stream(value, 0).ok()?;
    let result = inspect_slots(&property, &tokens)?;
    if matches!(result, Judgement::Valid { .. })
        && crate::validate_standard_property_value_v0(property.canonical_name(), value).class
            != crate::CssValueValidationClassV0::Valid
    {
        return Some(Judgement::Unknown {
            context: None,
            reason: Why::UnsupportedContext,
            locus: locus(tokens.first()?),
        });
    }
    Some(result)
}

/// Inspect a whole math expression for a standard property. Offsets are UTF-8
/// byte offsets relative to the supplied value, not to an expanded stylesheet.
/// None indicates a different grammar (including multi-component values).
pub fn type_css_math_v0(property: &str, value: &str) -> Option<Judgement> {
    if !value.contains('(') {
        return None;
    }
    let property = PropertyNameV0::from_authored(property);
    let context = Context::property(&property);
    if value.len() > MAX_BYTES {
        return Some(Judgement::Unknown {
            context,
            reason: Why::Budget,
            locus: Locus {
                start: 0,
                end: value.len(),
            },
        });
    }
    match css_value_component_stream(value, 0) {
        Ok(tokens) => {
            whole_math(context, &tokens).or_else(|| invalid_component(&property, &tokens))
        }
        Err(e) => Some(Judgement::Unknown {
            context,
            reason: if e.message.contains("budget") {
                Why::Budget
            } else {
                Why::TokenStream
            },
            locus: Locus {
                start: e.span.start,
                end: e.span.end,
            },
        }),
    }
}

/// Preserve the original numeric tokens for the legacy dimension vocabulary.
/// Neither the set of units nor the count of leaves decides type validity.
pub fn css_math_literals_v0(value: &str) -> Option<Vec<String>> {
    if value.len() > MAX_BYTES || !value.contains('(') {
        return None;
    }
    let tokens = css_value_component_stream(value, 0).ok()?;
    let [token] = tokens.as_slice() else {
        return None;
    };
    math_name(token)?;
    prerequisites(token).ok()?;
    let mut literals = Vec::new();
    let mut pending = vec![token];
    while let Some(part) = pending.pop() {
        match &part.kind {
            Kind::Number | Kind::Percentage | Kind::Dimension => {
                literals.push(decode_css_identifier_escapes(&part.text).into_owned())
            }
            Kind::Parenthesized { values }
            | Kind::Function {
                arguments: values, ..
            } => pending.extend(values.iter().rev()),
            _ => {}
        }
    }
    Some(literals)
}

/// Additional admission for moving a math expression from computed-value
/// time to parse time. Targets without typed division, constants or unbounded
/// clamp endpoints can discard an inlined declaration and expose a loser.
/// Keep the portable subset separate from the Values 4 typing judgement.
pub fn css_math_substitution_is_portable_v0(value: &str) -> bool {
    if !value.contains('(') {
        return true;
    }
    let Ok(tokens) = css_value_component_stream(value, 0) else {
        return false;
    };
    fn portable(tokens: &[Token], math: bool) -> bool {
        for (i, t) in tokens.iter().enumerate() {
            match &t.kind {
                Kind::Function { name, arguments } => {
                    let numeric = math_name(t).is_some();
                    if (math && !numeric)
                        || matches!(
                            name.as_str(),
                            "sign"
                                | "abs"
                                | "round"
                                | "hypot"
                                | "pow"
                                | "mod"
                                | "rem"
                                | "sqrt"
                                | "log"
                                | "exp"
                                | "sin"
                                | "cos"
                                | "tan"
                        )
                    {
                        return false;
                    }
                    if !portable(arguments, numeric) {
                        return false;
                    }
                }
                Kind::Parenthesized { values } => {
                    if !portable(values, math) {
                        return false;
                    }
                }
                Kind::Slash if math => {
                    let Some(n) = tokens.get(i + 1).filter(|n| matches!(n.kind, Kind::Number))
                    else {
                        return false;
                    };
                    if !n
                        .text
                        .parse::<f64>()
                        .is_ok_and(|n| n.is_finite() && n != 0.)
                    {
                        return false;
                    }
                }
                Kind::Delimiter if math && t.text == "*" => {
                    if !(i > 0 && matches!(tokens[i - 1].kind, Kind::Number)
                        || tokens
                            .get(i + 1)
                            .is_some_and(|n| matches!(n.kind, Kind::Number)))
                    {
                        return false;
                    }
                }
                Kind::Ident if math => return false,
                Kind::Dimension if math => {
                    let Some(n) = numeric_prefix_end(&t.text) else {
                        return false;
                    };
                    if !matches!(
                        t.text[n..].to_ascii_lowercase().as_str(),
                        "px" | "em"
                            | "rem"
                            | "pt"
                            | "cm"
                            | "mm"
                            | "pc"
                            | "in"
                            | "vh"
                            | "vw"
                            | "vmin"
                            | "vmax"
                            | "s"
                            | "ms"
                            | "deg"
                            | "turn"
                            | "rad"
                            | "grad"
                    ) {
                        return false;
                    }
                }
                _ => {}
            }
        }
        true
    }
    portable(&tokens, false)
}

/// Convert a registered value after var() expansion, before it is read by
/// another binding. Validity of the registration does not imply that its
/// original calculation is a serialization of the computed value.
pub fn compute_registered_tokens_v0(
    syntax: &str,
    text: &str,
) -> omena_cascade::RegisteredComputationV0 {
    use crate::CssValueValidationClassV0 as V;
    use omena_cascade::RegisteredComputationV0 as C;
    let syntax = syntax.trim().trim_matches(['\'', '"']);
    if syntax == "*" {
        return C::Computed(text.to_owned());
    }
    match crate::validate_registered_property_value_v0(syntax, text).class {
        V::Invalid => return C::Invalid,
        V::NotValidatable => return C::Unknown,
        V::Valid => {}
    }
    // Registration validity is distinct from whether the computed
    // tokens may be replayed on another element. A light-dark() selected
    // on a light parent cannot be relocated to a dark child.
    if registered_value_uses_context(syntax, text, true) {
        return C::Unknown;
    }
    if syntax.contains("<integer>") && text.contains('(') {
        if syntax != "<integer>" || text.len() > MAX_BYTES {
            return C::Unknown;
        }
        let Some(v) = omena_value_lattice::parse_reducible_calc_value(text) else {
            return C::Unknown;
        };
        let Ok(n) = v.parse::<f64>() else {
            return C::Unknown;
        };
        if !n.is_finite() || n.abs() > 16_777_216.0 {
            return C::Unknown;
        }
        // CSS rounds halves toward positive infinity, including negatives.
        let floor = n.floor();
        let rounded = if n - floor >= 0.5 { floor + 1.0 } else { floor };
        return C::Computed((rounded as i32).to_string());
    }
    C::Computed(text.to_owned())
}

/// Reject registrations or cross-element inline plans whose value depends on
/// the element or on a document-specific computed environment. An unsupported
/// function must not silently prove independence from font-relative units.
pub fn css_value_needs_computation_context_v0(syntax: &str, text: &str) -> bool {
    registered_value_uses_context(syntax, text, false)
}

fn registered_value_uses_context(syntax: &str, text: &str, replay: bool) -> bool {
    let syntax = syntax.trim().trim_matches(['\'', '"']);
    if syntax == "*" {
        return false;
    }
    if !text.contains('(') {
        return omena_cascade::registration_needs_element_context_v0(syntax, text);
    }
    if text.len() > MAX_BYTES {
        return true;
    }
    let Ok(tokens) = css_value_component_stream(text, 0) else {
        return true;
    };
    let mut stack = vec![tokens.as_slice()];
    while let Some(parts) = stack.pop() {
        for t in parts {
            match &t.kind {
                Kind::Dimension => {
                    let Some(i) = numeric_prefix_end(&t.text) else {
                        return true;
                    };
                    let unit = decode_css_identifier_escapes(&t.text[i..]).to_ascii_lowercase();
                    if !matches!(
                        unit.as_str(),
                        "px" | "pt"
                            | "pc"
                            | "mm"
                            | "cm"
                            | "in"
                            | "q"
                            | "s"
                            | "ms"
                            | "deg"
                            | "turn"
                            | "rad"
                            | "grad"
                            | "dppx"
                            | "dpcm"
                            | "dpi"
                            | "x"
                            | "hz"
                            | "khz"
                    ) {
                        return true;
                    }
                }
                Kind::Function { name, arguments } => {
                    if matches!(
                        name.as_str(),
                        "var"
                            | "env"
                            | "attr"
                            | "if"
                            | "anchor"
                            | "anchor-size"
                            | "sibling-count"
                            | "sibling-index"
                    ) || name.starts_with("--")
                        || (replay && matches!(name.as_str(), "light-dark" | "contrast-color"))
                    {
                        return true;
                    }
                    stack.push(arguments);
                }
                Kind::Parenthesized { values }
                | Kind::Bracketed { values }
                | Kind::Braced { values } => stack.push(values),
                Kind::Ident
                    if decode_css_identifier_escapes(&t.text)
                        .eq_ignore_ascii_case("currentcolor") =>
                {
                    return true;
                }
                _ => {}
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CssValueValidationClassV0::*, validate_registered_property_value_v0 as registered,
        validate_standard_property_value_v0 as standard,
    };
    #[test]
    fn operators_keep_the_context_hint_after_dimension_cancellation() {
        for (name, expr) in [
            ("width", "calc(100% - 8px)"),
            ("width", "calc(1px * 3 / 1s * 3s)"),
            ("opacity", "calc(1px / 2rem)"),
            ("opacity", "calc(25% / 10%)"),
            ("width", "clamp(none, 2px, none)"),
            ("z-index", "calc(1.5)"),
            ("width", r"c\61 lc(1e2p\78  + 1rem)"),
            ("width", "calc(2 * (3px / 1))"),
            ("width", "calc(1px /*x*/+/*x*/ 1px)"),
            ("width", "calc(-2px)"),
        ] {
            assert_eq!(standard(name, expr).class, Valid, "{name}: {expr}");
        }
        for (name, expr) in [
            ("opacity", "calc(.25 + 25%)"),
            ("width", "calc(1px / 1px)"),
            ("width", "calc(1px * 1px)"),
            ("z-index", "calc(50% / 25%)"),
            ("border-width", "calc(1% / 1% * 1px)"),
            ("width", "calc(0 + 1px)"),
            ("width", "calc(1px + 1s * 0)"),
            ("width", "calc(1px/**/+/**/1px)"),
            ("width", "calc(1px/* */+/* */1px)"),
            ("width", "calc(1px + 1px 1px)"),
            ("width", "calc(- (1px))"),
            ("width", "min(,1px)"),
        ] {
            assert_eq!(standard(name, expr).class, Invalid, "{name}: {expr}");
        }
        assert_eq!(registered("<number>", "calc(100px / 1px)").class, Valid);
        assert_eq!(registered("<length>", "calc(100px / 1px)").class, Invalid);
        assert_eq!(
            registered("<length-percentage>", "min(10%, 1em)").class,
            Valid
        );
        assert_eq!(registered("<length>", "min(10%, 1em)").class, Invalid);
        for expr in [
            "calc(1px + var(--x))",
            "calc(sin(.3) * 1px)",
            "calc(2px + 10future)",
            "calc(1px + 1s + env(test))",
        ] {
            assert_eq!(standard("width", expr).class, NotValidatable, "{expr}");
        }
    }

    #[test]
    fn portable_substitution_requires_more_than_valid_arithmetic() {
        for value in ["calc(2 * 1px)", "calc((2px + 1px) / 2)", "min(1rem, 20%)"] {
            assert!(css_math_substitution_is_portable_v0(value));
        }
        for value in [
            "calc(1px / 1px * 1px)",
            "calc(1px / 0)",
            "clamp(none,1px,2px)",
            "calc(infinity * 1px)",
            "calc(2cqw + 3px)",
        ] {
            assert!(!css_math_substitution_is_portable_v0(value), "{value}");
        }
        assert!(css_value_needs_computation_context_v0(
            "<length>",
            "calc(1em + 2px)"
        ));
        assert!(!css_value_needs_computation_context_v0(
            "<length>",
            "calc(1cm + 2px)"
        ));
        assert!(css_value_needs_computation_context_v0(
            "<number>",
            "calc(1em / 1px)"
        ));
    }

    #[test]
    fn a_transform_can_prove_the_slots_it_actually_consumes() {
        for valid in [
            "translate(calc(1px + 2px))",
            "translate(calc(10% - 1rem), 2px)",
            "rotate(calc(5deg + 1turn))",
            "scale(calc(1 - .5))",
        ] {
            assert_eq!(standard("transform", valid).class, Valid, "{valid}");
        }
        for unproven in [
            "translate(calc(1s))",
            "translate(calc(1px), 1turn)",
            "translate(calc(1px) 1px)",
            "rotate(calc((0.25turn error)))",
            "rotate(calc(sign(50%) * 1deg))",
            "translateZ(calc(50% + 1px))",
            "translate(calc(2 * 1px),)",
            "scale(calc(1px))",
        ] {
            assert_ne!(standard("transform", unproven).class, Valid, "{unproven}");
        }
    }

    #[test]
    fn bounds_refuse_only_the_affected_expression() {
        let many = format!("calc({}1px)", "1px + ".repeat(520));
        let deep = format!("calc({}1px{})", "(".repeat(1000), ")".repeat(1000));
        for value in [many, deep] {
            assert!(matches!(
                type_css_math_v0("width", &value),
                Some(Judgement::Unknown {
                    reason: Why::Budget,
                    ..
                })
            ));
            assert_eq!(standard("width", &value).class, NotValidatable);
        }
        let supported = format!("calc({}1px{})", "(".repeat(31), ")".repeat(31));
        assert_eq!(standard("width", &supported).class, Valid);
    }
}
