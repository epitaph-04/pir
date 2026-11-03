use crate::ast::*;
use crate::error::{PirError, Result};
use serde_json::Value;

/// Validate input JSON against a policy's schema.
/// Returns Ok(()) if valid, Err with violations otherwise.
pub fn validate_schema(schema: &Schema, input: &Value) -> Result<()> {
    let mut errors = Vec::new();
    validate_object(&schema.input, input, "input", &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(PirError::SchemaViolation(errors.join("; ")))
    }
}

fn validate_object(schema: &SchemaObject, value: &Value, path: &str, errors: &mut Vec<String>) {
    let obj = match value.as_object() {
        Some(o) => o,
        None => {
            errors.push(format!("{path}: expected object, got {}", type_name(value)));
            return;
        }
    };

    for field in &schema.fields {
        let field_path = format!("{path}.{}", field.name);
        match obj.get(&field.name) {
            Some(v) => validate_type(&field.typ, v, &field_path, &field.fields, &field.items, errors),
            None => {
                if field.required {
                    errors.push(format!("{field_path}: required field missing"));
                }
            }
        }
    }
}

fn validate_type(
    typ: &SchemaType,
    value: &Value,
    path: &str,
    nested_fields: &Option<Vec<SchemaField>>,
    items_type: &Option<Box<SchemaType>>,
    errors: &mut Vec<String>,
) {
    match typ {
        SchemaType::Any => {} // anything is fine
        SchemaType::Bool => {
            if !value.is_boolean() {
                errors.push(format!("{path}: expected bool, got {}", type_name(value)));
            }
        }
        SchemaType::Int => {
            if !value.is_number() {
                errors.push(format!("{path}: expected int, got {}", type_name(value)));
            }
        }
        SchemaType::Float => {
            if !value.is_number() {
                errors.push(format!("{path}: expected float, got {}", type_name(value)));
            }
        }
        SchemaType::String => {
            if !value.is_string() {
                errors.push(format!("{path}: expected string, got {}", type_name(value)));
            }
        }
        SchemaType::Array => {
            match value.as_array() {
                Some(arr) => {
                    if let Some(item_type) = items_type {
                        for (i, item) in arr.iter().enumerate() {
                            validate_type(item_type, item, &format!("{path}[{i}]"), &None, &None, errors);
                        }
                    }
                }
                None => errors.push(format!("{path}: expected array, got {}", type_name(value))),
            }
        }
        SchemaType::Object => {
            if let Some(fields) = nested_fields {
                let nested_schema = SchemaObject { fields: fields.clone() };
                validate_object(&nested_schema, value, path, errors);
            } else if !value.is_object() {
                errors.push(format!("{path}: expected object, got {}", type_name(value)));
            }
        }
    }
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse_schema(j: Value) -> Schema {
        serde_json::from_value(j).unwrap()
    }

    #[test]
    fn valid_input() {
        let s = parse_schema(json!({
            "input": {
                "fields": [
                    {"name": "role", "type": "string", "required": true},
                    {"name": "age", "type": "int", "required": true}
                ]
            }
        }));
        let input = json!({"role": "admin", "age": 25});
        assert!(validate_schema(&s, &input).is_ok());
    }

    #[test]
    fn missing_required_field() {
        let s = parse_schema(json!({
            "input": {
                "fields": [
                    {"name": "role", "type": "string", "required": true},
                    {"name": "token", "type": "string", "required": true}
                ]
            }
        }));
        let input = json!({"role": "admin"});
        let err = validate_schema(&s, &input).unwrap_err();
        assert!(err.to_string().contains("token"));
    }

    #[test]
    fn type_mismatch() {
        let s = parse_schema(json!({
            "input": {
                "fields": [
                    {"name": "age", "type": "int", "required": true}
                ]
            }
        }));
        let input = json!({"age": "twenty"});
        let err = validate_schema(&s, &input).unwrap_err();
        assert!(err.to_string().contains("expected int"));
    }

    #[test]
    fn nested_object_validation() {
        let s = parse_schema(json!({
            "input": {
                "fields": [
                    {"name": "user", "type": "object", "required": true, "fields": [
                        {"name": "name", "type": "string", "required": true},
                        {"name": "active", "type": "bool", "required": true}
                    ]}
                ]
            }
        }));

        let good = json!({"user": {"name": "Alice", "active": true}});
        assert!(validate_schema(&s, &good).is_ok());

        let bad = json!({"user": {"name": "Alice", "active": "yes"}});
        assert!(validate_schema(&s, &bad).is_err());
    }

    #[test]
    fn array_with_item_type() {
        let s = parse_schema(json!({
            "input": {
                "fields": [
                    {"name": "scores", "type": "array", "items": "int"}
                ]
            }
        }));

        let good = json!({"scores": [1, 2, 3]});
        assert!(validate_schema(&s, &good).is_ok());

        let bad = json!({"scores": [1, "two", 3]});
        assert!(validate_schema(&s, &bad).is_err());
    }

    #[test]
    fn optional_field_absent_is_ok() {
        let s = parse_schema(json!({
            "input": {
                "fields": [
                    {"name": "role", "type": "string", "required": true},
                    {"name": "nickname", "type": "string", "required": false}
                ]
            }
        }));
        let input = json!({"role": "admin"});
        assert!(validate_schema(&s, &input).is_ok());
    }
}
