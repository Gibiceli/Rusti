use crate::vm_helpers::val_equals;
use crate::RUSTI_VERSION;
use serde_json::json;

#[test]
fn v047g_val_equals_coerces_bool_to_0_and_1_without_breaking_strings() {
    assert!(RUSTI_VERSION.starts_with("v0.4.7"));
    assert!(val_equals(&json!(true), &json!(1)));
    assert!(val_equals(&json!(true), &json!(1.0)));
    assert!(val_equals(&json!(false), &json!(0)));
    assert!(val_equals(&json!(false), &json!(0.0)));
    assert!(!val_equals(&json!(true), &json!(0)));
    assert!(!val_equals(&json!(false), &json!(1)));
    assert!(val_equals(&json!(true), &json!("true")));
    assert!(!val_equals(&json!(""), &json!(0)));
    assert!(val_equals(&json!(42.0), &json!("42")));
    assert!(val_equals(&json!("abc"), &json!("ABC")));
}

