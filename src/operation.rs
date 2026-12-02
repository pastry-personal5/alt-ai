use crate::{CancelReport, Event, EventStreamTaken, Outcome};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
use tokio::sync::{Notify, watch};

/// A submitted operation with independent event and final-result delivery.
pub struct Operation {
    pub(crate) delivery: Arc<Delivery>,
    pub(crate) result: watch::Receiver<Option<Arc<Outcome>>>,
    pub(crate) stop: watch::Sender<bool>,
}

impl Operation {
    /// Claims the single provisional event stream.
    pub fn events(&self) -> Result<EventStream, EventStreamTaken> {
        let mut state = self.delivery.state.lock().expect("delivery lock");
        if state.claimed {
            return Err(EventStreamTaken);
        }
        state.claimed = true;
        Ok(EventStream {
            delivery: Arc::clone(&self.delivery),
        })
    }

    /// Requests cancellation and waits for its final reconciliation.
    pub async fn cancel(&self) -> CancelReport {
        self.stop.send_replace(true);
        CancelReport {
            status: self.result().await.status,
        }
    }

    /// Waits for the final outcome, including failures and uncertain outcomes.
    pub async fn result(&self) -> Outcome {
        let mut result = self.result.clone();
        let result = result
            .wait_for(Option::is_some)
            .await
            .expect("operation supervisor dropped without publishing an outcome");
        result.as_ref().expect("published outcome").as_ref().clone()
    }
}

/// Single consumer of ordered provisional events.
pub struct EventStream {
    delivery: Arc<Delivery>,
}

impl EventStream {
    /// Waits for the next buffered event or returns `None` when delivery ends.
    pub async fn recv(&mut self) -> Option<Event> {
        loop {
            let wake = self.delivery.wake.notified();
            {
                let mut state = self.delivery.state.lock().expect("delivery lock");
                if let Some(event) = state.events.pop_front() {
                    state.bytes -= event_bytes(&event);
                    return Some(event);
                }
                if state.closed {
                    return None;
                }
            }
            wake.await;
        }
    }
}

impl Drop for EventStream {
    fn drop(&mut self) {
        let mut state = self.delivery.state.lock().expect("delivery lock");
        state.closed = true;
        state.events.clear();
        state.bytes = 0;
    }
}

pub(crate) struct Delivery {
    state: Mutex<State>,
    wake: Notify,
    count_limit: usize,
    byte_limit: usize,
}

#[derive(Default)]
struct State {
    events: VecDeque<Event>,
    bytes: usize,
    claimed: bool,
    closed: bool,
}

fn event_bytes(event: &Event) -> usize {
    match event {
        Event::Text(text) => text.len(),
        Event::Tool { name, .. } => name.len(),
        Event::Progress => 0,
    }
}

impl Delivery {
    pub(crate) fn new(count_limit: usize, byte_limit: usize) -> Self {
        Self {
            state: Mutex::new(State::default()),
            wake: Notify::new(),
            count_limit,
            byte_limit,
        }
    }

    /// Returns true only on the transition to overflow.
    pub(crate) fn push(&self, event: Event) -> bool {
        let mut state = self.state.lock().expect("delivery lock");
        if state.closed {
            return false;
        }
        let coalesce = matches!(
            (&event, state.events.back()),
            (Event::Text(_), Some(Event::Text(_))) | (Event::Progress, Some(Event::Progress))
        );
        let bytes = state.bytes.saturating_add(event_bytes(&event));
        if bytes > self.byte_limit || (!coalesce && state.events.len() >= self.count_limit) {
            state.closed = true;
            self.wake.notify_one();
            return true;
        }
        state.bytes = bytes;
        if let (Event::Text(next), Some(Event::Text(previous))) = (&event, state.events.back_mut())
        {
            previous.push_str(next);
        } else if !coalesce {
            state.events.push_back(event);
        }
        self.wake.notify_one();
        false
    }

    pub(crate) fn close(&self) {
        self.state.lock().expect("delivery lock").closed = true;
        self.wake.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn merges_progress_at_capacity_and_preserves_event_order() {
        let delivery = Arc::new(Delivery::new(3, 4));
        for event in [
            Event::Progress,
            Event::Progress,
            Event::Text("a".into()),
            Event::Text("b".into()),
            Event::Progress,
            Event::Progress,
        ] {
            assert!(!delivery.push(event));
        }
        assert!(delivery.push(Event::Text("c".into())));
        let mut stream = EventStream { delivery };
        assert_eq!(stream.recv().await, Some(Event::Progress));
        assert_eq!(stream.recv().await, Some(Event::Text("ab".into())));
        assert_eq!(stream.recv().await, Some(Event::Progress));
        assert_eq!(stream.recv().await, None);
    }

    #[tokio::test]
    async fn keeps_tool_events_separate_and_bounded() {
        let started = || Event::Tool {
            name: "Read".into(),
            status: crate::ToolStatus::Started,
        };
        let delivery = Arc::new(Delivery::new(3, 8));
        for event in [started(), started(), Event::Progress] {
            assert!(!delivery.push(event));
        }
        let mut stream = EventStream { delivery };
        assert_eq!(stream.recv().await, Some(started()));
        assert_eq!(stream.recv().await, Some(started()));
        assert_eq!(stream.recv().await, Some(Event::Progress));

        assert!(Delivery::new(3, 3).push(started()));
        assert!(format!("{:?}", started()).contains("Read"));
        let text = format!("{:?}", Event::Text("PRIVATE_TEXT".into()));
        assert!(!text.contains("PRIVATE_TEXT"));
    }
}
