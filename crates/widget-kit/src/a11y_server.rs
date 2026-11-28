//! ATSPI delivery for the AccessKit bridge (feature `atspi`,
//! Linux): registers the widget tree on the Linux accessibility bus
//! and pushes updates when assistive technology is active.
//!
//! The accesskit_unix adapter self-hosts its dbus thread; the estate
//! code never touches dbus directly. On machines without assistive
//! tech the adapter idles, so builds and tests stay green everywhere.

use std::sync::{Arc, Mutex, MutexGuard};

use accesskit::{ActionRequest, DeactivationHandler, ActivationHandler, ActionHandler, TreeUpdate};
use accesskit_unix::Adapter;

use crate::{WidgetTree, accesskit_bridge::emit_accesskit_update};

/// Delivers the widget tree to the Linux accessibility bus.
pub struct A11yServer {
    adapter: Adapter,
    state: Arc<Mutex<ServerState>>,
}

struct ServerState {
    initial: Option<TreeUpdate>,
    requests: Vec<ActionRequest>,
}

struct Activation {
    state: Arc<Mutex<ServerState>>,
}

impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let mut guard = lock(&self.state);
        guard.initial.take()
    }
}

struct Action {
    state: Arc<Mutex<ServerState>>,
}

impl ActionHandler for Action {
    fn do_action(&mut self, request: ActionRequest) {
        let mut guard = lock(&self.state);
        guard.requests.push(request);
    }
}

struct Deactivation {
    state: Arc<Mutex<ServerState>>,
}

impl DeactivationHandler for Deactivation {
    fn deactivate_accessibility(&mut self) {
        let mut guard = lock(&self.state);
        guard.initial = None;
    }
}

fn lock(state: &Mutex<ServerState>) -> MutexGuard<'_, ServerState> {
    // A poisoned lock still holds valid data; recovering is better
    // than panicking (panic is denied in this workspace).
    match state.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

impl A11yServer {
    /// New delivery server for an application named `app_name`.
    /// The adapter self-hosts its dbus thread; nothing else is
    /// required to start receiving activation events.
    #[must_use]
    pub fn new(app_name: &str) -> Self {
        let state = Arc::new(Mutex::new(ServerState {
            initial: None,
            requests: Vec::new(),
        }));
        let adapter = Adapter::new(
            Activation {
                state: Arc::clone(&state),
            },
            Action {
                state: Arc::clone(&state),
            },
            Deactivation {
                state: Arc::clone(&state),
            },
        );
        let _ = app_name; // the bus registers the executable name
        Self { adapter, state }
    }

    /// Build the tree update from `tree` and deliver it. When no
    /// assistive technology is active this is a cheap no-op.
    pub fn push(&mut self, tree: &WidgetTree) {
        let update = emit_accesskit_update(tree);
        {
            let mut guard = lock(&self.state);
            guard.initial = Some(update.clone());
        }
        self.adapter.update_if_active(|| update);
    }

    /// Drain action requests that assistive technology sent to the
    /// app (activate, set-focus, ...).
    pub fn take_action_requests(&mut self) -> Vec<ActionRequest> {
        let mut guard = lock(&self.state);
        std::mem::take(&mut guard.requests)
    }

    /// The update queued for the activation handler, if any (oracle
    /// use).
    #[must_use]
    pub fn queued_initial(&self) -> Option<TreeUpdate> {
        let guard = lock(&self.state);
        guard.initial.clone()
    }
}
