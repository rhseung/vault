mod address;
mod approval;
mod describe;
mod env;
mod error;
mod field_kind;
mod fill_kind;
mod item_type;
mod op;
mod policy;
mod shell_plugin;

pub use address::{Address, AddressError};
pub use approval::ApprovalRequest;
pub use describe::{describe, describe_op};
pub use env::{Caller, Entropy, Env};
pub use error::OpError;
pub use field_kind::{FieldKind, MergeRule};
pub use fill_kind::FillKindSpec;
pub use item_type::{FieldSpec, ItemTypeSpec, SectionSpec, Text};
pub use op::{Access, Change, OpKind, OpSpec, Outcome, decode_input};
pub use policy::AgentPolicy;
pub use shell_plugin::{PluginEnvSpec, PluginFileSpec, ShellPluginSpec};

pub use crate::model::Effect;

mod catalog {
    include!(concat!(env!("OUT_DIR"), "/catalog.rs"));
}

pub fn ops() -> &'static [&'static OpSpec] {
    crate::OPS
}

pub fn op(id: &str) -> Option<&'static OpSpec> {
    crate::OPS.iter().copied().find(|spec| spec.id == id)
}

pub fn item_types() -> &'static [ItemTypeSpec] {
    catalog::ITEM_TYPES
}

pub fn item_type(id: &str) -> Option<&'static ItemTypeSpec> {
    catalog::ITEM_TYPES.iter().find(|t| t.id == id)
}

pub fn fill_kinds() -> &'static [FillKindSpec] {
    catalog::FILL_KINDS
}

pub fn shell_plugins() -> &'static [ShellPluginSpec] {
    catalog::SHELL_PLUGINS
}

pub fn shell_plugin(id: &str) -> Option<&'static ShellPluginSpec> {
    catalog::SHELL_PLUGINS.iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    #[test]
    fn op_ids_are_unique() {
        let ids: BTreeSet<_> = super::ops().iter().map(|op| op.id).collect();
        assert_eq!(ids.len(), super::ops().len());
    }

    #[test]
    fn catalog_is_loaded() {
        assert!(super::item_type("login").is_some());
        assert!(super::fill_kinds().iter().any(|k| k.id == "current-password"));
    }
}
