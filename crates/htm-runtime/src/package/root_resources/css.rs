//! Discover provider requests from specified CSS, independently of the current
//! viewport, selector matches and cascade. Parsing here never starts a fetch.

use super::{Requests, invalid};
use crate::PackageLoadError;
use cssparser::{ParseError, ParseErrorKind, Parser, ParserInput, SourceLocation, Token};
use selectors::matching::QuirksMode;
use style_traits::ToCss;
use stylo::font_face::Source;
use stylo::media_queries::MediaList;
use stylo::properties::{
    AppendableValue, LonghandId, PropertyDeclaration, PropertyDeclarationBlock,
    parse_style_attribute,
};
use stylo::servo_arc::Arc;
use stylo::shared_lock::{Locked, SharedRwLock};
use stylo::stylesheets::import_rule::{ImportLayer, ImportSheet, ImportSupportsCondition};
use stylo::stylesheets::{
    AllowImportRules, CssRule, CssRuleType, DocumentStyleSheet, ImportRule, Origin, Stylesheet,
    StylesheetInDocument, StylesheetLoader, UrlExtraData,
};
use stylo::values::{CssUrl, specified::Image};
use url::Url;

// Without a loader Stylo discards @import. Leave the edge unresolved so the
// package walk controls ordering, cycle detection and the import budget.
struct PendingImports;

impl StylesheetLoader for PendingImports {
    fn request_stylesheet(
        &self,
        url: CssUrl,
        source_location: SourceLocation,
        lock: &SharedRwLock,
        _media: Arc<Locked<MediaList>>,
        supports: Option<ImportSupportsCondition>,
        layer: ImportLayer,
    ) -> Arc<Locked<ImportRule>> {
        Arc::new(lock.wrap(ImportRule {
            url,
            stylesheet: ImportSheet::new_pending(),
            supports,
            layer,
            source_location,
        }))
    }
}

pub(super) fn external(
    css: &str,
    base: &Url,
    requests: &mut Requests,
) -> Result<(), PackageLoadError> {
    check_nesting(css)?;
    let lock = SharedRwLock::read_only();
    let sheet = Stylesheet::from_str(
        css,
        UrlExtraData::from(base.clone()),
        Origin::Author,
        Arc::new(lock.wrap(MediaList::empty())),
        lock,
        Some(&PendingImports),
        None,
        QuirksMode::NoQuirks,
        AllowImportRules::Yes,
    );
    embedded(&DocumentStyleSheet(Arc::new(sheet)), base, requests)
}

pub(super) fn inline(
    css: &str,
    base: &Url,
    requests: &mut Requests,
) -> Result<(), PackageLoadError> {
    check_nesting(css)?;
    let block = parse_style_attribute(
        css,
        &UrlExtraData::from(base.clone()),
        None,
        QuirksMode::NoQuirks,
        CssRuleType::Style,
    );
    declarations(&block, base, requests)
}

fn check_nesting(css: &str) -> Result<(), PackageLoadError> {
    crate::stylesheet::validate_css_value_nesting(css)
        .map_err(|_| invalid("root CSS exceeds the nesting limit"))
}

pub(super) fn embedded(
    sheet: &DocumentStyleSheet,
    base: &Url,
    requests: &mut Requests,
) -> Result<(), PackageLoadError> {
    let guard = sheet.0.shared_lock.read();
    let mut stack = vec![sheet.contents(&guard).rules(&guard).iter()];
    while let Some(rules) = stack.last_mut() {
        let Some(rule) = rules.next() else {
            stack.pop();
            continue;
        };
        match rule {
            CssRule::Import(import) => {
                let import = import.read_with(&guard);
                // Blitz requests imports under inactive media queries but
                // refuses imports whose supports condition evaluated false.
                if import.supports.as_ref().is_none_or(|s| s.enabled) {
                    let url = import
                        .url
                        .url()
                        .ok_or_else(|| invalid("invalid CSS import URL"))?;
                    requests.stylesheet(url)?;
                }
                continue;
            }
            CssRule::FontFace(face) => {
                let descriptors = &face.read_with(&guard).descriptors;
                if let (Some(_), Some(sources)) = (&descriptors.font_family, &descriptors.src) {
                    // Bound all URL alternatives without duplicating Blitz's
                    // font format preference logic or consulting local fonts.
                    for source in &sources.0 {
                        if let Source::Url(source) = source {
                            let url = source
                                .url
                                .url()
                                .ok_or_else(|| invalid("invalid CSS font URL"))?;
                            requests.asset(url)?;
                        }
                    }
                }
            }
            CssRule::Style(style) => {
                declarations(
                    style.read_with(&guard).block.read_with(&guard),
                    base,
                    requests,
                )?;
            }
            CssRule::NestedDeclarations(nested) => {
                declarations(
                    nested.read_with(&guard).block.read_with(&guard),
                    base,
                    requests,
                )?;
            }
            // These blocks are not visited by CssRule::children. Discover
            // their URLs only; this does not schedule animation or painting.
            CssRule::Keyframes(rule) => {
                for frame in &rule.read_with(&guard).keyframes {
                    declarations(
                        frame.read_with(&guard).block.read_with(&guard),
                        base,
                        requests,
                    )?;
                }
            }
            CssRule::Property(property) => {
                requests.has_typed_properties |= !property.descriptors.is_universal();
                if let Some(value) = &property.descriptors.initial_value {
                    urls(&value.css, |url| requests.variable(base, url))?;
                }
            }
            _ => {}
        }
        let children = rule.children(&guard);
        if !children.is_empty() {
            stack.push(children.iter());
        }
    }
    Ok(())
}

