//! cargo bench --bench timing
//! Measures wall-clock time with criterion. System allocator, no overhead.

mod scenarios;

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use pir::compiled::eval_compiled;

fn bench_single_evals(c: &mut Criterion) {
    for s in scenarios::all_scenarios() {
        c.bench_function(s.name, |b| {
            b.iter(|| eval_compiled(black_box(&s.compiled), black_box(&s.input)).unwrap())
        });
    }
}

fn bench_batch_1k_par(c: &mut Criterion) {
    let store = scenarios::batch_store();
    let inputs = scenarios::make_batch_inputs(1_000);
    c.bench_function("batch_1k_par", |b| {
        b.iter(|| store.evaluate_batch_par(black_box("bench.batch"), black_box(&inputs)).unwrap())
    });
}

fn bench_batch_10k_par(c: &mut Criterion) {
    let store = scenarios::batch_store();
    let inputs = scenarios::make_batch_inputs(10_000);
    c.bench_function("batch_10k_par", |b| {
        b.iter(|| store.evaluate_batch_par(black_box("bench.batch"), black_box(&inputs)).unwrap())
    });
}

fn bench_batch_100k_par(c: &mut Criterion) {
    let store = scenarios::batch_store();
    let inputs = scenarios::make_batch_inputs(100_000);
    c.bench_function("batch_100k_par", |b| {
        b.iter(|| store.evaluate_batch_par(black_box("bench.batch"), black_box(&inputs)).unwrap())
    });
}

criterion_group!(
    benches,
    bench_single_evals,
    bench_batch_1k_par,
    bench_batch_10k_par,
    bench_batch_100k_par,
);
criterion_main!(benches);
