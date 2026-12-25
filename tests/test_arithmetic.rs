//! Integration tests for arithmetic operations

#[path = "common/mod.rs"]
mod common;
#[allow(unused_imports)]
use common::{eval, eval_exit_code, lex, parse, Evaluator};

#[test]
fn test_plus() {
    let output = eval("5 3 plus").unwrap();
    assert_eq!(output.trim(), "8");
}

#[test]
fn test_plus_negative() {
    let output = eval("5 -3 plus").unwrap();
    assert_eq!(output.trim(), "2");
}

#[test]
fn test_minus() {
    let output = eval("10 3 minus").unwrap();
    assert_eq!(output.trim(), "7");
}

#[test]
fn test_mul() {
    let output = eval("4 5 mul").unwrap();
    assert_eq!(output.trim(), "20");
}

#[test]
fn test_div() {
    // div now returns float division
    let output = eval("10 2 div").unwrap();
    assert_eq!(output.trim(), "5");
    // Non-integer division
    let output = eval("10 4 div").unwrap();
    assert_eq!(output.trim(), "2.5");
}

#[test]
fn test_mod() {
    let output = eval("10 3 mod").unwrap();
    assert_eq!(output.trim(), "1");
}

#[test]
fn test_arithmetic_chain() {
    // (5 + 3) * 2 = 16
    let output = eval("5 3 plus 2 mul").unwrap();
    assert_eq!(output.trim(), "16");
}

#[test]
fn test_pow_integers() {
    let output = eval(r#"2 3 pow"#).unwrap();
    assert_eq!(output.trim(), "8");
}

#[test]
fn test_pow_float_exponent() {
    let output = eval(r#"4 0.5 pow"#).unwrap();
    assert_eq!(output.trim(), "2"); // sqrt(4) = 2
}

#[test]
fn test_pow_negative_exponent() {
    let output = eval(r#"2 -1 pow"#).unwrap();
    assert_eq!(output.trim(), "0.5");
}

#[test]
fn test_sqrt_perfect_square() {
    let output = eval(r#"16 sqrt"#).unwrap();
    assert_eq!(output.trim(), "4");
}

#[test]
fn test_sqrt_non_perfect() {
    let output = eval(r#"2 sqrt"#).unwrap();
    let val: f64 = output.trim().parse().unwrap();
    assert!((val - std::f64::consts::SQRT_2).abs() < 0.0001);
}

#[test]
fn test_sqrt_zero() {
    let output = eval(r#"0 sqrt"#).unwrap();
    assert_eq!(output.trim(), "0");
}

#[test]
fn test_sort_nums_ascending() {
    let output = eval(r#"'[3,1,4,1,5,9,2,6]' from-json sort-nums to-json"#).unwrap();
    assert_eq!(output.trim(), "[1,1,2,3,4,5,6,9]");
}

#[test]
fn test_sort_nums_with_floats() {
    let output = eval(r#"'[3.14,2.71,1.41]' from-json sort-nums to-json"#).unwrap();
    assert_eq!(output.trim(), "[1.41,2.71,3.14]");
}

#[test]
fn test_sort_nums_negative() {
    let output = eval(r#"'[-5,3,-2,0,1]' from-json sort-nums to-json"#).unwrap();
    assert_eq!(output.trim(), "[-5,-2,0,1,3]");
}

#[test]
fn test_sort_nums_empty() {
    let output = eval(r#"'[]' from-json sort-nums to-json"#).unwrap();
    assert_eq!(output.trim(), "[]");
}

#[test]
fn test_sort_nums_single() {
    let output = eval(r#"'[42]' from-json sort-nums to-json"#).unwrap();
    assert_eq!(output.trim(), "[42]");
}

// === Unicode operator alias tests ===

#[test]
fn test_unicode_sum() {
    let output = eval(r#"'[1,2,3,4,5]' from-json Σ"#).unwrap();
    assert_eq!(output.trim(), "15");
}

#[test]
fn test_unicode_product() {
    let output = eval(r#"'[1,2,3,4,5]' from-json Π"#).unwrap();
    assert_eq!(output.trim(), "120");
}

#[test]
fn test_unicode_div() {
    let output = eval("10 2 ÷").unwrap();
    assert_eq!(output.trim(), "5");
}

#[test]
fn test_unicode_mul() {
    let output = eval("4 5 ⋅").unwrap();
    assert_eq!(output.trim(), "20");
}

#[test]
fn test_unicode_sqrt() {
    let output = eval("9 √").unwrap();
    assert_eq!(output.trim(), "3");
}

#[test]
fn test_unicode_nil() {
    let exit_code = eval_exit_code("∅ nil?");
    assert_eq!(exit_code, 0);
}

#[test]
fn test_unicode_ne() {
    let exit_code = eval_exit_code("5 10 ≠");
    assert_eq!(exit_code, 0);
}

#[test]
fn test_unicode_le() {
    let exit_code = eval_exit_code("5 10 ≤");
    assert_eq!(exit_code, 0);
}

#[test]
fn test_unicode_ge() {
    let exit_code = eval_exit_code("10 5 ≥");
    assert_eq!(exit_code, 0);
}

// === i64::MIN / -1 (issue #38) ===

#[test]
fn test_div_int_min_by_minus_one_promotes_to_bigint() {
    let output = eval("-9223372036854775808 -1 div").unwrap();
    assert_eq!(output.trim(), "9223372036854775808");
}

#[test]
fn test_mod_by_minus_one() {
    assert_eq!(eval("-9223372036854775808 -1 mod").unwrap().trim(), "0");
    assert_eq!(eval("7 -1 mod").unwrap().trim(), "0");
    assert_eq!(eval("-7 3 mod").unwrap().trim(), "-1");
}
