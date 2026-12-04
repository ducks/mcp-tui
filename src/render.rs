use crate::{
    profile::{FieldFormat, Renderer, View},
    security::clean,
};
use anyhow::{Context, Result};
use serde_json::Value;

pub fn raw(value: &Value) -> String {
    clean(&serde_json::to_string_pretty(value).unwrap_or_default())
}
pub fn source(result: &Value, view: &View) -> Result<Value> {
    if let Some(pointer) = &view.decode_json {
        let text = result
            .pointer(pointer)
            .and_then(Value::as_str)
            .context("Profile JSON text source missing")?;
        serde_json::from_str(text).context("Profile source is not valid JSON")
    } else {
        Ok(result.clone())
    }
}
pub fn extract(result: &Value, view: &View) -> Result<Value> {
    let source = source(result, view)?;
    source
        .pointer(&view.extract)
        .or_else(|| {
            view.extract_fallback
                .as_ref()
                .and_then(|p| source.pointer(p))
        })
        .cloned()
        .context("Profile extraction does not match the response; use raw view")
}
pub fn records(result: &Value, view: &View) -> Result<Vec<Value>> {
    let value = extract(result, view)?;
    let mut rows = value
        .as_array()
        .context("Profile expects an array")?
        .clone();
    if let Some(pointer) = &view.sort {
        rows.sort_by_key(|r| r.pointer(pointer).map(Value::to_string).unwrap_or_default());
    }
    Ok(rows)
}
pub fn cell(value: Option<&Value>) -> String {
    clean(&match value {
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
        None => "—".into(),
    })
}
pub fn display(result: &Value, view: Option<&View>) -> String {
    if result["isError"] == true {
        return raw(result);
    }
    if let Some(v) = view {
        if matches!(v.renderer, Renderer::Raw) {
            return raw(result);
        }
        let value = match extract(result, v) {
            Ok(value) => value,
            Err(e) => return format!("{}\n\n{}", clean(&e.to_string()), raw(result)),
        };
        return match v.renderer {
            Renderer::Text => cell(Some(&value)),
            Renderer::Markdown => markdown(&cell(Some(&value))),
            Renderer::List | Renderer::Table => match records(result, v) {
                Ok(rows) => rows
                    .iter()
                    .map(|row| {
                        if v.columns.is_empty() {
                            cell(Some(row))
                        } else {
                            v.columns
                                .iter()
                                .map(|c| cell(row.pointer(&c.pointer)))
                                .collect::<Vec<_>>()
                                .join(" | ")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
                Err(e) => clean(&e.to_string()),
            },
            Renderer::Detail if !v.columns.is_empty() || !v.sections.is_empty() => {
                let mut parts: Vec<String> = v
                    .columns
                    .iter()
                    .map(|c| {
                        format!(
                            "{}\n{}",
                            clean(&c.title),
                            formatted(value.pointer(&c.pointer), &c.format)
                        )
                    })
                    .collect();
                for section in &v.sections {
                    let body = if section.fields.is_empty() {
                        formatted(value.pointer(&section.pointer), &section.format)
                    } else if let Some(items) =
                        value.pointer(&section.pointer).and_then(Value::as_array)
                    {
                        if items.is_empty() {
                            "No items".into()
                        } else {
                            items
                                .iter()
                                .enumerate()
                                .map(|(i, item)| {
                                    format!(
                                        "{}. {}",
                                        i + 1,
                                        section
                                            .fields
                                            .iter()
                                            .map(|field| format!(
                                                "{}: {}",
                                                clean(&field.title),
                                                formatted(
                                                    item.pointer(&field.pointer),
                                                    &field.format
                                                )
                                            ))
                                            .collect::<Vec<_>>()
                                            .join("\n")
                                    )
                                })
                                .collect::<Vec<_>>()
                                .join("\n\n")
                        }
                    } else {
                        "Section expects a list; use raw view".into()
                    };
                    parts.push(format!("{}\n{}", clean(&section.title), body));
                }
                parts.join("\n\n")
            }
            _ => raw(&value),
        };
    }
    let mut output = Vec::new();
    if let Some(content) = result["content"].as_array() {
        for c in content {
            match c["type"].as_str() {
                Some("text") => output.push(cell(c.get("text"))),
                Some("image" | "audio") => output.push(format!(
                    "Attachment: {} ({}) — encoded data available in raw view",
                    cell(c.get("type")),
                    cell(c.get("mimeType"))
                )),
                Some("resource_link") => output.push(format!(
                    "Resource: {} — {}",
                    cell(c.get("name")),
                    cell(c.get("uri"))
                )),
                Some("resource") => output.push(raw(&c["resource"])),
                _ => output.push(raw(c)),
            }
        }
    }
    if let Some(data) = result.get("structuredContent") {
        output.push(raw(data));
    }
    if output.is_empty() {
        raw(result)
    } else {
        output.join("\n\n")
    }
}

pub fn formatted(value: Option<&Value>, format: &FieldFormat) -> String {
    let text = cell(value);
    match format {
        FieldFormat::Text => text,
        FieldFormat::Markdown => markdown(&text),
    }
}
/// Render Markdown as safe, readable terminal text. URLs remain inert and visible.
pub fn markdown(text: &str) -> String {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd};
    let safe = clean(text);
    let mut out = String::new();
    let mut links = Vec::new();
    for event in Parser::new(&safe) {
        match event {
            Event::Text(t) | Event::Code(t) => out.push_str(&t),
            Event::SoftBreak | Event::HardBreak => out.push('\n'),
            Event::Rule => out.push_str("\n────────────────\n"),
            Event::Start(Tag::Item) => out.push_str("• "),
            Event::Start(Tag::BlockQuote(_)) => out.push_str("> "),
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                links.push(dest_url.to_string())
            }
            Event::End(TagEnd::Link | TagEnd::Image) => {
                if let Some(url) = links.pop() {
                    out.push_str(&format!(" ({url})"));
                }
            }
            Event::End(
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::CodeBlock | TagEnd::List(_),
            ) => out.push_str("\n\n"),
            Event::End(TagEnd::Item) => out.push('\n'),
            // HTML is displayed literally as inert text; never execute it or fetch images.
            Event::Html(t) | Event::InlineHtml(t) => out.push_str(&t),
            _ => {}
        }
    }
    clean(out.trim())
}

/// Map displayed rows back to original records so actions bind the right record.
pub fn record_indices(result: &Value, view: &View, query: &str) -> Result<Vec<usize>> {
    let query = query.to_lowercase();
    Ok(records(result, view)?
        .iter()
        .enumerate()
        .filter(|(_, row)| {
            let text = if view.columns.is_empty() {
                cell(Some(row))
            } else {
                view.columns
                    .iter()
                    .map(|c| cell(row.pointer(&c.pointer)))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            text.to_lowercase().contains(&query)
        })
        .map(|(i, _)| i)
        .collect())
}
