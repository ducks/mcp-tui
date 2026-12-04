//! Pure argument transformations; execution always goes through user policy.
use crate::{
    profile::{Pagination, View},
    render,
};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

pub fn initial(view: &View, mut args: Value) -> Value {
    if let Some(object) = args.as_object_mut() {
        match &view.pagination {
            Some(Pagination::Offset {
                argument,
                limit_argument,
                page_size,
            }) => {
                object.entry(argument.clone()).or_insert(json!(0));
                object
                    .entry(limit_argument.clone())
                    .or_insert(json!(page_size));
            }
            Some(Pagination::Limit { argument, step, .. }) => {
                object.entry(argument.clone()).or_insert(json!(step));
            }
            _ => {}
        }
    }
    args
}
pub fn query(view: &View, args: &Value, text: &str) -> Result<Value> {
    let search = view
        .search
        .as_ref()
        .context("This view has no server search mapping")?;
    let mut args = args.clone();
    let object = args
        .as_object_mut()
        .context("Arguments must be an object")?;
    if text.is_empty() {
        object.remove(&search.argument);
    } else {
        object.insert(search.argument.clone(), json!(text));
    }
    match &view.pagination {
        Some(Pagination::Offset { argument, .. }) => {
            object.insert(argument.clone(), json!(0));
        }
        Some(Pagination::Cursor { argument, .. }) => {
            object.remove(argument);
        }
        Some(Pagination::Limit { argument, step, .. }) => {
            object.insert(argument.clone(), json!(step));
        }
        None => {}
    }
    Ok(args)
}
pub fn next(view: &View, args: &Value, result: &Value) -> Result<Value> {
    if result["isError"] == true {
        bail!("Cannot paginate an error response");
    }
    let mut args = args.clone();
    let object = args
        .as_object_mut()
        .context("Arguments must be an object")?;
    match view
        .pagination
        .as_ref()
        .context("This view has no pagination mapping")?
    {
        Pagination::Offset {
            argument,
            limit_argument,
            page_size,
        } => {
            let rows = render::records(result, view)?;
            let size = object
                .get(limit_argument)
                .and_then(Value::as_u64)
                .unwrap_or(*page_size);
            if size == 0 || rows.len() < usize::try_from(size).unwrap_or(usize::MAX) {
                bail!("No next page");
            }
            let offset = object.get(argument).and_then(Value::as_u64).unwrap_or(0);
            object.insert(
                argument.clone(),
                json!(offset.checked_add(size).context("Offset overflow")?),
            );
        }
        Pagination::Cursor {
            argument,
            next_cursor,
        } => {
            let source = render::source(result, view)?;
            let cursor = source
                .pointer(next_cursor)
                .filter(|v| !v.is_null() && v.as_str() != Some(""))
                .context("No next page")?;
            if !cursor.is_string() && !cursor.is_number() {
                bail!("Cursor must be a string or number");
            }
            if object.get(argument) == Some(cursor) {
                bail!("Server repeated the current cursor");
            }
            object.insert(argument.clone(), cursor.clone());
        }
        Pagination::Limit {
            argument,
            step,
            max,
        } => {
            let limit = object
                .get(argument)
                .and_then(Value::as_u64)
                .unwrap_or(*step);
            if limit >= *max {
                bail!("Configured result limit reached");
            }
            object.insert(
                argument.clone(),
                json!(limit.saturating_add(*step).min(*max)),
            );
        }
    }
    Ok(args)
}
