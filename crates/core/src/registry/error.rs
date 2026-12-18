use super::ApprovalRequest;
use crate::model::ItemId;

#[derive(Debug, thiserror::Error)]
pub enum OpError {
    #[error("input does not match the schema")]
    Input,
    #[error("output could not be encoded")]
    Output,
    #[error("unknown item type `{0}`")]
    UnknownItemType(String),
    #[error("item type `{item_type}` has no field `{field}`")]
    UnknownField { item_type: String, field: String },
    #[error("no item `{}`", .0.0)]
    NotFound(ItemId),
    #[error("`{}` needs approval", .0.op)]
    NeedsApproval(ApprovalRequest),
    #[error("`{op}` is not available to agents")]
    Denied { op: String },
    #[error("nothing at `{0}`")]
    Unresolved(String),
    #[error("`{0}` matches more than one item")]
    Ambiguous(String),
}
