#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

/// JSON Schema draft identifier embedded in every versioned command schema.
pub const JSON_SCHEMA_DRAFT_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";

/// Semantic schema version for command input/output contracts.
pub const COMMAND_SCHEMA_VERSION: &str = "1.0.0";

/// Semantic version for the command registry catalog contract.
pub const COMMAND_CATALOG_VERSION: &str = "1.0.0";

/// Single structured validation finding tied to a JSON Pointer path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub path: String,
    pub code: String,
    pub message: String,
}

/// Structured validation failure returned when command parameters violate their schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaValidationError {
    pub command_id: String,
    pub schema_version: String,
    pub issues: Vec<ValidationIssue>,
}

impl SchemaValidationError {
    #[must_use]
    pub fn summary(&self) -> String {
        if let Some(first) = self.issues.first() {
            if self.issues.len() == 1 {
                return format!(
                    "Parameter validation failed for '{}' (schema v{}): {} ({})",
                    self.command_id, self.schema_version, first.message, first.path
                );
            }
            return format!(
                "Parameter validation failed for '{}' (schema v{}) with {} issues; first: {} ({})",
                self.command_id,
                self.schema_version,
                self.issues.len(),
                first.message,
                first.path
            );
        }
        format!(
            "Parameter validation failed for '{}' (schema v{})",
            self.command_id, self.schema_version
        )
    }

    #[must_use]
    pub fn to_details_json(&self) -> Value {
        json!({
            "reason": "SCHEMA_VALIDATION_FAILED",
            "command_id": self.command_id,
            "schema_version": self.schema_version,
            "issues": self.issues,
        })
    }
}

/// Validates a JSON parameter payload against a command's JSON Schema 2020-12 definition.
pub fn validate_against_schema(
    command_id: &str,
    schema_version: &str,
    schema: &Value,
    instance: &Value,
) -> Result<(), SchemaValidationError> {
    let mut issues = Vec::new();
    validate_node(schema, instance, "", &mut issues);
    if issues.is_empty() {
        Ok(())
    } else {
        Err(SchemaValidationError {
            command_id: command_id.to_owned(),
            schema_version: schema_version.to_owned(),
            issues,
        })
    }
}

fn validate_node(schema: &Value, instance: &Value, path: &str, issues: &mut Vec<ValidationIssue>) {
    let Some(schema_obj) = schema.as_object() else {
        return;
    };

    if !check_type(schema_obj, instance, path, issues) {
        return;
    }

    if let Some(enum_values) = schema_obj.get("enum").and_then(Value::as_array)
        && !enum_values.iter().any(|allowed| allowed == instance)
    {
        issues.push(ValidationIssue {
            path: display_path(path),
            code: "invalid_enum".to_owned(),
            message: format!("Value {instance} is not one of the allowed enum variants"),
        });
    }

    match instance {
        Value::Object(map) => validate_object(schema_obj, map, path, issues),
        Value::Array(items) => validate_array(schema_obj, items, path, issues),
        Value::String(text) => validate_string(schema_obj, text, path, issues),
        Value::Number(num) => validate_number(schema_obj, num, path, issues),
        Value::Bool(_) | Value::Null => {}
    }
}

fn check_type(
    schema_obj: &Map<String, Value>,
    instance: &Value,
    path: &str,
    issues: &mut Vec<ValidationIssue>,
) -> bool {
    let Some(type_spec) = schema_obj.get("type") else {
        return true;
    };

    let matched = match type_spec {
        Value::String(expected) => value_matches_type(instance, expected),
        Value::Array(allowed) => allowed
            .iter()
            .filter_map(Value::as_str)
            .any(|expected| value_matches_type(instance, expected)),
        _ => true,
    };

    if !matched {
        issues.push(ValidationIssue {
            path: display_path(path),
            code: "type_mismatch".to_owned(),
            message: format!(
                "Expected type {type_spec}, got {}",
                json_type_name(instance)
            ),
        });
    }
    matched
}

fn value_matches_type(instance: &Value, expected: &str) -> bool {
    match expected {
        "object" => instance.is_object(),
        "array" => instance.is_array(),
        "string" => instance.is_string(),
        "boolean" => instance.is_boolean(),
        "null" => instance.is_null(),
        "integer" => instance.is_i64() || instance.is_u64(),
        "number" => instance.as_f64().is_some_and(f64::is_finite),
        _ => true,
    }
}

fn json_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn validate_object(
    schema_obj: &Map<String, Value>,
    instance: &Map<String, Value>,
    path: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    if let Some(required) = schema_obj.get("required").and_then(Value::as_array) {
        for req_key in required.iter().filter_map(Value::as_str) {
            if !instance.contains_key(req_key) {
                issues.push(ValidationIssue {
                    path: child_path(path, req_key),
                    code: "missing_required".to_owned(),
                    message: format!("Missing required parameter '{req_key}'"),
                });
            }
        }
    }

    let props = schema_obj.get("properties").and_then(Value::as_object);
    let disallow_additional = schema_obj
        .get("additionalProperties")
        .and_then(Value::as_bool)
        == Some(false);

    for (key, value) in instance {
        let key_path = child_path(path, key);
        if let Some(prop_schema) = props.and_then(|p| p.get(key)) {
            validate_node(prop_schema, value, &key_path, issues);
        } else if disallow_additional {
            issues.push(ValidationIssue {
                path: key_path,
                code: "unknown_property".to_owned(),
                message: format!("Unknown parameter '{key}' is not permitted by schema"),
            });
        }
    }
}

