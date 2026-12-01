use anyhow::{Result, bail};
use serde_json::{Map, Value};

pub fn validate(schema: &Value, value: &Value) -> Result<()> {
    let validator = jsonschema::validator_for(schema).map_err(|_| {
        anyhow::anyhow!("Unsupported or invalid schema (external references are disabled)")
    })?;
    let errors: Vec<_> = validator
        .iter_errors(value)
        .map(|e| format!("{}: invalid value", e.instance_path))
        .take(8)
        .collect();
    if !errors.is_empty() {
        bail!(errors.join("; "));
    }
    Ok(())
}
#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub schema: Value,
    pub required: bool,
    pub value: String,
}
pub fn fields(schema: &Value, defaults: &Value) -> Vec<Field> {
    schema["properties"]
        .as_object()
        .map(|properties| {
            properties
                .iter()
                .map(|(name, s)| {
                    let value = defaults
                        .get(name)
                        .or_else(|| s.get("default"))
                        .map(|v| {
                            if s["type"] == "string" {
                                v.as_str().unwrap_or_default().into()
                            } else {
                                v.to_string()
                            }
                        })
                        .unwrap_or_default();
                    Field {
                        name: name.clone(),
                        schema: s.clone(),
                        required: schema["required"]
                            .as_array()
                            .is_some_and(|v| v.iter().any(|n| n == name)),
                        value,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}
pub fn arguments(fields: &[Field]) -> Result<Value> {
    let mut object = Map::new();
    for f in fields {
        if f.value.is_empty() && !f.required {
            continue;
        }
        let value = if f.schema["type"] == "string" {
            Value::String(f.value.clone())
        } else {
            serde_json::from_str(&f.value)
                .map_err(|_| anyhow::anyhow!("{} needs a JSON value", f.name))?
        };
        object.insert(f.name.clone(), value);
    }
    Ok(Value::Object(object))
}
