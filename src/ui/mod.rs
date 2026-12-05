use anyhow::{Context, Result};
use base64::Engine;
use crossterm::event::{Event, EventStream, KeyCode, KeyModifiers};
use futures::StreamExt;
use mcp_tui::{
    browse,
    client::{Catalog, Client},
    config,
    profile::{Profile, Renderer, View, bind},
    render,
    schema::{self, Field},
    security::{Permissions, Policy, clean},
};
use ratatui::{
    DefaultTerminal,
    layout::{Constraint, Layout},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap},
};
use serde_json::{Value, json};
use std::io::{IsTerminal, Write};

mod actions;
mod keybindings;
mod panes;
mod runtime;
mod state;
use panes::draw;
pub(crate) use runtime::run;
use state::*;

fn is_secret(name: &str, schema: &Value) -> bool {
    schema["writeOnly"] == true
        || schema["format"] == "password"
        || ["password", "token", "secret", "api_key"]
            .iter()
            .any(|s| name.to_lowercase().contains(s))
}

#[cfg(test)]
mod tests;