fn declarations(
    block: &PropertyDeclarationBlock,
    base: &Url,
    requests: &mut Requests,
) -> Result<(), PackageLoadError> {
    for declaration in block.declarations() {
        let images = match declaration {
            PropertyDeclaration::BackgroundImage(images) => &images.0,
            PropertyDeclaration::MaskImage(images) => &images.0,
            PropertyDeclaration::Custom(custom) => {
                urls(&custom.value.to_css_string(), |url| {
                    requests.variable(base, url)
                })?;
                continue;
            }
            PropertyDeclaration::WithVariables(value) => {
                let Some(id @ (LonghandId::BackgroundImage | LonghandId::MaskImage)) =
                    declaration.id().as_longhand()
                else {
                    continue;
                };
                // Stylo reparses substitutions relative to the *consuming*
                // declaration. Direct fallback URLs also use that base.
                requests.variable_base(base)?;
                let mut fallback = |url: &str| match base.join(url) {
                    Ok(url) => requests.asset(&url),
                    Err(_) => Ok(()),
                };
                // WithVariables serializes an expanded shorthand longhand as
                // empty. Recover its original tokens even if sibling longhands
                // were overridden by later declarations in this block.
                let declarations = [declaration];
                let mut css = value.value.to_css_string();
                if css.is_empty() {
                    for shorthand in id.shorthands() {
                        if let Some(AppendableValue::Css(tokens)) =
                            shorthand.get_shorthand_appendable_value(&declarations)
                        {
                            css = tokens.to_owned();
                            break;
                        }
                    }
                }
                urls(&css, &mut fallback)?;
                continue;
            }
            _ => continue,
        };
        // These are the direct URL layers Blitz's flush_image_layers_from_style
        // requests, including all layers of expanded background/mask shorthands.
        for image in images.iter() {
            if let Image::Url(source) = image
                && let Some(url) = source.url()
            {
                requests.asset(url)?;
            }
        }
    }
    Ok(())
}

// Only unparsed CSS variable values need token inspection. Handle escapes,
// quoted/unquoted URLs and nested var() fallbacks, not strings or comments.
fn urls(
    css: &str,
    mut found: impl FnMut(&str) -> Result<(), PackageLoadError>,
) -> Result<(), PackageLoadError> {
    fn visit<'i>(
        parser: &mut Parser<'i, '_>,
        found: &mut impl FnMut(&str) -> Result<(), PackageLoadError>,
    ) -> Result<(), ParseError<'i, PackageLoadError>> {
        while !parser.is_exhausted() {
            if let Ok(value) = parser.try_parse(Parser::expect_url) {
                if !value.is_empty() {
                    found(&value).map_err(|error| parser.new_custom_error(error))?;
                }
            } else if matches!(
                parser.next()?,
                Token::Function(_)
                    | Token::ParenthesisBlock
                    | Token::SquareBracketBlock
                    | Token::CurlyBracketBlock
            ) {
                parser.parse_nested_block(|nested| visit(nested, found))?;
            }
        }
        Ok(())
    }

    check_nesting(css)?;
    let mut input = ParserInput::new(css);
    visit(&mut Parser::new(&mut input), &mut found).map_err(|error| match error.kind {
        ParseErrorKind::Custom(error) => error,
        ParseErrorKind::Basic(_) => invalid("invalid root CSS variable value"),
    })
}

#[cfg(test)]
mod tests {
    use super::super::Request;
    use super::*;

    fn assets(requests: &Requests) -> Vec<&str> {
        requests
            .pending
            .iter()
            .filter_map(|request| match request {
                Request::Asset(url) => Some(url.path()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn inactive_rules_and_font_candidates_use_the_requested_sheet_base() {
        let base = Url::parse("htm-local://package/root/theme/main.css").unwrap();
        let mut requests = Requests::default();
        external(
            r#"@import "nested/base.css" print;
               @import url(skip.css) supports(display: unknown-value);
               @font-face { font-family: demo; src: local(demo), url(../demo.ttf) }
               @media print {
                   .card:hover { background-image: url(first.png), u\72l("second.png") }
               }
               .ignored { content: "url(string.png)"; cursor: url(cursor.png), auto }"#,
            &base,
            &mut requests,
        )
        .unwrap();
        assert_eq!(requests.pending.len(), 4);
        assert!(requests.pending.iter().any(|request| {
            matches!(request, Request::Stylesheet(url) if url.path() == "/root/theme/nested/base.css")
        }));
        assert_eq!(
            assets(&requests),
            [
                "/root/demo.ttf",
                "/root/theme/first.png",
                "/root/theme/second.png"
            ]
        );
    }

    #[test]
    fn variables_are_separate_from_fallbacks_even_in_an_overridden_shorthand() {
        let base = Url::parse("htm-local://package/root/index.html").unwrap();
        let mut requests = Requests::default();
        inline(
            r#"--art: var(--other, u\72l("shared.png"));
               --label: "url(text.png)" /* url(comment.png) */;
               background: var(--art, var(--missing, url(fallback.png))) no-repeat;
               background-color: white;"#,
            &base,
            &mut requests,
        )
        .unwrap();
        assert_eq!(assets(&requests), ["/root/fallback.png"]);
        assert_eq!(requests.variables, ["shared.png".to_string()].into());
        assert_eq!(requests.bases, [base].into());
    }

    #[test]
    fn invalid_import_is_rejected_before_delivering_sheet_bytes_to_blitz() {
        let base = Url::parse("htm-local://package/root/index.html").unwrap();
        let mut requests = Requests::default();
        assert!(external(r#"@import "";"#, &base, &mut requests).is_err());
        assert!(requests.pending.is_empty());
    }
}
