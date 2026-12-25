//! Compiles theme TOML supplied by the caller into validated rules and tokens.

mod gradient;
mod transition;

use super::{
    BorderWidths, RingRule, Rule, ShadowRule, StateSelector, StateVariant, Theme, ThemeError,
    Tokens, Value, WidgetRules,
};
use crate::{
    BlendMode, Edges, PointerCursor,
    linear::LinearPalette,
    patch::{valid_font_size, valid_number},
};
use oxiview_base::Color;
use std::collections::BTreeMap;
use toml::{Table, Value as Toml};

pub(super) fn parse(source: &str, linear: bool) -> Result<Theme, ThemeError> {
    let _span = tracing::debug_span!("style.theme_compile", linear).entered();
    let mut document = source
        .parse::<Table>()
        .map_err(|error| ThemeError::new("theme", error.to_string()))?;
    let version = document.remove("version").and_then(|v| v.as_integer());
    if version != Some(1) {
        return Err(ThemeError::new(
            "version",
            "expected theme format version 1",
        ));
    }
    let linear = match document.remove("palette") {
        None => linear,
        Some(value) if value.as_str() == Some("linear") => true,
        Some(_) => return Err(ThemeError::new("palette", "expected the linear palette")),
    };
    let mut base = tokens(
        take_table(&mut document, "tokens", "tokens")?,
        "tokens",
        None,
    )?;
    let mut dark_seed = BTreeMap::new();
    if linear {
        let light = LinearPalette::light();
        let dark = LinearPalette::dark();
        dark_seed.extend(dark.tokens().into_iter().chain([
            ("accent_readable_hover", dark.accent),
            ("control_thumb", dark.container_high),
            ("system_accent", dark.focus_ring),
        ]));
        for (name, color) in light.tokens().into_iter().chain([
            ("accent_readable_hover", light.accent_hover),
            ("control_thumb", light.elevated),
            ("system_accent", light.focus_ring),
        ]) {
            if base.colors.contains_key(name) {
                dark_seed.remove(name);
            } else {
                base.colors.insert(name.to_owned(), color);
            }
        }
    }
    let mut dark = tokens(
        take_table(&mut document, "dark", "dark")?,
        "dark",
        Some(&base),
    )?;
    for (name, color) in dark_seed {
        dark.colors.entry(name.to_owned()).or_insert(color);
    }
    let high_contrast = tokens(
        take_table(&mut document, "high_contrast", "high_contrast")?,
        "high_contrast",
        Some(&base),
    )?;
    let rules = take_table(&mut document, "rules", "rules")?
        .into_iter()
        .map(|(widget, table)| {
            let key = format!("rules.{widget}");
            if !valid_name(&widget) {
                return Err(ThemeError::new(key, "invalid widget type"));
            }
            Ok((widget, widget_rules(into_table(table, &key)?, &key, &base)?))
        })
        .collect::<Result<_, _>>()?;
    no_unknown_keys(document, "")?;
    Ok(Theme {
        linear,
        dark,
        high_contrast,
        rules,
    })
}

fn tokens(table: Table, prefix: &str, base: Option<&Tokens>) -> Result<Tokens, ThemeError> {
    let mut result = Tokens::default();
    for (group, values) in table {
        let path = format!("{prefix}.{group}");
        match group.as_str() {
            "colors" => {
                result.colors = token_set(values, &path, base.map(|tokens| &tokens.colors), color)?;
            }
            "spacing" => {
                result.spacing =
                    token_set(values, &path, base.map(|tokens| &tokens.spacing), length)?;
            }
            "radii" => {
                result.radii = token_set(values, &path, base.map(|tokens| &tokens.radii), length)?;
            }
            "font_sizes" => {
                result.font_sizes = token_set(
                    values,
                    &path,
                    base.map(|tokens| &tokens.font_sizes),
                    font_size,
                )?;
            }
            _ => return Err(ThemeError::new(path, "unknown token category")),
        }
    }
    Ok(result)
}

fn token_set<T>(
    table: Toml,
    prefix: &str,
    base: Option<&BTreeMap<String, T>>,
    parse: impl Fn(Toml, &str) -> Result<T, ThemeError>,
) -> Result<BTreeMap<String, T>, ThemeError> {
    into_table(table, prefix)?
        .into_iter()
        .map(|(name, value)| {
            let key = format!("{prefix}.{name}");
            if !valid_name(&name) {
                return Err(ThemeError::new(key, "invalid token name"));
            }
            if base.is_some_and(|tokens| !tokens.contains_key(&name)) {
                return Err(ThemeError::new(
                    key,
                    "palette or contrast override requires a base token of the same type",
                ));
            }
            Ok((name, parse(value, &key)?))
        })
        .collect()
}

