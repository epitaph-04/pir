use thiserror::Error;

#[derive(Error, Debug)]
pub enum PirError {
    #[error("parse error: {0}")]
    Parse(String),

    #[error("unknown operator: {0}")]
    UnknownOp(String),

    #[error("field not found: {0}")]
    FieldNotFound(String),

    #[error("type mismatch: expected {expected}, got {got} at {field}")]
    TypeMismatch {
        field: String,
        expected: String,
        got: String,
    },

    #[error("schema violation: {0}")]
    SchemaViolation(String),

    #[error("iteration error: field {0} is not an array")]
    NotAnArray(String),

    #[error("invalid regex: {0}")]
    InvalidRegex(String),

    #[error("rule conflict: multiple rules match with different values: {0}")]
    RuleConflict(String),

    #[error("static analysis warning: {0}")]
    OverlappingRules(String),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, PirError>;
