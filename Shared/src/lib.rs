//! Profile identity, validation and Bed Wars statistics shared by the dashboard and service.
#![allow(non_snake_case)]
#[cfg(feature = "sessions")]
pub mod Library;
#[cfg(feature = "sessions")]
pub mod Sessions;
pub mod Stats;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Identity {
    pub Name: String,
    pub Id: String,
}

pub fn Username(S: &str) -> bool {
    (1..=16).contains(&S.len()) && S.bytes().all(|C| C.is_ascii_alphanumeric() || C == b'_')
}
pub fn PublicId(S: &str) -> bool {
    S.len() == 32 && S.bytes().all(|C| C.is_ascii_hexdigit())
}
