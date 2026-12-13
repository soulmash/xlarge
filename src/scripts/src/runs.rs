//! How many scripts evaluate at once.
//!
//! Two in one workspace, eight in the process. A run past either waits.
//! A waiter takes its workspace seat first, so one workspace's queue cannot
//! hold every process seat. A run started from inside a run does not take a
//! second seat: the seat it would wait for is the one the caller is sitting in.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Runs evaluating in one workspace.
pub const RUNS_PER_WORKSPACE: usize = 2;
/// Runs evaluating in the process.
pub const RUNS_AT_ONCE: usize = 8;

tokio::task_local! {
    /// Set on the task an action runs in when a script called it. The script
    /// is waiting for that task, and it is sitting in a seat.
    static SEATED: ();
}

/// Run `fut`, an action a script called. A run it starts takes no second seat.
pub(crate) async fn inside_a_run<F: Future>(fut: F) -> F::Output {
    SEATED.scope((), fut).await
}

/// A seat held until the run returns it.
pub struct Seat {
    _workspace: Option<OwnedSemaphorePermit>,
    _total: Option<OwnedSemaphorePermit>,
}

struct Inner {
    total: Arc<Semaphore>,
    workspaces: Mutex<HashMap<String, Arc<Semaphore>>>,
}

/// The queue of seats.
#[derive(Clone)]
pub struct Gate {
    inner: Arc<Inner>,
}

impl Gate {
    /// An empty queue, with the process and per-workspace caps.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                total: Arc::new(Semaphore::new(RUNS_AT_ONCE)),
                workspaces: Mutex::new(HashMap::new()),
            }),
        }
    }

    fn process() -> &'static Gate {
        static GATE: OnceLock<Gate> = OnceLock::new();
        GATE.get_or_init(Gate::new)
    }

    /// Wait until this workspace and the process both have a free seat.
    ///
    /// An action a script called is given an empty seat. Waiting there would
    /// wait for the caller.
    pub async fn enter(&self, workspace: &str) -> Seat {
        if SEATED.try_with(|()| ()).is_ok() {
            return Seat {
                _workspace: None,
                _total: None,
            };
        }
        // The workspace seat first. A waiter blocked on a full workspace must
        // not already be holding a process seat, or one workspace's queue
        // takes all eight and another workspace never starts.
        let local = {
            let mut map = self.inner.workspaces.lock().expect("the run queue");
            map.entry(workspace.to_string())
                .or_insert_with(|| Arc::new(Semaphore::new(RUNS_PER_WORKSPACE)))
                .clone()
        };
        let workspace_seat = local
            .acquire_owned()
            .await
            .expect("the run queue stays open");
        let total = self
            .inner
            .total
            .clone()
            .acquire_owned()
            .await
            .expect("the run queue stays open");
        Seat {
            _workspace: Some(workspace_seat),
            _total: Some(total),
        }
    }
}

/// Take a seat in the process queue.
pub async fn admit(workspace: &str) -> Seat {
    Gate::process().enter(workspace).await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use super::*;

    async fn still_waiting(flag: &AtomicBool) {
        tokio::time::sleep(Duration::from_millis(40)).await;
        assert!(
            !flag.load(Ordering::SeqCst),
            "a queued run started while the seats were full"
        );
    }

    #[tokio::test]
    async fn two_runs_a_workspace_and_eight_in_all_and_the_next_waits() {
        let gate = Gate::new();
        let mut held = Vec::new();
        held.push(gate.enter("one").await);
        held.push(gate.enter("one").await);

        let started = Arc::new(AtomicBool::new(false));
        let flag = started.clone();
        let gate_for_third = gate.clone();
        let third = tokio::spawn(async move {
            let _seat = gate_for_third.enter("one").await;
            flag.store(true, Ordering::SeqCst);
        });
        still_waiting(&started).await;
        drop(held.pop());
        third.await.expect("the queued run");
        assert!(started.load(Ordering::SeqCst));

        while held.len() < RUNS_AT_ONCE {
            let name = format!("w{}", held.len());
            held.push(gate.enter(&name).await);
        }
        let started = Arc::new(AtomicBool::new(false));
        let flag = started.clone();
        let gate_for_ninth = gate.clone();
        let ninth = tokio::spawn(async move {
            let _seat = gate_for_ninth.enter("fresh").await;
            flag.store(true, Ordering::SeqCst);
        });
        still_waiting(&started).await;
        drop(held.pop());
        ninth.await.expect("the queued run");
        assert!(started.load(Ordering::SeqCst));
    }

    /// A script that starts another run does it through an action, and waits
    /// for it. That run must not wait for a seat this one is holding.
    #[tokio::test]
    async fn a_run_started_inside_a_run_does_not_wait_for_a_seat() {
        let gate = Gate::new();
        let mut held = Vec::new();
        for n in 0..RUNS_AT_ONCE {
            held.push(gate.enter(&format!("w{n}")).await);
        }
        tokio::time::timeout(Duration::from_millis(200), inside_a_run(gate.enter("one")))
            .await
            .expect("a nested run does not wait");
        drop(held);
    }

    /// Waiters of one workspace take that workspace's seats, not the process
    /// seats. Two are running for "one" and six more are queued; "two" still
    /// gets a seat.
    #[tokio::test]
    async fn a_workspaces_waiters_leave_a_seat_for_another() {
        let gate = Gate::new();
        let mut held = Vec::new();
        held.push(gate.enter("one").await);
        held.push(gate.enter("one").await);

        let mut waiting = Vec::new();
        for _ in 0..6 {
            let gate = gate.clone();
            let started = Arc::new(AtomicBool::new(false));
            let flag = started.clone();
            let task = tokio::spawn(async move {
                let _seat = gate.enter("one").await;
                flag.store(true, Ordering::SeqCst);
            });
            waiting.push((task, started));
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
        for (_, started) in &waiting {
            assert!(!started.load(Ordering::SeqCst), "a waiter started");
        }
        let free = gate.inner.total.available_permits();
        assert!(
            free > 0,
            "waiters of one workspace hold every process seat ({free} left)"
        );
        tokio::time::timeout(Duration::from_millis(200), gate.enter("two"))
            .await
            .expect("another workspace still gets a seat");
        for (task, _) in waiting {
            task.abort();
        }
        drop(held);
    }
}
