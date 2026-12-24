//! Runs the production broker/models without loading Tauri or DuckDB.
//! Only the unused desktop adapter and application error wrapper are substituted.
#![allow(dead_code)]

extern crate self as tauri;

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::time::Duration;

use broker::{ApplicationCommandEventEmitter, McpCancellationToken, McpCommandBroker};
use models::mcp::*;
use serde_json::{json, Value};
use tokio::sync::mpsc;

pub mod error {
    #[derive(Debug, thiserror::Error)]
    pub enum AppError {
        #[error("{0}")]
        Database(String),
        #[error("{0}")]
        Busy(String),
        #[error("{0}")]
        InvalidParam(String),
        #[error("{0}")]
        Cancelled(String),
        #[error("{0}")]
        FileIO(String),
        #[error("{}", .0.message)]
        ApplicationCommand(crate::models::mcp::McpCommandError),
    }
}

pub mod models {
    pub mod mcp {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../src-tauri/src/models/mcp.rs"
        ));
    }
}

mod broker {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../src-tauri/src/mcp/broker.rs"
    ));
}

#[derive(Clone)]
pub struct AppHandle;
pub struct App;
pub trait Emitter {
    fn emit<T>(&self, _: &str, _: T) -> Result<(), std::io::Error> {
        panic!("desktop adapter is outside this contract harness")
    }
}
impl Emitter for AppHandle {}
pub trait Manager {
    fn state<T>(&self) -> &T {
        panic!("desktop adapter is outside this contract harness")
    }
}
impl Manager for App {}
impl App {
    pub fn handle(&self) -> &AppHandle {
        panic!("desktop adapter is outside this contract harness")
    }
}
pub mod state {
    pub struct AppState {
        pub mcp_command_broker: crate::broker::McpCommandBroker,
    }
}

fn emit(value: Value) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{value}").expect("write broker contract event");
    out.flush().expect("flush broker contract event");
}

#[derive(Clone)]
struct ContractEmitter;
impl ApplicationCommandEventEmitter for ContractEmitter {
    fn emit_application_command_request(
        &self,
        event: ApplicationCommandRequestEvent,
    ) -> Result<(), error::AppError> {
        emit(json!({"event": "application-command-request", "payload": event}));
        Ok(())
    }
    fn emit_application_command_cancel(&self, request_id: String) -> Result<(), error::AppError> {
        emit(json!({"event": "application-command-cancel", "payload": {"requestId": request_id}}));
        Ok(())
    }
}

#[tokio::main]
async fn main() {
    let broker = McpCommandBroker::with_emitter(
        ContractEmitter,
        McpCommandBrokerConfig {
            commit_grace_timeout_ms: 750,
            ..Default::default()
        },
    );
    broker
        .register_dispatcher()
        .expect("register contract dispatcher");
    let (tx, mut rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            if tx
                .send(line.expect("read broker contract request"))
                .is_err()
            {
                break;
            }
        }
    });
    let mut cancellations = HashMap::new();
    while let Some(line) = rx.recv().await {
        let value: Value = serde_json::from_str(&line).expect("parse broker contract request");
        match value["kind"].as_str().expect("request kind") {
            "dispatch" => {
                let id = value["id"].as_str().expect("request id").to_string();
                let token = McpCancellationToken::new();
                cancellations.insert(id.clone(), token.clone());
                let broker = broker.clone();
                tokio::spawn(async move {
                    let (progress_tx, _rx) = mpsc::unbounded_channel();
                    let result = broker
                        .dispatch_with_request_id(
                            id.clone(),
                            serde_json::from_value(value["command"].clone()).expect("command"),
                            Duration::from_millis(value["timeoutMs"].as_u64().expect("timeout")),
                            progress_tx,
                            token,
                        )
                        .await;
                    match result {
                        Ok(response) => {
                            emit(json!({"event": "result", "id": id, "response": response}))
                        }
                        Err(error) => {
                            let code = match &error {
                                error::AppError::ApplicationCommand(error) => error.code.as_str(),
                                error::AppError::Cancelled(_) => "cancelled",
                                _ => "broker_error",
                            };
                            emit(
                                json!({"event": "result", "id": id, "error": {"code": code, "message": error.to_string()}}),
                            );
                        }
                    }
                });
            }
            "cancel" => cancellations
                .get(value["id"].as_str().expect("cancel id"))
                .expect("dispatched request")
                .cancel(),
            "progress" => {
                broker
                    .record_progress(
                        serde_json::from_value(value["update"].clone()).expect("progress"),
                    )
                    .expect("record progress");
            }
            "complete" => {
                broker
                    .complete_application_command(
                        serde_json::from_value(value["update"].clone()).expect("completion"),
                    )
                    .expect("complete request");
            }
            "unregister" => broker
                .unregister_dispatcher()
                .expect("unregister dispatcher"),
            "stop" => break,
            kind => panic!("unknown broker contract request: {kind}"),
        }
    }
}
