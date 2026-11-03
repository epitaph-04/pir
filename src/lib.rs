//! PolicyIR — a minimal, sub-microsecond policy evaluation engine.
//!
//! # Example
//!
//! ```
//! use pir::{Engine, Policy};
//! use serde_json::json;
//!
//! let policy_json = json!({
//!     "package": "auth.login",
//!     "default": false,
//!     "rules": [
//!         {
//!             "when": [
//!                 {"kind": "compare", "field": "input.user.role", "op": "eq", "value": "admin"}
//!             ]
//!         }
//!     ]
//! });
//!
//! let engine = Engine::new();
//! let policy = engine.compile(policy_json).unwrap();
//! let input = json!({"user": {"role": "admin"}});
//! let result = engine.evaluate(&policy, &input).unwrap();
//! assert_eq!(result.decision, json!(true));
//! ```

pub mod analysis;
pub mod ast;
pub mod compiled;
pub mod error;
pub mod eval;
pub mod parser;
pub mod schema;

#[cfg(any(feature = "server-actix", feature = "server-axum", feature = "server-ntex"))]
pub mod server;

pub use ast::{Policy, Rule, Condition, Op, Aggregate, SchemaType, SchemaField};
pub use compiled::{CompiledPolicy, CompiledStore, compile_policy};
pub use error::PirError;
pub use eval::{Engine, EvalResult, BatchResult, PolicyStore};
pub use parser::parse_policy;
pub use schema::validate_schema;
pub use analysis::{analyze_policy, AnalysisWarning};