fn validate_array(
    schema_obj: &Map<String, Value>,
    items: &[Value],
    path: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    if let Some(min_items) = schema_obj.get("minItems").and_then(Value::as_u64)
        && (items.len() as u64) < min_items
    {
        issues.push(ValidationIssue {
            path: display_path(path),
            code: "invalid_length".to_owned(),
            message: format!("Expected at least {min_items} items, got {}", items.len()),
        });
    }

    if let Some(max_items) = schema_obj.get("maxItems").and_then(Value::as_u64)
        && (items.len() as u64) > max_items
    {
        issues.push(ValidationIssue {
            path: display_path(path),
            code: "invalid_length".to_owned(),
            message: format!("Expected at most {max_items} items, got {}", items.len()),
        });
    }

    if let Some(item_schema) = schema_obj.get("items") {
        for (idx, item) in items.iter().enumerate() {
            let item_path = format!("{path}/{idx}");
            validate_node(item_schema, item, &item_path, issues);
        }
    }
}

fn validate_string(
    schema_obj: &Map<String, Value>,
    text: &str,
    path: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    if let Some(min_len) = schema_obj.get("minLength").and_then(Value::as_u64)
        && (text.chars().count() as u64) < min_len
    {
        issues.push(ValidationIssue {
            path: display_path(path),
            code: "string_too_short".to_owned(),
            message: format!("Expected string length >= {min_len}"),
        });
    }

    if let Some(format) = schema_obj.get("format").and_then(Value::as_str)
        && format == "uuid"
        && Uuid::parse_str(text).is_err()
    {
        issues.push(ValidationIssue {
            path: display_path(path),
            code: "invalid_format".to_owned(),
            message: format!("Expected valid UUID string, got '{text}'"),
        });
    }
}

fn validate_number(
    schema_obj: &Map<String, Value>,
    num: &serde_json::Number,
    path: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    let Some(val) = num.as_f64() else {
        issues.push(ValidationIssue {
            path: display_path(path),
            code: "invalid_number".to_owned(),
            message: "Numeric value cannot be represented as a finite float".to_owned(),
        });
        return;
    };
    if !val.is_finite() {
        issues.push(ValidationIssue {
            path: display_path(path),
            code: "invalid_number".to_owned(),
            message: "Numeric value must be finite".to_owned(),
        });
        return;
    }

    if let Some(min) = schema_obj.get("minimum").and_then(Value::as_f64)
        && val < min
    {
        issues.push(ValidationIssue {
            path: display_path(path),
            code: "out_of_range".to_owned(),
            message: format!("Expected value >= {min}, got {val}"),
        });
    }

    if let Some(ex_min) = schema_obj.get("exclusiveMinimum").and_then(Value::as_f64)
        && val <= ex_min
    {
        issues.push(ValidationIssue {
            path: display_path(path),
            code: "out_of_range".to_owned(),
            message: format!("Expected value > {ex_min}, got {val}"),
        });
    }

    if let Some(max) = schema_obj.get("maximum").and_then(Value::as_f64)
        && val > max
    {
        issues.push(ValidationIssue {
            path: display_path(path),
            code: "out_of_range".to_owned(),
            message: format!("Expected value <= {max}, got {val}"),
        });
    }
}

fn child_path(parent: &str, key: &str) -> String {
    let escaped = key.replace('~', "~0").replace('/', "~1");
    format!("{parent}/{escaped}")
}

fn display_path(path: &str) -> String {
    if path.is_empty() {
        "/".to_owned()
    } else {
        path.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_and_wrong_typed_parameters_with_paths() {
        let schema = json!({
            "type": "object",
            "properties": {"name": {"type": "string"}, "count": {"type": "integer"}},
            "required": ["name", "count"],
            "additionalProperties": false
        });
        let missing = validate_against_schema("example", "1.0.0", &schema, &json!({"name":"x"}));
        assert!(missing.is_err());
        let missing = match missing {
            Err(error) => error,
            Ok(()) => return,
        };
        assert!(
            missing
                .issues
                .iter()
                .any(|issue| issue.path == "/count" && issue.code == "missing_required")
        );

        let wrong_type = validate_against_schema(
            "example",
            "1.0.0",
            &schema,
            &json!({"name":4,"count":"many"}),
        );
        assert!(wrong_type.is_err());
        let wrong_type = match wrong_type {
            Err(error) => error,
            Ok(()) => return,
        };
        assert!(
            wrong_type
                .issues
                .iter()
                .any(|issue| issue.path == "/name" && issue.code == "type_mismatch")
        );
        assert!(
            wrong_type
                .issues
                .iter()
                .any(|issue| issue.path == "/count" && issue.code == "type_mismatch")
        );
        assert_eq!(
            wrong_type.to_details_json()["reason"],
            "SCHEMA_VALIDATION_FAILED"
        );
    }
}
