#![allow(dead_code)]

// Exercise the exact connector contract without loading the desktop runtime.
#[path = "../src/models/data_link.rs"]
pub mod data_link;

mod models {
    pub use crate::data_link;
}

#[path = "../src/connectors/postgres_query.rs"]
mod postgres_query;
