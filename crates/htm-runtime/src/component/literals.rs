//! Decode manifest defaults and invocation literals before versioning or expansion.

use super::{
    ComponentColor, ComponentInputType, ComponentInputValue, ComponentLength, ComponentNumber,
    MAX_COMPONENT_INPUT_STRING_BYTES,
};
use crate::StateToken;
use crate::package::{PackageErrorKind, PackageLoadError};
use cssparser::{Parser, ParserInput, Token};
use selectors::matching::QuirksMode;
use style_traits::ParsingMode;
use stylo::parser::{Parse, ParserContext};
use stylo::stylesheets::{CssRuleType, Origin, UrlExtraData};
use stylo::values::specified;
use url::Url;

pub(crate) fn parse_component_input_default(
    input_type: ComponentInputType,
    value: &serde_json::Value,
) -> Result<ComponentInputValue, PackageLoadError> {
    let literal = match (input_type, value) {
        (ComponentInputType::Boolean, serde_json::Value::Bool(value)) => {
            return Ok(ComponentInputValue::Boolean(*value));
        }
        (ComponentInputType::Number, serde_json::Value::Number(value)) => value.to_string(),
        (
            ComponentInputType::String
            | ComponentInputType::Token
            | ComponentInputType::Color
            | ComponentInputType::Length,
            serde_json::Value::String(value),
        ) => value.clone(),
        (ComponentInputType::ResourceReference, _) => {
            return Err(PackageLoadError::new(
                PackageErrorKind::ComponentResourceReferenceDefaultForbidden,
                "resource-reference component inputs cannot declare defaults",
            ));
        }
        (ComponentInputType::StateReference, _) => {
            return Err(PackageLoadError::new(
                PackageErrorKind::ComponentStateReferenceDefaultForbidden,
                "state-reference component inputs cannot declare defaults",
            ));
        }
        (ComponentInputType::ActionReference, _) => {
            return Err(PackageLoadError::new(
                PackageErrorKind::ComponentActionReferenceDefaultForbidden,
                "action-reference inputs cannot have defaults",
            ));
        }
        _ => {
            return Err(PackageLoadError::new(
                PackageErrorKind::InvalidComponentInputDefault,
                format!(
                    "component input default must be a JSON value matching `{}`",
                    input_type.as_str()
                ),
            ));
        }
    };
    parse_component_input_literal(input_type, &literal).map_err(|error| {
        PackageLoadError::new(
            PackageErrorKind::InvalidComponentInputDefault,
            error.to_string(),
        )
    })
}

pub(crate) fn parse_component_input_literal(
    input_type: ComponentInputType,
    value: &str,
) -> Result<ComponentInputValue, PackageLoadError> {
    if value.contains('\0') {
        return Err(PackageLoadError::new(
            PackageErrorKind::InvalidComponentInputLiteral,
            "component input literal must not contain NUL",
        ));
    }
    match input_type {
        ComponentInputType::String => {
            if value.len() > MAX_COMPONENT_INPUT_STRING_BYTES {
                return Err(PackageLoadError::new(
                    PackageErrorKind::ComponentInputStringLimit,
                    format!(
                        "component string input exceeds {MAX_COMPONENT_INPUT_STRING_BYTES} UTF-8 bytes"
                    ),
                ));
            }
            Ok(ComponentInputValue::String(value.to_owned()))
        }
        ComponentInputType::Number => ComponentNumber::parse(value)
            .map(ComponentInputValue::Number)
            .map_err(|message| {
                PackageLoadError::new(PackageErrorKind::InvalidComponentInputLiteral, message)
            }),
        ComponentInputType::Boolean => match value {
            "true" => Ok(ComponentInputValue::Boolean(true)),
            "false" => Ok(ComponentInputValue::Boolean(false)),
            _ => Err(PackageLoadError::new(
                PackageErrorKind::InvalidComponentInputLiteral,
                "boolean component inputs accept exactly `true` or `false`",
            )),
        },
        ComponentInputType::Token => value
            .parse::<StateToken>()
            .map(ComponentInputValue::Token)
            .map_err(|()| {
                PackageLoadError::new(
                    PackageErrorKind::InvalidComponentInputLiteral,
                    format!("`{value}` is not a supported state token"),
                )
            }),
        ComponentInputType::Color => parse_component_color(value)
            .map(ComponentInputValue::Color)
            .map_err(|message| {
                PackageLoadError::new(PackageErrorKind::InvalidComponentInputLiteral, message)
            }),
        ComponentInputType::Length => parse_component_length(value)
            .map(ComponentInputValue::Length)
            .map_err(|message| {
                PackageLoadError::new(PackageErrorKind::InvalidComponentInputLiteral, message)
            }),
        ComponentInputType::ResourceReference => Err(PackageLoadError::new(
            PackageErrorKind::ComponentResourceReferenceAssignmentMalformed,
            "resource-reference inputs require a typed `resource:` or `input:` assignment",
        )),
        ComponentInputType::StateReference => Err(PackageLoadError::new(
            PackageErrorKind::ComponentStateReferenceAssignmentMalformed,
            "state-reference inputs require a typed `state:` or `input:` assignment",
        )),
        ComponentInputType::ActionReference => Err(PackageLoadError::new(
            PackageErrorKind::ComponentActionReferenceAssignmentMalformed,
            "action-reference inputs require a typed action assignment",
        )),
    }
}

fn parse_component_color(value: &str) -> Result<ComponentColor, String> {
    crate::stylesheet::validate_css_value_nesting(value).map_err(|error| {
        format!(
            "component color nesting is invalid at {}:{}: {}",
            error.line, error.column, error.message,
        )
    })?;
    let url_data: UrlExtraData = Url::parse("htm-local://package/input")
        .expect("static component input URL is valid")
        .into();
    let context = ParserContext::new(
        Origin::Author,
        &url_data,
        Some(CssRuleType::Style),
        ParsingMode::DEFAULT,
        QuirksMode::NoQuirks,
        Default::default(),
        None,
        None,
        Default::default(),
    );
    let mut parser_input = ParserInput::new(value);
    let mut parser = Parser::new(&mut parser_input);
    let parsed = parser
        .parse_entirely(|parser| specified::Color::parse(&context, parser))
        .map_err(|_| "component color is not a supported context-free CSS color".to_owned())?;
    let specified::Color::Absolute(color) = parsed else {
        return Err(
            "component color must resolve without currentColor or style context".to_owned(),
        );
    };
    let color = color.color.into_srgb_legacy();
    let [red, green, blue, alpha] = [
        color.components.0,
        color.components.1,
        color.components.2,
        color.alpha,
    ]
    .map(cssparser::color::clamp_unit_f32);
    Ok(ComponentColor([red, green, blue, alpha]))
}

fn parse_component_length(value: &str) -> Result<ComponentLength, String> {
    let mut input = ParserInput::new(value);
    let mut parser = Parser::new(&mut input);
    let parsed = parser
        .parse_entirely(|parser| {
            let location = parser.current_source_location();
            match parser.next()? {
                Token::Number { value, .. } if *value == 0.0 => Ok(0.0),
                Token::Dimension { value, unit, .. } if unit.eq_ignore_ascii_case("px") => {
                    Ok(*value)
                }
                _ => Err(location.new_custom_error::<(), ()>(())),
            }
        })
        .map_err(|_| {
            "component length accepts only finite px values or unitless zero".to_owned()
        })?;
    if !parsed.is_finite() {
        return Err("component length must be finite".to_owned());
    }
    let normalized = if parsed == 0.0 { 0.0 } else { parsed };
    Ok(ComponentLength(normalized.to_bits()))
}