fn widget_rules(table: Table, prefix: &str, tokens: &Tokens) -> Result<WidgetRules, ThemeError> {
    let mut rules = WidgetRules::default();
    compile_selector(table, prefix, tokens, StateSelector::default(), &mut rules)?;
    rules
        .declarations
        .sort_unstable_by_key(|(selector, _)| selector.precedence());
    Ok(rules)
}

fn compile_selector(
    table: Table,
    path: &str,
    tokens: &Tokens,
    selector: StateSelector,
    rules: &mut WidgetRules,
) -> Result<(), ThemeError> {
    let mut properties = Table::new();
    for (name, value) in table {
        let Some(variant) = state_variant(&name) else {
            properties.insert(name, value);
            continue;
        };
        let key = format!("{path}.{name}");
        if selector.includes(variant) {
            return Err(ThemeError::new(key, "repeated state in theme selector"));
        }
        compile_selector(
            into_table(value, &key)?,
            &key,
            tokens,
            selector.with(variant),
            rules,
        )?;
    }
    if !properties.is_empty() {
        if rules
            .declarations
            .iter()
            .any(|(other, _)| *other == selector)
        {
            return Err(ThemeError::new(path, "duplicate theme selector"));
        }
        rules
            .declarations
            .push((selector, rule(properties, path, tokens)?));
        rules.dependencies.0 |= selector.0;
    }
    Ok(())
}

fn state_variant(name: &str) -> Option<StateVariant> {
    match name {
        "hovered" => Some(StateVariant::Hovered),
        "focused" => Some(StateVariant::Focused),
        "pressed" => Some(StateVariant::Pressed),
        "disabled" => Some(StateVariant::Disabled),
        "checked" => Some(StateVariant::Checked),
        "selected" => Some(StateVariant::Selected),
        "invalid" => Some(StateVariant::Invalid),
        "focus_within" | "focus-within" => Some(StateVariant::FocusWithin),
        "group_hovered" | "group-hovered" => Some(StateVariant::GroupHovered),
        _ => None,
    }
}

fn rule(table: Table, prefix: &str, tokens: &Tokens) -> Result<Rule, ThemeError> {
    let mut rule = Rule::default();
    for (property, value) in table {
        let key = format!("{prefix}.{property}");
        match property.as_str() {
            "background" => {
                rule.background = Some(reference(value, &key, &tokens.colors, "color", color)?);
            }
            "transition" => rule.transition = Some(transition::parse(value, &key)?),
            "blur" => rule.blur = Some(blur_sigma(value, &key)?),
            "backdrop_blur" => rule.backdrop_blur = Some(blur_sigma(value, &key)?),
            "blend_mode" => rule.blend_mode = Some(blend_mode(value, &key)?),
            "cursor" => rule.cursor = Some(cursor(value, &key)?),
            "background_gradient" => {
                rule.background_gradient = Some(gradient::parse(value, &key, tokens)?);
            }
            "box_shadow" => rule.box_shadow = Some(box_shadow(value, &key, tokens)?),
            "border_color" => {
                rule.border_color = Some(reference(value, &key, &tokens.colors, "color", color)?);
            }
            "border_gradient" => {
                rule.border_gradient = Some(gradient::parse(value, &key, tokens)?);
            }
            "border_width" => rule.border_width = Some(border_widths(value, &key, tokens)?),
            "border_radii" => {
                rule.border_radii = Some(reference(value, &key, &tokens.radii, "radius", length)?);
            }
            "padding" => {
                rule.padding = Some(reference(value, &key, &tokens.spacing, "spacing", length)?);
            }
            "scale" => {
                rule.scale = Some(number(
                    value,
                    &key,
                    |scale| scale.is_finite() && scale >= 0.0,
                    "expected a finite nonnegative scale factor",
                )?);
            }
            "opacity" => {
                rule.opacity = Some(number(
                    value,
                    &key,
                    |opacity| (0.0..=1.0).contains(&opacity),
                    "expected an opacity between zero and one",
                )?);
            }
            "focus_ring" => rule.focus_ring = Some(focus_ring(value, &key, tokens)?),
            "text_size" => {
                rule.text_size = Some(reference(
                    value,
                    &key,
                    &tokens.font_sizes,
                    "font size",
                    font_size,
                )?);
            }
            "text_weight" => {
                rule.text_weight = Some(
                    value
                        .as_integer()
                        .and_then(|weight| u16::try_from(weight).ok())
                        .filter(|weight| (1..=1000).contains(weight))
                        .ok_or_else(|| {
                            ThemeError::new(&key, "expected an integer weight from 1 through 1000")
                        })?,
                );
            }
            "text_color" => {
                rule.text_color = Some(reference(value, &key, &tokens.colors, "color", color)?);
            }
            _ => return Err(ThemeError::new(key, "unknown theme rule property")),
        }
    }
    Ok(rule)
}

