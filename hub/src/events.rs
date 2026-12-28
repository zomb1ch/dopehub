//! Events emitted by the service layer. The desktop shell translates them
//! into JavaScript callbacks or window operations.

use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcOutcome {
    pub ok: bool,
    pub data: Value,
    pub error: Option<String>,
}

impl RpcOutcome {
    pub fn ok(data: Value) -> Self {
        Self { ok: true, data, error: None }
    }

    pub fn err(message: impl Into<String>) -> Self {
        Self { ok: false, data: Value::Null, error: Some(message.into()) }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum UiEvent {
    #[serde(rename_all = "camelCase")]
    Response { id: u64, payload: RpcOutcome },
    Refresh,
    #[serde(rename_all = "camelCase")]
    Toast {
        title: String,
        body: String,
        level: String,
    },
    #[serde(rename_all = "camelCase")]
    PanelInvalidate { module_id: String },
    #[serde(rename_all = "camelCase")]
    Window { action: String },
    Exit,
}

#[derive(Clone)]
pub struct EventSink {
    emit: Arc<dyn Fn(UiEvent) + Send + Sync>,
}

impl EventSink {
    pub fn new<F>(emit: F) -> Self
    where
        F: Fn(UiEvent) + Send + Sync + 'static,
    {
        Self { emit: Arc::new(emit) }
    }

    pub fn send(&self, event: UiEvent) {
        (self.emit)(event);
    }

    pub fn respond(&self, id: u64, outcome: RpcOutcome) {
        self.send(UiEvent::Response { id, payload: outcome });
    }

    pub fn refresh(&self) {
        self.send(UiEvent::Refresh);
    }

    pub fn toast(&self, level: &str, title: impl Into<String>, body: impl Into<String>) {
        self.send(UiEvent::Toast {
            title: title.into(),
            body: body.into(),
            level: level.to_string(),
        });
    }

    pub fn invalidate_panel(&self, module_id: &str) {
        self.send(UiEvent::PanelInvalidate { module_id: module_id.to_string() });
    }

    pub fn window(&self, action: &str) {
        self.send(UiEvent::Window { action: action.to_string() });
    }

    pub fn request_exit(&self) {
        self.send(UiEvent::Exit);
    }
}
