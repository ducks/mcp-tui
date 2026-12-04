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
    pub present: bool,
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
                        present: defaults.get(name).or_else(|| s.get("default")).is_some(),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}
impl Field {
    pub fn current(&self) -> Result<Option<Value>> {
        if !self.present {
            return Ok(None);
        }
        if self.schema["type"] == "string" {
            Ok(Some(Value::String(self.value.clone())))
        } else {
            Ok(Some(serde_json::from_str(&self.value).map_err(|_| {
                anyhow::anyhow!("{} needs a JSON value", self.name)
            })?))
        }
    }
    pub fn set(&mut self, value: Value) {
        self.value = if self.schema["type"] == "string" {
            value.as_str().unwrap_or_default().into()
        } else {
            value.to_string()
        };
        self.present = true;
    }
    pub fn unset(&mut self) {
        self.value.clear();
        self.present = false;
    }
    pub fn choices(&self) -> Option<Vec<Value>> {
        self.schema["enum"]
            .as_array()
            .filter(|a| !a.is_empty())
            .cloned()
    }
    pub fn toggle(&mut self) -> bool {
        if self.schema["type"] != "boolean" {
            return false;
        }
        let current = self
            .current()
            .ok()
            .flatten()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        self.set(Value::Bool(!current));
        true
    }
}
pub fn arguments(fields: &[Field]) -> Result<Value> {
    let mut object = Map::new();
    for field in fields {
        match field.current()? {
            Some(value) => {
                object.insert(field.name.clone(), value);
            }
            None if field.required => bail!("{} is required", field.name),
            None => {}
        }
    }
    Ok(Value::Object(object))
}

/// Only explicit, uncomplicated containers get a visual editor. Full-schema
/// validation still runs before a call, and raw JSON remains available.
pub fn container_fields(
    schema: &Value,
    value: Option<&Value>,
) -> Option<(Vec<Field>, Value, Option<Value>)> {
    if [
        "$ref",
        "oneOf",
        "anyOf",
        "allOf",
        "enum",
        "const",
        "prefixItems",
    ]
    .iter()
    .any(|key| schema.get(*key).is_some())
    {
        return None;
    }
    if schema["type"] == "object" && schema["properties"].is_object() {
        let value = value.cloned().unwrap_or_else(|| Value::Object(Map::new()));
        return value
            .is_object()
            .then(|| (fields(schema, &value), value, None));
    }
    if schema["type"] == "array" && schema["items"].is_object() {
        let value = value.cloned().unwrap_or_else(|| Value::Array(vec![]));
        let values = value.as_array()?;
        let item = schema["items"].clone();
        let fields = values
            .iter()
            .enumerate()
            .map(|(i, value)| {
                let mut field = array_field(i, &item);
                field.set(value.clone());
                field
            })
            .collect();
        return Some((fields, value, Some(item)));
    }
    None
}
pub fn array_field(index: usize, schema: &Value) -> Field {
    let mut field = Field {
        name: index.to_string(),
        schema: schema.clone(),
        required: true,
        value: String::new(),
        present: false,
    };
    if let Some(default) = schema.get("default") {
        field.set(default.clone());
    }
    field
}
