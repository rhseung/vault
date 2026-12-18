use serde_json::{Value, json};

use super::OpSpec;

pub fn describe_op(spec: &OpSpec) -> Value {
    json!({
        "id": spec.id,
        "summary": spec.summary,
        "kind": spec.kind,
        "access": spec.access,
        "input": (spec.input_schema)(),
        "output": (spec.output_schema)(),
    })
}

pub fn describe() -> Value {
    json!({
        "ops": super::ops().iter().map(|spec| describe_op(spec)).collect::<Vec<_>>(),
        "item_types": super::item_types(),
        "fill_kinds": super::fill_kinds(),
    })
}
