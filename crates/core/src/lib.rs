//! Lógica do launcher, sem dependência da interface.

pub mod accounts;
pub mod bedrock;
pub mod bedrock_engine;
pub mod config;
pub mod content;
pub mod crash;
pub mod culprit;
pub mod discord;
pub mod download;
pub mod error;
pub mod files;
pub mod friends;
pub mod install;
pub mod instances;
pub mod keys;
pub mod launch;
pub mod loaders;
pub mod logs;
pub mod modrinth;
pub mod nbt;
pub mod outside;
pub mod paths;
pub mod places;
pub mod runtime;
pub mod screenshots;
pub mod settings;
pub mod skins;
pub mod space;
pub mod update;
pub mod version;
pub mod wardrobe;

pub use error::{Error, Result};
