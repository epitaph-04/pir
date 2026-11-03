use clap::{Parser, Subcommand};
use pir::{Engine, validate_schema, Condition};
use pir::compiled::CompiledStore;
use std::{fs, process};

#[cfg(any(feature = "server-actix", feature = "server-axum", feature = "server-ntex"))]
use std::sync::Arc;

#[derive(Parser)]
#[command(name = "pir", about = "PolicyIR — sub-microsecond policy evaluator")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Validate policy JSON syntax and print a summary
    Check {
        /// Path to the policy JSON file
        policy: String,
    },

    /// Validate input against the policy's schema definition
    Schema {
        /// Path to the policy JSON file (must contain a "schema" block)
        policy: String,
        /// Path to the input JSON file, or inline JSON string
        input: String,
    },

    /// Evaluate a policy against a single input and print the decision
    Eval {
        /// Path to the policy JSON file
        policy: String,
        /// Path to the input JSON file, or inline JSON string
        input: String,
    },

    /// Evaluate a policy against many inputs (JSONL, one JSON per line)
    Batch {
        /// Path to the policy JSON file
        policy: String,
        /// Path to the inputs JSONL file
        inputs: String,
        /// Use sequential evaluation instead of parallel
        #[arg(long, default_value_t = false)]
        sequential: bool,
    },

    /// Start HTTP server for policy evaluation
    #[cfg(any(feature = "server-actix", feature = "server-axum", feature = "server-ntex"))]
    Serve {
        /// Policy files or directory to load at startup
        #[arg(required = true)]
        policies: Vec<String>,
        /// Host to bind to
        #[arg(long, default_value = "0.0.0.0")]
        host: String,
        /// Port to bind to
        #[arg(long, default_value_t = 8080)]
        port: u16,
        /// Number of worker threads (0 = number of CPU cores)
        #[arg(long, default_value_t = 0)]
        workers: usize,
    },
}

fn load_json(path_or_literal: &str) -> serde_json::Value {
    if let Ok(content) = fs::read_to_string(path_or_literal) {
        serde_json::from_str(&content).unwrap_or_else(|e| {
            eprintln!("error: invalid JSON in {path_or_literal}: {e}");
            process::exit(1);
        })
    } else {
        serde_json::from_str(path_or_literal).unwrap_or_else(|e| {
            eprintln!("error: not a file and not valid JSON: {e}");
            process::exit(1);
        })
    }
}

