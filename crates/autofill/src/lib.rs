pub mod classify;
pub mod matching;
pub mod password;
mod text;

pub use classify::{FieldHints, Guess, Source, classify, classify_form};
pub use matching::{Candidate, Confidence, ItemField, candidates, suggest_fill};
