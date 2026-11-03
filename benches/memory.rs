//! cargo bench --bench memory
//! Measures heap allocations with dhat. Same scenarios as timing bench.
//! NOT for timing — dhat adds ~10-20x overhead to alloc/dealloc.

mod scenarios;

use pir::compiled::eval_compiled;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

fn measure_eval(name: &str, compiled: &pir::CompiledPolicy, input: &serde_json::Value, iters: u64) {
    // Warm up outside measurement
    for _ in 0..5 {
        let _ = eval_compiled(compiled, input);
    }

    let before = dhat::HeapStats::get();
    for _ in 0..iters {
        let r = eval_compiled(compiled, input).unwrap();
        std::hint::black_box(&r);
    }
    let after = dhat::HeapStats::get();

    let allocs = after.total_blocks - before.total_blocks;
    let bytes = after.total_bytes - before.total_bytes;
    println!(
        "  {:<35} {:>6} allocs  {:>10} bytes  | per eval: {:.1} allocs, {:.0} bytes",
        name, allocs, bytes,
        allocs as f64 / iters as f64,
        bytes as f64 / iters as f64,
    );
}

fn measure_batch(label: &str, count: usize) {
    let store = scenarios::batch_store();
    let inputs = scenarios::make_batch_inputs(count);

    let before = dhat::HeapStats::get();
    let _batch = store.evaluate_batch_par("bench.batch", &inputs).unwrap();
    std::hint::black_box(&_batch);
    let after = dhat::HeapStats::get();

    let allocs = after.total_blocks - before.total_blocks;
    let bytes = after.total_bytes - before.total_bytes;
    let peak = after.max_bytes;
    println!(
        "  {:<35} {:>8} allocs  {:>10} bytes  | per input: {:.0} bytes, peak heap: {} bytes",
        label, allocs, bytes,
        bytes as f64 / count as f64,
        peak,
    );
}

fn main() {
    let _profiler = dhat::Profiler::builder().testing().build();

    println!("\n=== Single Eval Memory (1000 iterations each) ===\n");

    let iters = 1000;
    for s in scenarios::all_scenarios() {
        measure_eval(s.name, &s.compiled, &s.input, iters);
    }

    println!("\n=== Batch Memory (parallel) ===\n");

    measure_batch("batch 1,000", 1_000);
    measure_batch("batch 10,000", 10_000);
    measure_batch("batch 100,000", 100_000);

    println!("\n=== Policy Store (100 compiled policies) ===\n");

    let engine = pir::Engine::new();
    let before = dhat::HeapStats::get();
    let mut store = pir::CompiledStore::new();
    for i in 0..100 {
        store.add(engine.compile(serde_json::json!({
            "package": format!("policy.{i}"),
            "default": false,
            "rules": [
                {"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "admin"}]},
                {"when": [{"kind": "compare", "field": "input.level", "op": "gte", "value": 5},
                          {"kind": "compare", "field": "input.active", "op": "eq", "value": true}]}
            ],
            "deny": [{"when": [{"kind": "compare", "field": "input.blocked", "op": "eq", "value": true}], "msg": "blocked"}]
        })).unwrap()).unwrap();
    }
    let after = dhat::HeapStats::get();
    let bytes = after.total_bytes - before.total_bytes;
    println!("  100 policies: {} bytes total, {:.0} bytes/policy", bytes, bytes as f64 / 100.0);
    std::hint::black_box(&store);

    println!();
}
