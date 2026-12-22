pub mod crypto;
pub mod model;
pub mod registry;
pub mod urls;
pub mod wire;

include!(concat!(env!("OUT_DIR"), "/areas.rs"));
