use crate::error::TiledError;
use crate::json::Value;

/// A custom property value set in the Tiled editor.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    /// Strings, plus colors, files and anything else stored as text.
    String(String),
}

/// Custom properties of a map, layer, tile or object, in file order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Properties(Vec<(String, PropertyValue)>);

impl Properties {
    pub fn get(&self, name: &str) -> Option<&PropertyValue> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    pub fn get_str(&self, name: &str) -> Option<&str> {
        match self.get(name)? {
            PropertyValue::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn get_bool(&self, name: &str) -> Option<bool> {
        match self.get(name)? {
            PropertyValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Ints and floats both read as `f64`.
    pub fn get_f64(&self, name: &str) -> Option<f64> {
        match self.get(name)? {
            PropertyValue::Int(i) => Some(*i as f64),
            PropertyValue::Float(f) => Some(*f),
            _ => None,
        }
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &PropertyValue)> {
        self.0.iter().map(|(n, v)| (n.as_str(), v))
    }

    /// Reads the `properties` field of `owner`. Missing means none. Accepts
    /// the current format (an array of `{name, type, value}`) and the old one
    /// (a plain object of name to value).
    pub(crate) fn from_json(owner: &Value) -> Result<Self, TiledError> {
        let Some(raw) = owner.get("properties") else {
            return Ok(Self::default());
        };
        let mut out = Vec::new();
        match raw {
            Value::Array(items) => {
                for item in items {
                    let name = item
                        .get("name")
                        .and_then(Value::as_str)
                        .ok_or_else(|| TiledError::Invalid("property without a name".into()))?;
                    let value = item
                        .get("value")
                        .ok_or_else(|| TiledError::Invalid(format!("property '{name}' has no value")))?;
                    let kind = item.get("type").and_then(Value::as_str).unwrap_or("string");
                    out.push((name.to_string(), typed(name, kind, value)?));
                }
            }
            Value::Object(pairs) => {
                for (name, value) in pairs {
                    out.push((name.clone(), guess(name, value)?));
                }
            }
            _ => return Err(TiledError::Invalid("'properties' must be an array or object".into())),
        }
        Ok(Self(out))
    }
}

fn bad(name: &str, want: &str) -> TiledError {
    TiledError::Invalid(format!("property '{name}' should be {want}"))
}

fn typed(name: &str, kind: &str, value: &Value) -> Result<PropertyValue, TiledError> {
    Ok(match kind {
        "bool" => PropertyValue::Bool(value.as_bool().ok_or_else(|| bad(name, "a bool"))?),
        "int" | "object" => {
            let n = value.as_f64().ok_or_else(|| bad(name, "an int"))?;
            if n.fract() != 0.0 || n.abs() > 9.0e15 {
                return Err(bad(name, "a whole number"));
            }
            PropertyValue::Int(n as i64)
        }
        "float" => PropertyValue::Float(value.as_f64().ok_or_else(|| bad(name, "a float"))?),
        // string, color, file, class and unknown types all read as text.
        _ => PropertyValue::String(value.as_str().ok_or_else(|| bad(name, "text"))?.to_string()),
    })
}

fn guess(name: &str, value: &Value) -> Result<PropertyValue, TiledError> {
    Ok(match value {
        Value::Bool(b) => PropertyValue::Bool(*b),
        Value::Number(n) if n.fract() == 0.0 && n.abs() <= 9.0e15 => PropertyValue::Int(*n as i64),
        Value::Number(n) => PropertyValue::Float(*n),
        Value::String(s) => PropertyValue::String(s.clone()),
        _ => return Err(bad(name, "a bool, number or string")),
    })
}
