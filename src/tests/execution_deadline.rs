/*
 * Copyright 2025 Stéphane Berruer
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
//! Une exécution ne garde jamais le verrou du contexte indéfiniment.

use crate::{context::Context, validation};
use std::time::{Duration, Instant};

fn context(code: &str) -> Context {
    let mut context = Context::with_source(code.into());
    let ast = validation::parse_code(code).unwrap();
    validation::load_code_full(&mut context, &ast).unwrap();
    context
}

#[test]
fn endless_loop_is_interrupted_at_the_deadline() {
    let mut context = context("function spin() { var i = 0; while (i >= 0) { i = i + 1; } }");
    // Échéance courte : l'appel se comporte comme un appel imbriqué.
    context.execution_deadline = Some(Instant::now() + Duration::from_millis(50));
    let started = Instant::now();
    let error = context.run_function("spin").unwrap_err().to_string();
    assert!(error.contains("Exécution interrompue"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn nested_call_checks_the_inherited_deadline() {
    let mut context = context(
        "function ping(n: int) : int { if (n > 1000) { return ping(0); } return ping(n + 1); }",
    );
    context.execution_deadline = Some(Instant::now());
    let error = context.run_function("ping").unwrap_err().to_string();
    assert!(error.contains("Exécution interrompue"), "{error}");
}

#[test]
fn outermost_call_sets_then_clears_the_deadline() {
    let mut context = context("function quick() : int { return 1; }");
    assert!(context.execution_deadline.is_none());
    context.run_function("quick").unwrap();
    assert!(
        context.execution_deadline.is_none(),
        "l'échéance ne doit pas survivre à l'exécution"
    );
}

/// Remplace `abs` par une fonction qui panique, comme une attente de verrou abandonnée.
fn with_panicking_abs(context: &mut Context) {
    fn abandon(_: &[crate::ast::Value]) -> Result<crate::ast::Value, String> {
        panic!("{}", crate::lock::ABANDON_MESSAGE);
    }
    let natives = std::sync::Arc::make_mut(&mut context.native_functions);
    natives.get_mut("abs").unwrap().func =
        crate::runtime::native_functions::NativeFunctionType::Simple(abandon);
}

#[test]
fn abandoned_execution_leaves_the_shared_context_usable() {
    let mut context = context(
        "function inner(x: float) : float { var local = 7; return abs(x); }
         function outer() : float { var local = 3; return inner(-1.0); }
         function quick() : int { return 1; }",
    );
    with_panicking_abs(&mut context);
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        context.run_function("outer")
    }));
    assert!(panicked.is_err());
    assert!(context.execution_deadline.is_none(), "échéance figée après un abandon");
    assert!(context.var_scopes.is_empty(), "scopes non restaurés après un abandon");
    assert!(context.local_vars.is_empty());
    assert!(matches!(context.run_function("quick"), Ok(crate::ast::Value::Integer(1))));
}

#[test]
fn failed_call_does_not_leak_its_local_variables() {
    let mut context = context(
        "function failing() : float { var leaked = 1; return sqrt(-1.0); }",
    );
    assert!(context.run_function("failing").is_err());
    assert!(context.var_scopes.is_empty());
    assert!(context.get_var("leaked").is_none(), "variable locale restée visible");
}

#[test]
fn spawned_task_runs_past_the_deadline_and_join_is_bounded() {
    // `work` dure bien plus que l'échéance de 50 ms de l'appelant.
    let mut context = context(
        "function work() : int { var i = 0; while (i < 300000) { i = i + 1; } return i; }
         function start() : int { var h = spawn work(); return join h; }",
    );
    context.execution_deadline = Some(Instant::now() + Duration::from_millis(50));
    let error = context.run_function("start").unwrap_err().to_string();
    assert!(error.contains("join interrompu"), "{error}");

    // La tâche, elle, n'est pas interrompue : elle va jusqu'au bout.
    let task = context.spawn_tasks.lock().unwrap().drain().next().unwrap().1;
    let result = task.handle.join().unwrap();
    assert!(matches!(result, Ok(crate::ast::Value::Integer(300000))), "{result:?}");
}

#[test]
fn join_returns_the_result_of_a_finished_task() {
    let mut context = context(
        "function work() : int { return 42; }
         function start() : int { var h = spawn work(); return join h; }",
    );
    assert!(matches!(context.run_function("start"), Ok(crate::ast::Value::Integer(42))));
    assert!(context.spawn_tasks.lock().unwrap().is_empty());
}
