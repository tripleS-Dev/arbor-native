//! Offline ARBOR model, archive codec, typesetter and local document library.
pub mod archive;
pub mod boxes;
pub mod container;
pub mod edit;
pub mod library;
pub mod mcp;
pub mod media;
pub mod model;
mod page_source;
pub mod render;
pub mod sync;
pub mod templates;

pub fn uid() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn valid_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
