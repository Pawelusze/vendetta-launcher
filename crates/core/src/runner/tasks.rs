use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::error::{Error, Failure, Result};
use crate::events::{CoreEvent, EventSink};

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum TaskState {
    Idle,
    Preparing,
    Downloading {
        done: u64,
        total: u64,
    },
    Starting,
    Running {
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
    Failed {
        failure: Failure,
    },
}

impl TaskState {
    pub fn finished(outcome: &Result<()>) -> Self {
        match outcome {
            Ok(()) | Err(Error::Cancelled) => Self::Idle,
            Err(error) => Self::Failed {
                failure: Failure::from(error),
            },
        }
    }
}

enum Claim {
    Task(CancellationToken),
    Edits(u32),
}

pub struct Tasks {
    events: EventSink,
    states: Mutex<HashMap<String, TaskState>>,
    claims: Mutex<HashMap<String, Claim>>,
}

pub struct EditGuard {
    tasks: Arc<Tasks>,
    instance: String,
}

impl Drop for EditGuard {
    fn drop(&mut self) {
        let mut claims = self.tasks.lock_claims();
        if let Some(Claim::Edits(count)) = claims.get_mut(&self.instance) {
            *count -= 1;
            if *count == 0 {
                claims.remove(&self.instance);
            }
        }
    }
}

impl Tasks {
    pub fn new(events: EventSink) -> Self {
        Self {
            events,
            states: Mutex::default(),
            claims: Mutex::default(),
        }
    }

    pub fn states(&self) -> HashMap<String, TaskState> {
        self.lock_states().clone()
    }

    pub fn begin_edit(self: &Arc<Self>, instance: &str) -> Result<EditGuard> {
        match self
            .lock_claims()
            .entry(instance.to_owned())
            .or_insert(Claim::Edits(0))
        {
            Claim::Task(_) => return Err(Error::Busy),
            Claim::Edits(count) => *count += 1,
        }
        Ok(EditGuard {
            tasks: Arc::clone(self),
            instance: instance.to_owned(),
        })
    }

    pub fn ensure_idle(&self, instance: &str) -> Result<()> {
        match self.lock_claims().get(instance) {
            Some(Claim::Task(_)) => Err(Error::Busy),
            _ => Ok(()),
        }
    }

    pub fn cancel(&self, instance: &str) {
        if let Some(Claim::Task(token)) = self.lock_claims().get(instance) {
            token.cancel();
        }
    }

    pub fn forget(&self, instance: &str) {
        self.lock_states().remove(instance);
    }

    pub(super) fn claim(&self, instance: &str) -> Result<CancellationToken> {
        let mut claims = self.lock_claims();
        if claims.contains_key(instance) {
            return Err(Error::Busy);
        }
        let token = CancellationToken::new();
        claims.insert(instance.to_owned(), Claim::Task(token.clone()));
        Ok(token)
    }

    pub(super) fn release(&self, instance: &str) {
        self.lock_claims().remove(instance);
    }

    pub(super) fn report(&self, instance: &str, done: u64, total: u64) {
        self.publish(
            instance,
            &if total == 0 {
                TaskState::Preparing
            } else {
                TaskState::Downloading { done, total }
            },
        );
    }

    pub(super) fn publish(&self, instance: &str, state: &TaskState) {
        {
            let mut states = self.lock_states();
            if matches!(state, TaskState::Idle) {
                states.remove(instance);
            } else {
                states.insert(instance.to_owned(), state.clone());
            }
        }
        (self.events)(CoreEvent::TaskState {
            instance: instance.to_owned(),
            state: state.clone(),
        });
    }

    fn lock_states(&self) -> MutexGuard<'_, HashMap<String, TaskState>> {
        self.states.lock().expect("task states lock")
    }

    fn lock_claims(&self) -> MutexGuard<'_, HashMap<String, Claim>> {
        self.claims.lock().expect("task claims lock")
    }
}
