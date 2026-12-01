use crate::{
    profile::{Renderer, View},
    security::clean,
};
use anyhow::{Context, Result};
use serde_json::Value;

pub fn raw(value: &Value) -> String {
    clean(&serde_json::to_string_pretty(value).unwrap_or_default())
}
pub fn extract(result: &Value, view: &View) -> Result<Value> {
    let decoded;
    let source = if let Some(pointer) = &view.decode_json {
        let text = result
            .pointer(pointer)
            .and_then(Value::as_str)
            .context("Profile JSON text source missing")?;
        decoded =
            serde_json::from_str::<Value>(text).context("Profile source is not valid JSON")?;
        &decoded
    } else {
        result
    };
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
            Renderer::Text | Renderer::Markdown => cell(Some(&value)),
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
            Renderer::Detail if !v.columns.is_empty() => v
                .columns
                .iter()
                .map(|c| format!("{}\n{}", clean(&c.title), cell(value.pointer(&c.pointer))))
                .collect::<Vec<_>>()
                .join("\n\n"),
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
