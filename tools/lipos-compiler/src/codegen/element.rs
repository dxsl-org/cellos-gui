//! `.lps` elements and control flow → builder expressions.
//!
//! Every element maps to exactly one `ui::` builder call (see the parity table
//! in `tests/codegen_tests.rs`), so `.lps` output is what a person would write
//! with the Rust builder by hand.

use super::binding::{color_arg, f32_arg, literal_str, Kind};
use super::emit::{call, chain, desugar_prop_refs, error_widget, guarded, list, rust_str, stack};
use super::text::text_arg;
use super::{canvas, document, flex, Ctx};
use crate::ast::{Child, Element};
use crate::widget_properties::supported_properties;
use std::prelude::v1::*;

impl Ctx<'_> {
    /// One child of a component or element as a builder expression.
    pub(super) fn child(&self, child: &Child) -> String {
        match child {
            Child::Element(elem) => self.element(elem),
            Child::If { cond, body, .. } => {
                let then = stack("ui::column![", &self.children(body));
                format!(
                    "if {} {{\n{}\n}} else {{\n    ui::column![]\n}}",
                    desugar_prop_refs(cond),
                    super::emit::indent(&then)
                )
            }
            Child::For {
                var, iter, body, ..
            } => {
                // Built once, like `if`: the loop does not follow later changes.
                let item = self.single(body);
                let items = chain(
                    format!("({})", desugar_prop_refs(iter)),
                    &[
                        ".iter()".into(),
                        call(".map", &[format!("|{var}| {item}.into_node()")]),
                        ".collect()".into(),
                    ],
                );
                list("ui::column_of(", &[items], ")")
            }
        }
    }

    pub(super) fn children(&self, children: &[Child]) -> Vec<String> {
        children.iter().map(|c| self.child(c)).collect()
    }

    /// The single node a wrapper holds; several children are stacked.
    pub(super) fn single(&self, children: &[Child]) -> String {
        match children {
            [only] => self.child(only),
            many => stack("ui::column![", &self.children(many)),
        }
    }

    fn element(&self, elem: &Element) -> String {
        let mut errors = unknown_properties(elem);
        errors.extend(unknown_callbacks(elem));
        let expr = self.widget(elem, &mut errors);
        guarded(&errors, expr)
    }

    fn widget(&self, elem: &Element, errors: &mut Vec<String>) -> String {
        let get = |name: &str| elem.bindings.iter().find(|b| b.property == name);
        let mut calls: Vec<String> = Vec::new();
        let base = match elem.name.as_str() {
            "VerticalLayout" | "VBox" | "Column" | "HorizontalLayout" | "HBox" | "Row" => {
                let mac = if matches!(elem.name.as_str(), "VerticalLayout" | "VBox" | "Column") {
                    "ui::column!["
                } else {
                    "ui::row!["
                };
                // `.lps` `spacing` is the gap between the stacked children.
                for (prop, method) in [("padding", "padding"), ("spacing", "gap")] {
                    if let Some(b) = get(prop) {
                        calls.push(format!(".{method}({})", f32_arg(b)));
                    }
                }
                stack(mac, &self.children(&elem.children))
            }
            "Text" | "Label" => {
                if let Some(b) = get("color") {
                    calls.push(format!(".color({})", color_arg(b)));
                }
                match text_arg(self, get("text")) {
                    Ok(arg) => call("ui::text", &[arg]),
                    Err(e) => return error_widget(e),
                }
            }
            "Button" => {
                if let Some(handler) = self.click_handler(&elem.callbacks) {
                    calls.push(format!(".on_click({handler})"));
                }
                let label = match get("text") {
                    None => String::new(),
                    Some(b) => literal_str(b).unwrap_or_else(|| {
                        errors.push(format!(
                            "Button text must be a string literal at line {}",
                            b.span.line
                        ));
                        String::new()
                    }),
                };
                call("ui::button", &[rust_str(&label)])
            }
            "ProgressBar" | "Progress" => {
                if let Some(b) = get("color") {
                    calls.push(format!(".color({})", color_arg(b)));
                }
                self.value_widget("ui::progress", get("value"), Kind::F32, errors)
            }
            "Slider" => self.value_widget("ui::slider", get("value"), Kind::F32, errors),
            "CheckBox" | "Checkbox" => {
                self.value_widget("ui::checkbox", get("checked"), Kind::Bool, errors)
            }
            "TextInput" | "TextEdit" => {
                self.value_widget("ui::text_edit", get("text"), Kind::Str, errors)
            }
            "ListView" | "List" => {
                if let Some(b) = get("item_height") {
                    calls.push(format!(".item_height({})", f32_arg(b)));
                }
                self.value_widget("ui::list", get("items"), Kind::Items, errors)
            }
            "TouchArea" => call("ui::touch", &[self.single(&elem.children)]),
            "ScrollArea" | "ScrollView" => call("ui::scroll", &[self.single(&elem.children)]),
            "Card" => call("ui::card", &[self.single(&elem.children)]),
            "Divider" => "ui::divider()".to_string(),
            "Space" => {
                let size = |name| get(name).map_or("0.0".to_string(), f32_arg);
                call("ui::space", &[size("width"), size("height")])
            }
            // Pixels arrive at runtime; `.lps` only reserves the slot.
            "Image" => "ui::image(Signal::new(None), 0, 0)".to_string(),
            "FlexBox" | "HFlex" | "VFlex" => flex::flex(self, elem, &mut calls),
            "Canvas" => canvas::canvas(self, elem, &mut calls, errors),
            "RichText" => document::rich_text(self, elem, &mut calls, errors),
            "Markdown" => document::markdown(self, elem, &mut calls, errors),
            // Overlays are pushed from Rust (`EventCx::push_modal`, `build::dropdown`).
            "Dialog" | "DropDown" | "Dropdown" => {
                return error_widget(format!(
                    "{} at line {} is not available in .lps files; build it in Rust \
                     (lipos::build::dropdown, lipos::node_widgets::dialog)",
                    elem.name, elem.span.line
                ))
            }
            "LineChart" | "BarChart" => {
                return error_widget(format!(
                    "{} at line {} is not available in .lps files; build it in Rust \
                     (lipos::node_widgets)",
                    elem.name, elem.span.line
                ))
            }
            other => {
                return error_widget(format!(
                    "unknown widget '{other}' at line {}",
                    elem.span.line
                ))
            }
        };
        chain(base, &calls)
    }
}

/// A diagnostic for each binding the widget does not accept.
fn unknown_properties(elem: &Element) -> Vec<String> {
    let Some(supported) = supported_properties(&elem.name) else {
        return Vec::new();
    };
    elem.bindings
        .iter()
        .filter(|b| !supported.contains(&b.property.as_str()))
        .map(|b| {
            format!(
                "unknown property '{}' on widget '{}' at line {}",
                b.property, elem.name, b.span.line
            )
        })
        .collect()
}

/// A diagnostic for each callback no builder method receives: only
/// `Button { clicked => .. }` is wired.
fn unknown_callbacks(elem: &Element) -> Vec<String> {
    elem.callbacks
        .iter()
        .filter(|c| !(elem.name == "Button" && c.name == "clicked"))
        .map(|c| {
            format!(
                "callback '{}' on widget '{}' at line {} is not supported; only Button's \
                 'clicked' is",
                c.name, elem.name, c.span.line
            )
        })
        .collect()
}
