use super::policy::{FILESYSTEM_SERVER, resource_allowed};
use crate::{Diagnostic, FinalStatus, ToolStatus, connector::ConnectorEventKind};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, VecDeque};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Phase {
    Answer,
    Commentary,
}

#[derive(Default)]
struct Item {
    phase: Option<Phase>,
    explicit: Option<&'static str>,
    text: String,
    completed: bool,
}

impl Item {
    fn phase(&mut self, value: &Value) -> Result<(), Diagnostic> {
        let (phase, explicit) = match value.as_str() {
            Some("commentary") => (Phase::Commentary, "commentary"),
            Some("partial_answer") => (Phase::Answer, "partial_answer"),
            Some("final_answer") => (Phase::Answer, "final_answer"),
            None if value.is_null() => return Ok(()),
            _ => return Err(Diagnostic::InvalidTerminal),
        };
        if self.explicit.is_some_and(|previous| previous != explicit) {
            return Err(Diagnostic::InvalidTerminal);
        }
        self.phase = Some(phase);
        self.explicit = Some(explicit);
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Items {
    items: HashMap<String, Item>,
    pending: VecDeque<(String, String)>,
}

impl Items {
    pub(super) fn delta(
        &mut self,
        params: &Value,
        ready: &mut VecDeque<ConnectorEventKind>,
    ) -> Result<(), Diagnostic> {
        let id = identifier(&params["itemId"])?;
        let delta = params["delta"]
            .as_str()
            .ok_or(Diagnostic::InvalidTerminal)?;
        let item = self.items.entry(id.to_owned()).or_default();
        if item.completed {
            return Err(Diagnostic::InvalidTerminal);
        }
        item.phase(&params["phase"])?;
        item.text.push_str(delta);
        if !delta.is_empty() {
            self.pending.push_back((id.to_owned(), delta.to_owned()));
        }
        self.flush(ready);
        Ok(())
    }

    pub(super) fn message(
        &mut self,
        params: &Value,
        completed: bool,
        structured: bool,
        ready: &mut VecDeque<ConnectorEventKind>,
    ) -> Result<(), Diagnostic> {
        let id = identifier(&params["id"])?;
        let item = self.items.entry(id.to_owned()).or_default();
        if item.completed {
            return Err(Diagnostic::InvalidTerminal);
        }
        item.phase(&params["phase"])?;
        if completed {
            let text = params["text"].as_str().ok_or(Diagnostic::InvalidTerminal)?;
            if !structured && !item.text.is_empty() && item.text != text {
                return Err(Diagnostic::InvalidTerminal);
            }
            if item.text.is_empty() && !text.is_empty() {
                self.pending.push_back((id.to_owned(), text.to_owned()));
            }
            if structured {
                item.text.clear();
                item.text.push_str(text);
            }
            item.completed = true;
            item.phase.get_or_insert(Phase::Answer);
        }
        self.flush(ready);
        Ok(())
    }

    fn flush(&mut self, ready: &mut VecDeque<ConnectorEventKind>) {
        while let Some((id, _)) = self.pending.front() {
            let Some(phase) = self.items[id].phase else {
                break;
            };
            let (_, text) = self.pending.pop_front().expect("checked pending text");
            ready.push_back(match phase {
                Phase::Answer => ConnectorEventKind::Text(text),
                Phase::Commentary => ConnectorEventKind::Progress,
            });
        }
    }

    pub(super) fn structured(&self) -> Option<Value> {
        let choice = |phase| {
            let mut items = self.items.values().filter(|item| {
                item.completed && item.phase == Some(Phase::Answer) && item.explicit == phase
            });
            (items.next(), items.next().is_some())
        };
        let item = match choice(Some("final_answer")) {
            (Some(item), false) => item,
            (None, false) => match choice(None) {
                (Some(item), false) => item,
                _ => return None,
            },
            _ => return None,
        };
        serde_json::from_str(&item.text).ok()
    }

    pub(super) fn finished(&self) -> bool {
        self.pending.is_empty()
            && self
                .items
                .values()
                .all(|item| item.completed || item.phase == Some(Phase::Commentary))
    }
}

fn identifier(value: &Value) -> Result<&str, Diagnostic> {
    value
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or(Diagnostic::InvalidTerminal)
}

pub(super) fn tool_record(
    item: &Value,
    completed: bool,
    allowed: &BTreeSet<String>,
    filesystem: bool,
) -> Result<ConnectorEventKind, Diagnostic> {
    let (name, succeeded) = match item["type"].as_str() {
        Some("mcpToolCall") => {
            let Some(server) = item["server"].as_str().filter(|server| !server.is_empty()) else {
                return Ok(ConnectorEventKind::Violation);
            };
            let name = identifier(&item["tool"])?;
            if filesystem && resource_allowed(server, name) {
                return Ok(ConnectorEventKind::Progress);
            }
            if !filesystem || server != FILESYSTEM_SERVER {
                return Ok(ConnectorEventKind::Violation);
            }
            (
                name,
                match item["status"].as_str() {
                    Some("completed") => Some(true),
                    Some("failed") => Some(false),
                    _ => None,
                },
            )
        }
        Some("webSearch") => ("web_search", None),
        Some(
            "commandExecution"
            | "fileChange"
            | "collabAgentToolCall"
            | "subAgentActivity"
            | "dynamicToolCall"
            | "imageGeneration"
            | "imageView"
            | "sleep",
        ) => return Ok(ConnectorEventKind::Violation),
        Some(_) => return Ok(ConnectorEventKind::Progress),
        None => return Err(Diagnostic::InvalidTerminal),
    };
    if !allowed.contains(name) {
        return Ok(ConnectorEventKind::Violation);
    }
    Ok(ConnectorEventKind::Tool {
        name: name.to_owned(),
        status: if completed {
            ToolStatus::Finished { succeeded }
        } else {
            ToolStatus::Started
        },
    })
}

pub(super) fn terminal(turn: &Value) -> Result<(FinalStatus, Option<Diagnostic>), Diagnostic> {
    use FinalStatus::{Cancelled, Completed, Failed, Refused};
    Ok(match turn["status"].as_str() {
        Some("completed") => (Completed, None),
        Some("interrupted") => (Cancelled, None),
        Some("failed") => {
            let info = &turn["error"]["codexErrorInfo"];
            let code = info.as_str().or_else(|| {
                let object = info.as_object()?;
                (object.len() == 1).then(|| object.keys().next().expect("one key").as_str())
            });
            match code {
                Some("usageLimitExceeded" | "rateLimitExceeded") => {
                    (Failed, Some(Diagnostic::RateLimited))
                }
                Some("unauthorized") => (Failed, Some(Diagnostic::AuthenticationFailed)),
                Some("modelNotFound") => (Failed, Some(Diagnostic::ModelUnavailable)),
                Some("cyberPolicy" | "bioPolicy" | "misalignmentPolicyViolation") => {
                    (Refused, None)
                }
                _ => (Failed, None),
            }
        }
        _ => return Err(Diagnostic::InvalidTerminal),
    })
}
