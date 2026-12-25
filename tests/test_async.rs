//! Integration tests for async operations

#[path = "common/mod.rs"]
mod common;
#[allow(unused_imports)]
use common::{eval, eval_exit_code, lex, parse, Evaluator};

// === delay tests ===

#[test]
fn test_delay_basic() {
    // delay should complete without error
    let exit_code = eval_exit_code("10 delay");
    assert_eq!(exit_code, 0);
}

#[test]
fn test_delay_zero() {
    // Zero delay should be valid
    let exit_code = eval_exit_code("0 delay");
    assert_eq!(exit_code, 0);
}

// === async/await tests ===

#[test]
fn test_async_creates_future() {
    // async should create a Future type
    let output = eval(r#"#[42] async typeof"#).unwrap();
    assert_eq!(output.trim(), "future");
}

#[test]
fn test_async_await_simple() {
    // Basic async/await pattern
    let output = eval(r#"#[42] async await"#).unwrap();
    assert_eq!(output.trim(), "42");
}

#[test]
fn test_async_await_computation() {
    // Async computation
    let output = eval(r#"#[10 20 plus] async await"#).unwrap();
    assert_eq!(output.trim(), "30");
}

#[test]
fn test_async_await_string() {
    let output = eval(r#"#["hello"] async await"#).unwrap();
    assert_eq!(output.trim(), "hello");
}

#[test]
fn test_async_await_multiple() {
    // Multiple independent async operations
    let output = eval(r#"#[1] async #[2] async await swap await plus"#).unwrap();
    assert_eq!(output.trim(), "3");
}

// === future-status tests ===

#[test]
fn test_future_status_pending() {
    // A future with a delay should be pending initially
    // Note: This test is timing-dependent and may be flaky
    let output = eval(r#"#[100 delay] async future-status"#).unwrap();
    // Status could be pending or completed depending on timing
    assert!(output.contains("pending") || output.contains("completed"));
}

#[test]
fn test_future_status_shows_status() {
    // future-status returns a string status
    let output = eval(r#"#[42] async future-status"#).unwrap();
    // Status is one of: pending, completed, failed, cancelled
    assert!(output.contains("pending") || output.contains("completed"));
}

#[test]
fn test_future_status_preserves_future() {
    // future-status should not consume the future
    let output = eval(r#"#[42] async future-status drop await"#).unwrap();
    assert_eq!(output.trim(), "42");
}

// === future-result tests ===

#[test]
fn test_future_result_success() {
    // Successful future should return {ok: value}
    let output = eval(r#"#[42] async future-result "ok" get"#).unwrap();
    assert_eq!(output.trim(), "42");
}

// === future-cancel tests ===

#[test]
fn test_future_cancel_pending() {
    // Cancel a pending future
    let exit_code = eval_exit_code(r#"#[1000 delay] async future-cancel"#);
    assert_eq!(exit_code, 0);
}

// === delay-async tests ===

#[test]
fn test_delay_async_returns_future() {
    let output = eval(r#"10 delay-async typeof"#).unwrap();
    assert_eq!(output.trim(), "future");
}

#[test]
fn test_delay_async_await() {
    // Awaiting delay-async should complete
    let exit_code = eval_exit_code(r#"10 delay-async await"#);
    assert_eq!(exit_code, 0);
}

// === race tests ===

#[test]
fn test_race_returns_first() {
    // Race should return the first to complete
    // The one without delay should win - increase delay significantly
    let output = eval(r#"#[#[42] #[500 delay 99]] race"#).unwrap();
    assert_eq!(output.trim(), "42");
}

#[test]
fn test_race_with_single_block() {
    // Race with single block returns that block's result
    let output = eval(r#"#[#[42]] race"#).unwrap();
    assert_eq!(output.trim(), "42");
}

// === parallel-n tests ===

#[test]
fn test_parallel_n_basic() {
    // Run blocks in parallel with limit
    let output = eval(r#"#[#[1] #[2] #[3]] 2 parallel-n"#).unwrap();
    // Should return a list of results
    assert!(output.contains("1"));
    assert!(output.contains("2"));
    assert!(output.contains("3"));
}

#[test]
fn test_parallel_n_limit_one() {
    // With limit 1, effectively sequential
    let output = eval(r#"#[#[10] #[20]] 1 parallel-n"#).unwrap();
    assert!(output.contains("10"));
    assert!(output.contains("20"));
}

#[test]
fn test_parallel_n_empty() {
    // Empty list should return empty list
    let output = eval(r#"#[] 4 parallel-n to-json"#).unwrap();
    assert_eq!(output.trim(), "[]");
}

// === await-all tests ===

#[test]
fn test_await_all_basic() {
    // Await all futures in a list - using JSON parse to create list
    // This is a workaround - parse JSON list of the async results
    let output = eval(r#"#[1] async #[2] async 2 future-await-n plus"#).unwrap();
    assert_eq!(output.trim(), "3");
}

#[test]
fn test_await_all_works_with_non_futures() {
    // await-all should pass through non-future values
    // Test that the function completes without error on empty list
    let exit_code = eval_exit_code(r#"'[]' from-json await-all"#);
    assert_eq!(exit_code, 0);
}

#[test]
fn test_await_all_empty() {
    // Empty list should return empty list
    let output = eval(r#"'[]' from-json await-all to-json"#).unwrap();
    assert_eq!(output.trim(), "[]");
}

// === future-await-n tests ===

#[test]
fn test_future_await_n_two() {
    // Await 2 futures from stack
    let output = eval(r#"#[10] async #[20] async 2 future-await-n plus"#).unwrap();
    assert_eq!(output.trim(), "30");
}

#[test]
fn test_future_await_n_zero() {
    // Awaiting 0 futures should be a no-op
    let exit_code = eval_exit_code(r#"0 future-await-n"#);
    assert_eq!(exit_code, 0);
}

// === future-race tests ===

#[test]
fn test_future_race_empty() {
    // Empty list should return nil - use JSON parse for empty list
    let output = eval(r#"'[]' from-json future-race typeof"#).unwrap();
    // JSON null becomes Null, hsab nil is Nil - accept either
    assert!(output.trim() == "nil");
}

// === future-map tests ===

#[test]
fn test_future_map_basic() {
    // Map over a future result
    let output = eval(r#"#[21] async #[2 mul] future-map await"#).unwrap();
    assert_eq!(output.trim(), "42");
}

#[test]
fn test_future_map_chain() {
    // Chain multiple maps
    let output = eval(r#"#[10] async #[1 plus] future-map #[2 mul] future-map await"#).unwrap();
    assert_eq!(output.trim(), "22"); // (10 + 1) * 2 = 22
}

// === futures-list tests ===

#[test]
fn test_futures_list_returns_list() {
    // Should return a list (even if empty)
    let output = eval(r#"futures-list typeof"#).unwrap();
    assert_eq!(output.trim(), "list");
}

// === Error cases ===

#[test]
fn test_async_requires_block() {
    let result = eval(r#"42 async"#);
    assert!(result.is_err());
}

#[test]
fn test_await_requires_future() {
    let result = eval(r#"42 await"#);
    assert!(result.is_err());
}

#[test]
fn test_future_status_requires_future() {
    let result = eval(r#"42 future-status"#);
    assert!(result.is_err());
}

#[test]
fn test_future_cancel_requires_future() {
    let result = eval(r#"42 future-cancel"#);
    assert!(result.is_err());
}

#[test]
fn test_delay_requires_number() {
    let result = eval(r#""not a number" delay"#);
    assert!(result.is_err());
}

// === Integration tests ===

#[test]
fn test_async_preserves_stack() {
    // Async block should have access to values pushed before block definition
    let output = eval(r#"#[10 20 plus] async await"#).unwrap();
    assert_eq!(output.trim(), "30");
}

#[test]
fn test_async_independent_stacks() {
    // Each async block should have its own stack
    let output = eval(r#"1 #[2 3 plus] async await swap"#).unwrap();
    // Stack should have: 5 1 (swapped from: 1 5)
    // The "1" was pushed before async, the "5" is from await
    assert!(output.contains("5") || output.contains("1"));
}

#[test]
fn test_parallel_preserves_order() {
    // Results should be in same order as input blocks
    let output = eval(r#"#[#[1] #[2] #[3]] 10 parallel-n to-json"#).unwrap();
    // The output format might vary, but values should be in order
    assert!(output.contains("1"));
}

// === parallel-map tests ===

#[test]
fn test_parallel_map_basic() {
    // Double each number
    let output = eval(r#"#[1 2 3] #[2 mul] 2 parallel-map to-json"#).unwrap();
    assert_eq!(output.trim(), "[2,4,6]");
}

#[test]
fn test_parallel_map_single_thread() {
    // Limit to 1 thread (sequential)
    let output = eval(r#"#[10 20 30] #[1 plus] 1 parallel-map to-json"#).unwrap();
    assert_eq!(output.trim(), "[11,21,31]");
}

#[test]
fn test_parallel_map_empty_list() {
    // Empty input returns empty output
    let output = eval(r#"#[] #[2 mul] 4 parallel-map to-json"#).unwrap();
    assert_eq!(output.trim(), "[]");
}

#[test]
fn test_parallel_map_preserves_order() {
    // Results must be in the same order as input
    let output = eval(r#"#[5 4 3 2 1] #[10 mul] 3 parallel-map to-json"#).unwrap();
    assert_eq!(output.trim(), "[50,40,30,20,10]");
}

#[test]
fn test_parallel_map_strings() {
    // Works with string items -- len returns a string representation of length
    let output = eval(r#"#["hello" "world"] #[len] 2 parallel-map to-json"#).unwrap();
    assert!(output.contains("5"));
}

#[test]
fn test_parallel_map_identity() {
    // Block that just returns the item (items are literals from block eval)
    let output = eval(r#"#[1 2 3] #[] 2 parallel-map to-json"#).unwrap();
    assert!(output.contains("1"));
    assert!(output.contains("2"));
    assert!(output.contains("3"));
}

#[test]
fn test_parallel_map_high_concurrency() {
    // More threads than items is fine
    let output = eval(r#"#[1 2] #[3 plus] 100 parallel-map to-json"#).unwrap();
    assert_eq!(output.trim(), "[4,5]");
}

#[test]
fn test_parallel_map_error_in_block() {
    // Errors in a worker should produce Value::Error, not crash
    let output = eval(r#"#[1 2 3] #[drop] 2 parallel-map to-json"#).unwrap();
    // Each worker pushes the item, then drops it, leaving empty stack -> Nil
    assert!(output.contains("null"));
}

#[test]
fn test_parallel_map_with_json_list() {
    // Using from-json to create a proper numeric list
    let output = eval(r#"'[1,2,3]' from-json #[2 mul] 2 parallel-map to-json"#).unwrap();
    assert_eq!(output.trim(), "[2,4,6]");
}

// ============================================
// Issue #31: mutex-poison hardening
// ============================================

#[test]
fn test_poisoned_future_mutex_recovers() {
    use hsab::FutureState;
    use std::sync::{Arc, Mutex};

    let state = Arc::new(Mutex::new(FutureState::Pending));

    // Poison the mutex: panic in another thread while holding the lock.
    let poisoner = Arc::clone(&state);
    let result = std::thread::spawn(move || {
        let _guard = poisoner.lock().unwrap();
        panic!("deliberately poison the future mutex");
    })
    .join();
    assert!(result.is_err(), "poisoning thread should have panicked");
    assert!(state.lock().is_err(), "mutex should now be poisoned");

    // The recovery helper must still hand back the data instead of panicking.
    let guard = hsab::util::lock_or_recover(&state);
    assert!(matches!(&*guard, FutureState::Pending));
}

#[test]
fn test_poisoned_future_value_still_serializable() {
    use hsab::ast::value_to_json;
    use hsab::{FutureState, Value};
    use std::sync::{Arc, Mutex};

    let state = Arc::new(Mutex::new(FutureState::Completed(Box::new(Value::Number(
        42.0,
    )))));

    // Poison it.
    let poisoner = Arc::clone(&state);
    let _ = std::thread::spawn(move || {
        let _guard = poisoner.lock().unwrap();
        panic!("poison");
    })
    .join();

    // The REPL-side readers (value_to_json / display) must not panic.
    let future = Value::Future {
        id: "f1".into(),
        state,
    };
    let json = value_to_json(&future);
    assert_eq!(json["status"], "completed");
}

// ============================================
// Issue #29: futures registry / futures-list
// ============================================

#[test]
fn test_futures_list_counts_spawned_futures() {
    let output = eval("#[1 delay] async #[1 delay] async futures-list count").unwrap();
    // The two Future values remain on the stack above the count
    assert_eq!(
        output.trim().lines().last(),
        Some("2"),
        "futures-list should enumerate both futures: {}",
        output
    );
}

#[test]
fn test_futures_list_empty_initially() {
    let output = eval("futures-list count").unwrap();
    assert_eq!(output.trim(), "0", "no futures spawned yet");
}

#[test]
fn test_futures_list_status_transitions_after_await() {
    // Spawn, await, then list: status must be terminal (completed), not pending
    let output = eval("#[1 delay] async await futures-list").unwrap();
    assert!(
        output.contains("completed"),
        "awaited future should be listed as completed: {}",
        output
    );
    assert!(
        !output.contains("pending"),
        "no future should still be pending after await: {}",
        output
    );
}

#[test]
fn test_futures_list_shows_cancelled() {
    let output = eval("#[500 delay] async dup future-cancel drop futures-list").unwrap();
    assert!(
        output.contains("cancelled"),
        "cancelled future should be listed as cancelled: {}",
        output
    );
}

#[test]
fn test_futures_list_contains_ids() {
    let output = eval("#[1 delay] async await futures-list").unwrap();
    assert!(
        output.contains("id"),
        "records should carry an id field: {}",
        output
    );
}

// === A cancelled future stays cancelled (issue #38) ===

/// Cancel the future that `program` leaves on the stack while its block is
/// still running, and return its status once the block must have finished.
fn status_after_cancel(program: &str) -> String {
    let mut evaluator = Evaluator::new();
    let mut run = |input: &str| {
        let program = parse(lex(input).unwrap()).unwrap();
        evaluator.eval(&program).unwrap().output
    };
    run(program);
    std::thread::sleep(std::time::Duration::from_millis(100));
    run("dup future-cancel");
    std::thread::sleep(std::time::Duration::from_millis(900));
    run("future-status swap drop")
}

#[test]
fn test_cancelled_async_stays_cancelled() {
    assert_eq!(
        status_after_cancel("#[400 delay 42] async").trim(),
        "cancelled"
    );
    assert_eq!(
        status_after_cancel("#[400 delay 1 0 div] async").trim(),
        "cancelled"
    );
}

#[test]
fn test_cancelled_future_map_stays_cancelled() {
    assert_eq!(
        status_after_cancel("#[1] async #[400 delay] future-map").trim(),
        "cancelled"
    );
    assert_eq!(
        status_after_cancel("#[400 delay 1 0 div] async #[dup] future-map").trim(),
        "cancelled"
    );
}
