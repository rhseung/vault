pub mod classify;
pub mod matching;
pub mod password;
pub mod save;
mod text;
pub mod urls;

pub use classify::{FieldHints, Guess, Source, classify, classify_form};
pub use matching::{Candidate, Confidence, ItemField, candidates, suggest_fill};
pub use save::{FormKind, SaveOffer, Saved, Submission, decide};
pub use urls::{Entry, Lookalike, Resemblance, Strength, UrlMatch, lookalike, rank};
