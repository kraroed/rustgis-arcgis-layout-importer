use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::{self, BufRead, Write},
};

#[derive(Debug, Deserialize)]
pub struct Request {
    #[serde(default = "one")]
    pub abi: u32,
    pub kind: String,
    pub id: String,
    #[serde(default)]
    pub params: Value,
    #[serde(default)]
    pub layers: HashMap<String, Value>,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub panel: Value,
}

fn one() -> u32 {
    1
}

impl Request {
    pub fn text(&self, name: &str) -> Result<String> {
        match self.params.get(name).and_then(Value::as_str).map(str::trim) {
            Some(value) if !value.is_empty() => Ok(value.to_string()),
            _ => Err(anyhow!("missing parameter '{name}'")),
        }
    }
}

pub fn read_request() -> Result<Request> {
    let mut input = String::new();
    io::stdin()
        .lock()
        .read_line(&mut input)
        .context("reading the request")?;
    serde_json::from_str(&input).context("parsing the request")
}

fn send(value: &Value) {
    let mut output = io::stdout().lock();
    let _ = writeln!(output, "{value}");
    let _ = output.flush();
}

pub fn finish(result: Result<Value>) {
    match result {
        Ok(value) => send(&json!({ "ok": value })),
        Err(error) => send(&json!({ "error": format!("{error:#}") })),
    }
}
