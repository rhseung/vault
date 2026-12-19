pub mod choose;
pub mod classify;
pub mod keypad;
pub mod matching;
pub mod password;
pub mod rules;
pub mod save;
pub mod split;
mod text;
pub mod urls;

pub use choose::{Choice, choose};
pub use classify::{FieldHints, Guess, Source, classify, classify_form};
pub use keypad::virtual_keypad;
pub use matching::{Candidate, Confidence, ItemField, candidates, suggest_fill};
pub use rules::{Learn, Learned, Picked, after_fill, signature};
pub use save::{FormKind, SaveOffer, Saved, Submission, decide};
pub use split::{Fill, Group, Slot, groups, parts};
pub use urls::{Entry, Lookalike, Resemblance, Strength, UrlMatch, lookalike, rank};
