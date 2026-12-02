use super::{
    policy, turn,
    worker::{Message, Worker},
};
use crate::runtime::{RecordKind, WorkerKey};
use serde_json::json;
use std::{
    collections::{BTreeSet, VecDeque},
    sync::Mutex,
    time::Duration,
};
use tokio::{
    sync::oneshot,
    task::JoinHandle,
    time::{Instant, sleep_until, timeout},
};

const MAX_IDLE_PER_KEY: usize = 2;
const MAX_IDLE: usize = 4;
const IDLE_TIMEOUT: Duration = Duration::from_secs(300);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);
pub(super) const MAX_TURNS: u32 = 20;

struct Idle {
    key: WorkerKey,
    wake: oneshot::Sender<oneshot::Sender<Worker>>,
    task: JoinHandle<()>,
}

#[derive(Default)]
pub(super) struct Pool {
    idle: Mutex<VecDeque<Idle>>,
}

impl Pool {
    pub(super) async fn checkout(&self, key: &WorkerKey) -> Option<Worker> {
        loop {
            let idle = {
                let mut entries = self.idle.lock().expect("idle pool lock");
                entries.retain(|idle| !idle.task.is_finished());
                let index = entries.iter().rposition(|idle| &idle.key == key)?;
                entries.remove(index).expect("idle entry")
            };
            let (send, receive) = oneshot::channel();
            if idle.wake.send(send).is_ok()
                && let Ok(worker) = receive.await
            {
                return Some(worker);
            }
        }
    }

    pub(super) fn park(
        &self,
        key: WorkerKey,
        worker: Worker,
        tools: BTreeSet<String>,
        filesystem: bool,
    ) {
        let mut entries = self.idle.lock().expect("idle pool lock");
        entries.retain(|idle| !idle.task.is_finished());
        let same_key = |entry: &&Idle| entry.key == key;
        if entries.iter().filter(same_key).count() >= MAX_IDLE_PER_KEY
            && let Some(index) = entries.iter().position(|entry| entry.key == key)
        {
            entries.remove(index);
        }
        if entries.len() >= MAX_IDLE {
            entries.pop_front();
        }
        let (wake, sleep) = oneshot::channel();
        let deadline = Instant::now() + IDLE_TIMEOUT;
        let task = tokio::spawn(idle_worker(worker, tools, filesystem, sleep, deadline));
        entries.push_back(Idle { key, wake, task });
    }
}

pub(super) async fn unsubscribe(
    worker: &mut Worker,
    thread: &str,
    tools: &BTreeSet<String>,
    filesystem: bool,
    cleanup: Duration,
) -> bool {
    let result = timeout(
        cleanup / 4,
        worker.call("thread/unsubscribe", json!({"threadId":thread})),
    )
    .await;
    matches!(result, Ok(Ok(Ok(reply))) if reply["status"] == "unsubscribed")
        && drain(worker, tools, filesystem)
}

fn unsafe_event(message: &Message, tools: &BTreeSet<String>, filesystem: bool) -> bool {
    if policy::unsafe_message(message, None, filesystem) {
        return true;
    }
    if let Message::Notification { method, params, .. } = message
        && matches!(method.as_str(), "item/started" | "item/completed")
    {
        return matches!(
            turn::tool_record(
                &params["item"],
                method == "item/completed",
                tools,
                filesystem
            ),
            Ok(RecordKind::Violation | RecordKind::Denied { .. }) | Err(_)
        );
    }
    false
}

fn drain(worker: &mut Worker, tools: &BTreeSet<String>, filesystem: bool) -> bool {
    if worker
        .deferred
        .drain(..)
        .any(|message| unsafe_event(&message, tools, filesystem))
    {
        return false;
    }
    loop {
        match worker.buffered() {
            Ok(Some(message)) if !unsafe_event(&message, tools, filesystem) => {}
            Ok(None) => return worker.remote_control_disabled() && worker.input_open(),
            _ => return false,
        }
    }
}

async fn idle_worker(
    mut worker: Worker,
    tools: BTreeSet<String>,
    filesystem: bool,
    mut wake: oneshot::Receiver<oneshot::Sender<Worker>>,
    deadline: Instant,
) {
    loop {
        tokio::select! {
            biased;
            () = sleep_until(deadline) => break,
            request = &mut wake => {
                if let Ok(send) = request
                    && drain(&mut worker, &tools, filesystem)
                {
                    match send.send(worker) {
                        Ok(()) => return,
                        Err(returned) => worker = returned,
                    }
                }
                break;
            }
            message = worker.recv() => {
                if !matches!(message, Ok(Some(message)) if !unsafe_event(&message, &tools, filesystem)) {
                    break;
                }
                tokio::task::consume_budget().await;
            }
        }
    }
    let _ = worker.shutdown(SHUTDOWN_TIMEOUT).await;
}