fn cursor(value: Toml, key: &str) -> Result<Option<PointerCursor>, ThemeError> {
    let cursor = match value.as_str() {
        Some("auto") => return Ok(None),
        Some("default") => PointerCursor::Default,
        Some("pointer" | "hand") => PointerCursor::Hand,
        Some("text") => PointerCursor::Text,
        Some("not-allowed") => PointerCursor::NotAllowed,
        Some("col-resize") => PointerCursor::ColResize,
        Some("row-resize") => PointerCursor::RowResize,
        Some("crosshair") => PointerCursor::Crosshair,
        Some("grab") => PointerCursor::Grab,
        Some("grabbing") => PointerCursor::Grabbing,
        _ => return Err(ThemeError::new(key, "expected a supported cursor name")),
    };
    Ok(Some(cursor))
}

fn blend_mode(value: Toml, key: &str) -> Result<BlendMode, ThemeError> {
    match value.as_str() {
        Some("normal") => Ok(BlendMode::Normal),
        Some("multiply") => Ok(BlendMode::Multiply),
        Some("screen") => Ok(BlendMode::Screen),
        Some("overlay") => Ok(BlendMode::Overlay),
        Some("darken") => Ok(BlendMode::Darken),
        Some("lighten") => Ok(BlendMode::Lighten),
        Some("plus-lighter") => Ok(BlendMode::PlusLighter),
        _ => Err(ThemeError::new(key, "expected a supported blend mode name")),
    }
}

fn border_widths(value: Toml, prefix: &str, tokens: &Tokens) -> Result<BorderWidths, ThemeError> {
    let spacing = |value, key: &str| reference(value, key, &tokens.spacing, "spacing", length);
    let Toml::Table(mut table) = value else {
        return spacing(value, prefix).map(BorderWidths::Uniform);
    };
    let mut edge = |name: &str| {
        table.remove(name).map_or(Ok(Value::Literal(0.0)), |value| {
            spacing(value, &format!("{prefix}.{name}"))
        })
    };
    let edges = Edges {
        left: edge("left")?,
        right: edge("right")?,
        top: edge("top")?,
        bottom: edge("bottom")?,
    };
    no_unknown_keys(table, prefix)?;
    Ok(BorderWidths::Individual(Box::new(edges)))
}

fn focus_ring(value: Toml, prefix: &str, tokens: &Tokens) -> Result<RingRule, ThemeError> {
    let mut table = into_table(value, prefix)?;
    let color_key = format!("{prefix}.color");
    let width_key = format!("{prefix}.width");
    let ring = RingRule {
        color: reference(
            required(&mut table, "color", &color_key)?,
            &color_key,
            &tokens.colors,
            "color",
            color,
        )?,
        width: reference(
            required(&mut table, "width", &width_key)?,
            &width_key,
            &tokens.spacing,
            "spacing",
            length,
        )?,
        offset: optional_length(&mut table, prefix, "offset", signed_length)?,
    };
    no_unknown_keys(table, prefix)?;
    Ok(ring)
}

fn box_shadow(value: Toml, prefix: &str, tokens: &Tokens) -> Result<Vec<ShadowRule>, ThemeError> {
    match value {
        Toml::String(text) if text == "none" => Ok(Vec::new()),
        Toml::Array(layers) => layers
            .into_iter()
            .enumerate()
            .map(|(index, layer)| shadow_layer(layer, &format!("{prefix}[{index}]"), tokens))
            .collect(),
        value => Ok(vec![shadow_layer(value, prefix, tokens)?]),
    }
}

