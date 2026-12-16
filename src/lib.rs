//! dished – self-hosted meal planner: recipe library, weekly dinner plan,
//! wishes and shopping list.

#[macro_use]
pub mod db;

pub mod app;
pub mod auth;
pub mod config;
pub mod error;
pub mod images;
pub mod import;
pub mod mcp;
pub mod planning;
pub mod shopping;
pub mod units;
pub mod util;
pub mod web;
