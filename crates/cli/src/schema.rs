use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Text,
    Flag,
    Pairs,
    Json,
}

#[derive(Debug)]
pub struct Property {
    pub name: String,
    pub shape: Shape,
    pub required: bool,
    pub secret: bool,
}

pub fn properties(schema: &Value) -> Vec<Property> {
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map_or_default(|names| names.iter().filter_map(Value::as_str).collect());
    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    props
        .iter()
        .map(|(name, prop)| {
            let prop = resolve(schema, prop);
            let values = prop.get("additionalProperties").map(|v| resolve(schema, v));
            let shape = match prop.get("type").and_then(Value::as_str) {
                Some("string") => Shape::Text,
                Some("boolean") => Shape::Flag,
                Some("object") if values.is_some_and(|v| v.get("type") == Some(&"string".into())) => {
                    Shape::Pairs
                }
                _ => Shape::Json,
            };
            Property {
                name: name.clone(),
                shape,
                required: required.contains(&name.as_str()),
                secret: write_only(prop) || values.is_some_and(write_only),
            }
        })
        .collect()
}

fn write_only(schema: &Value) -> bool {
    schema.get("writeOnly") == Some(&Value::Bool(true))
}

fn resolve<'a>(root: &'a Value, schema: &'a Value) -> &'a Value {
    schema
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| r.strip_prefix("#/$defs/"))
        .and_then(|name| root.get("$defs")?.get(name))
        .unwrap_or(schema)
}

pub fn object(entries: impl IntoIterator<Item = (String, Value)>) -> Value {
    Value::Object(entries.into_iter().collect::<Map<_, _>>())
}

#[cfg(test)]
mod tests {
    use super::{Shape, properties};

    #[test]
    fn item_create_takes_fields_from_stdin() {
        let spec = vault_core::registry::op("item.create").map(|op| (op.input_schema)().to_value());
        let props = spec.as_ref().map_or_default(properties);
        let shape = |name: &str| {
            props
                .iter()
                .find(|p| p.name == name)
                .map(|p| (p.shape, p.required, p.secret))
        };
        assert_eq!(shape("type"), Some((Shape::Text, true, false)));
        assert_eq!(shape("fields"), Some((Shape::Pairs, false, true)));
    }
}