fn cmd_check(policy_path: &str) {
    let json = load_json(policy_path);
    let engine = Engine::new();
    match engine.compile(json) {
        Ok(policy) => {
            let cond_count = policy.rules.iter().map(|r| count_conditions(&r.when)).sum::<usize>()
                + policy.deny.iter().map(|d| count_conditions(&d.when)).sum::<usize>();

            // Also try compiling to verify regex patterns etc
            match pir::compile_policy(&policy) {
                Ok(_) => {}
                Err(e) => {
                    eprintln!("✗ {policy_path}: compilation error: {e}");
                    process::exit(1);
                }
            }

            // Run static analysis
            let warnings = pir::analyze_policy(&policy);
            let has_errors = warnings.iter().any(|w| w.severity == pir::analysis::Severity::Error);

            println!("✓ {policy_path}");
            println!("  package:    {}", policy.package);
            println!("  default:    {}", policy.default);
            println!("  rules:      {} allow, {} deny", policy.rules.len(), policy.deny.len());
            println!("  conditions: {cond_count}");
            println!("  schema:     {}", if policy.schema.is_some() { "yes" } else { "none" });

            if !warnings.is_empty() {
                println!();
                for w in &warnings {
                    println!("  {w}");
                }
            }

            if has_errors {
                eprintln!("\n✗ {policy_path}: static analysis found conflicting rules");
                process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("✗ {policy_path}: {e}");
            process::exit(1);
        }
    }
}

fn cmd_schema(policy_path: &str, input_path: &str) {
    let engine = Engine::new();
    let policy = engine.compile(load_json(policy_path)).unwrap_or_else(|e| {
        eprintln!("✗ policy error: {e}");
        process::exit(1);
    });
    let input = load_json(input_path);

    match &policy.schema {
        None => {
            eprintln!("⚠ no schema defined in {policy_path}");
            process::exit(0);
        }
        Some(schema) => match validate_schema(schema, &input) {
            Ok(()) => println!("✓ input matches schema"),
            Err(e) => {
                eprintln!("✗ {e}");
                process::exit(1);
            }
        },
    }
}

fn cmd_eval(policy_path: &str, input_path: &str) {
    let engine = Engine::new();
    let policy = engine.compile(load_json(policy_path)).unwrap_or_else(|e| {
        eprintln!("✗ policy error: {e}");
        process::exit(1);
    });
    let input = load_json(input_path);

    if let Some(ref schema) = policy.schema {
        if let Err(e) = validate_schema(schema, &input) {
            eprintln!("⚠ schema: {e}");
        }
    }

    // Use compiled evaluator for best perf
    let compiled = pir::compile_policy(&policy).unwrap_or_else(|e| {
        eprintln!("✗ compile error: {e}");
        process::exit(1);
    });
    let wrapped = if input.get("input").is_some() {
        input
    } else {
        serde_json::json!({"input": input})
    };

    let start = std::time::Instant::now();
    let result = pir::compiled::eval_compiled(&compiled, &wrapped).unwrap_or_else(|e| {
        eprintln!("✗ {e}");
        process::exit(1);
    });
    let elapsed = start.elapsed();

    let output = serde_json::json!({
        "decision": result.decision,
        "denied": result.denied,
        "violations": result.violations,
        "eval_ns": elapsed.as_nanos() as u64,
    });
    println!("{}", serde_json::to_string_pretty(&output).unwrap());
}

fn cmd_batch(policy_path: &str, inputs_path: &str, sequential: bool) {
    let policy_json = load_json(policy_path);
    let policy: pir::Policy = serde_json::from_value(policy_json).unwrap_or_else(|e| {
        eprintln!("✗ policy error: {e}");
        process::exit(1);
    });

    let mut store = CompiledStore::new();
    let pkg = policy.package.clone();
    store.add(policy).unwrap_or_else(|e| {
        eprintln!("✗ compile error: {e}");
        process::exit(1);
    });

    let content = fs::read_to_string(inputs_path).unwrap_or_else(|e| {
        eprintln!("✗ cannot read {inputs_path}: {e}");
        process::exit(1);
    });

    let inputs: Vec<serde_json::Value> = content
        .lines()
        .filter(|l| !l.trim().is_empty())
        .enumerate()
        .map(|(i, l)| {
            serde_json::from_str(l).unwrap_or_else(|e| {
                eprintln!("✗ line {}: {e}", i + 1);
                process::exit(1);
            })
        })
        .collect();

    let start = std::time::Instant::now();
    let batch = if sequential {
        // Sequential via compiled store
        let ast_policy = store.get(&pkg).unwrap();
        let results: Vec<pir::EvalResult> = inputs.iter().map(|input| {
            let wrapped = if input.get("input").is_some() {
                input.clone()
            } else {
                serde_json::json!({"input": input})
            };
            pir::compiled::eval_compiled(ast_policy, &wrapped).unwrap()
        }).collect();
        pir::eval::summarize_batch(results)
    } else {
        store.evaluate_batch_par(&pkg, &inputs).unwrap_or_else(|e| {
            eprintln!("✗ {e}");
            process::exit(1);
        })
    };
    let elapsed = start.elapsed();

    let output = serde_json::json!({
        "total": batch.results.len(),
        "allowed": batch.allowed,
        "denied": batch.denied,
        "defaulted": batch.defaulted,
        "total_violations": batch.total_violations,
        "elapsed_ms": (elapsed.as_nanos() as f64 / 1_000_000.0),
        "avg_ns": (elapsed.as_nanos() as f64 / batch.results.len() as f64),
        "mode": if sequential { "sequential" } else { "parallel" },
    });
    println!("{}", serde_json::to_string_pretty(&output).unwrap());
}

#[cfg(any(feature = "server-actix", feature = "server-axum", feature = "server-ntex"))]
fn cmd_serve(policy_paths: Vec<String>, host: &str, port: u16, workers: usize) {
    let mut store = CompiledStore::new();
    let mut loaded = 0;

    for path in &policy_paths {
        let meta = fs::metadata(path).unwrap_or_else(|e| {
            eprintln!("✗ cannot access {path}: {e}");
            process::exit(1);
        });

        if meta.is_dir() {
            // Load all .json files from directory
            for entry in fs::read_dir(path).unwrap() {
                let entry = entry.unwrap();
                let p = entry.path();
                if p.extension().is_some_and(|e| e == "json") {
                    let json = load_json(p.to_str().unwrap());
                    store.add_json(json).unwrap_or_else(|e| {
                        eprintln!("✗ {}: {e}", p.display());
                        process::exit(1);
                    });
                    loaded += 1;
                }
            }
        } else {
            let json = load_json(path);
            store.add_json(json).unwrap_or_else(|e| {
                eprintln!("✗ {path}: {e}");
                process::exit(1);
            });
            loaded += 1;
        }
    }

    eprintln!("loaded {loaded} policies: {:?}", store.packages());

    let workers = if workers == 0 {
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4)
    } else {
        workers
    };

    // Pin workers to cores if available
    #[cfg(feature = "core_affinity")]
    {
        if let Some(ids) = core_affinity::get_core_ids() {
            eprintln!("CPU pinning available: {} cores", ids.len());
        }
    }

    let store = Arc::new(store);

    #[cfg(feature = "server-actix")]
    {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(pir::server::actix::run(store, host, port, workers)).unwrap();
    }

    #[cfg(all(feature = "server-axum", not(feature = "server-actix")))]
    {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(workers)
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(pir::server::axum::run(store, host, port, workers)).unwrap();
    }

    #[cfg(all(feature = "server-ntex", not(feature = "server-actix"), not(feature = "server-axum")))]
    {
        ntex::rt::System::new("pir")
            .block_on(pir::server::ntex::run(store, host.to_string(), port, workers))
            .unwrap();
    }
}

fn count_conditions(conds: &[Condition]) -> usize {
    conds.iter().map(|c| {
        1 + match c {
            Condition::Not { condition } => count_conditions(&[*condition.clone()]),
            Condition::Any { conditions, .. }
            | Condition::All { conditions, .. }
            | Condition::Nested { conditions, .. } => count_conditions(conditions),
            Condition::Aggregate { filter, .. } => count_conditions(filter),
            _ => 0,
        }
    }).sum()
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Check { policy } => cmd_check(&policy),
        Commands::Schema { policy, input } => cmd_schema(&policy, &input),
        Commands::Eval { policy, input } => cmd_eval(&policy, &input),
        Commands::Batch { policy, inputs, sequential } => cmd_batch(&policy, &inputs, sequential),
        #[cfg(any(feature = "server-actix", feature = "server-axum", feature = "server-ntex"))]
        Commands::Serve { policies, host, port, workers } => cmd_serve(policies, &host, port, workers),
    }
}