fn shadow_layer(value: Toml, prefix: &str, tokens: &Tokens) -> Result<ShadowRule, ThemeError> {
    let mut table = into_table(value, prefix)?;
    let key = format!("{prefix}.color");
    let shadow = ShadowRule {
        color: reference(
            required(&mut table, "color", &key)?,
            &key,
            &tokens.colors,
            "color",
            color,
        )?,
        offset_x: optional_length(&mut table, prefix, "offset_x", signed_length)?,
        offset_y: optional_length(&mut table, prefix, "offset_y", signed_length)?,
        blur: optional_length(&mut table, prefix, "blur", length)?,
        spread: optional_length(&mut table, prefix, "spread", signed_length)?,
        inset: table.remove("inset").map_or(Ok(false), |value| {
            value
                .as_bool()
                .ok_or_else(|| ThemeError::new(format!("{prefix}.inset"), "expected a boolean"))
        })?,
    };
    no_unknown_keys(table, prefix)?;
    Ok(shadow)
}

fn optional_length(
    table: &mut Table,
    prefix: &str,
    property: &str,
    parse: fn(Toml, &str) -> Result<f64, ThemeError>,
) -> Result<f64, ThemeError> {
    table.remove(property).map_or(Ok(0.0), |value| {
        parse(value, &format!("{prefix}.{property}"))
    })
}

fn signed_length(value: Toml, key: &str) -> Result<f64, ThemeError> {
    number(
        value,
        key,
        |v| valid_number(v.abs()),
        "expected a finite signed logical length",
    )
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn reference<T: Copy>(
    value: Toml,
    key: &str,
    tokens: &BTreeMap<String, T>,
    kind: &str,
    parse: impl FnOnce(Toml, &str) -> Result<T, ThemeError>,
) -> Result<Value<T>, ThemeError> {
    if let Some(name) = value.as_str().and_then(|text| text.strip_prefix('@')) {
        let base = tokens
            .get(name)
            .copied()
            .ok_or_else(|| ThemeError::new(key, format!("unknown {kind} token @{name}")))?;
        return Ok(Value::Token {
            name: name.to_owned(),
            base,
        });
    }
    parse(value, key).map(Value::Literal)
}

fn color(value: Toml, key: &str) -> Result<Color, ThemeError> {
    let invalid = || ThemeError::new(key, "expected a #RRGGBB or #RRGGBBAA color");
    let hex = value
        .as_str()
        .and_then(|text| text.strip_prefix('#'))
        .ok_or_else(invalid)?;
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let encoded = u32::from_str_radix(hex, 16).map_err(|_| invalid())?;
    let [red, green, blue, alpha] = if hex.len() == 6 {
        (encoded << 8 | 255).to_be_bytes()
    } else {
        encoded.to_be_bytes()
    };
    Ok(Color::from_rgba8(red, green, blue, alpha))
}

fn number(
    value: Toml,
    key: &str,
    valid: fn(f64) -> bool,
    description: &str,
) -> Result<f64, ThemeError> {
    let number = match value {
        Toml::Integer(value) => Some(value as f64),
        Toml::Float(value) => Some(value),
        _ => None,
    };
    number
        .filter(|value| valid(*value))
        .ok_or_else(|| ThemeError::new(key, description))
}

fn blur_sigma(value: Toml, key: &str) -> Result<f64, ThemeError> {
    number(
        value,
        key,
        |v| v.is_finite() && v >= 0.0,
        "expected a finite nonnegative Gaussian standard deviation in logical points",
    )
}

fn length(value: Toml, key: &str) -> Result<f64, ThemeError> {
    number(
        value,
        key,
        valid_number,
        "expected a finite nonnegative logical length",
    )
}

fn font_size(value: Toml, key: &str) -> Result<f64, ThemeError> {
    number(
        value,
        key,
        valid_font_size,
        "expected a positive logical font size up to 1024",
    )
}

fn into_table(value: Toml, key: &str) -> Result<Table, ThemeError> {
    match value {
        Toml::Table(table) => Ok(table),
        _ => Err(ThemeError::new(key, "expected a table")),
    }
}

fn take_table(table: &mut Table, property: &str, key: &str) -> Result<Table, ThemeError> {
    table
        .remove(property)
        .map_or_else(|| Ok(Table::new()), |value| into_table(value, key))
}

fn required(table: &mut Table, property: &str, key: &str) -> Result<Toml, ThemeError> {
    table
        .remove(property)
        .ok_or_else(|| ThemeError::new(key, "required property is missing"))
}

fn no_unknown_keys(table: Table, prefix: &str) -> Result<(), ThemeError> {
    if let Some((key, _)) = table.into_iter().next() {
        let key = if prefix.is_empty() {
            key
        } else {
            format!("{prefix}.{key}")
        };
        return Err(ThemeError::new(key, "unknown theme key"));
    }
    Ok(())
}
