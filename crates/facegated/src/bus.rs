//! Fan-out of [`Event`]s to `watch` subscribers (the on-screen overlays).
//!
//! Each subscriber has a small bounded queue. A slow subscriber loses events
//! rather than slowing down an authentication attempt, and a vanished one is
//! dropped on the next send.

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};

use facegate_core::ipc::Event;

/// Events queued per subscriber before new ones are dropped.
const QUEUE: usize = 32;
/// Subscriptions one uid may hold at once (each costs a daemon thread).
const PER_UID: usize = 4;

/// Who is watching, decided once when it subscribes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Viewer {
    pub uid: u32,
    /// Login name of `uid`.
    pub name: Option<String>,
    /// A login-screen account (`ui.greeter_users`).
    pub greeter: bool,
}

impl Viewer {
    /// The event as this viewer may see it, or `None` if it is not theirs to see.
    ///
    /// Root and the account itself see everything about it, including the
    /// enrolment preview. A greeter sees authentication progress of every
    /// account, which is what the login screen needs; that carries no images.
    pub fn filter(&self, event: &Event) -> Option<Event> {
        let Some(user) = event.user() else { return Some(event.clone()) };
        let own = self.uid == 0 || self.name.as_deref() == Some(user);
        (own || (self.greeter && !event.is_enroll())).then(|| event.clone())
    }
}

#[derive(Debug)]
struct Subscriber {
    id: u64,
    viewer: Viewer,
    tx: SyncSender<Event>,
}

#[derive(Debug, Default)]
struct State {
    subscribers: Vec<Subscriber>,
    next_id: u64,
}

#[derive(Debug, Default)]
pub struct Bus {
    state: Mutex<State>,
}

/// A live subscription; unsubscribes when dropped.
#[derive(Debug)]
pub struct Subscription<'a> {
    bus: &'a Bus,
    id: u64,
    pub rx: Receiver<Event>,
}

impl Drop for Subscription<'_> {
    fn drop(&mut self) {
        self.bus.lock().subscribers.retain(|s| s.id != self.id);
    }
}

impl Bus {
    /// Add a subscriber, or `None` when its uid already holds [`PER_UID`] subscriptions.
    /// Dropping the [`Subscription`] removes it.
    pub fn subscribe(&self, viewer: Viewer) -> Option<Subscription<'_>> {
        let mut state = self.lock();
        if state.subscribers.iter().filter(|s| s.viewer.uid == viewer.uid).count() >= PER_UID {
            return None;
        }
        let (tx, rx) = sync_channel(QUEUE);
        state.next_id += 1;
        let id = state.next_id;
        state.subscribers.push(Subscriber { id, viewer, tx });
        Some(Subscription { bus: self, id, rx })
    }

    /// Whether anyone is watching `user`'s enrolment (so a preview is worth making).
    pub fn watches_enrolment_of(&self, user: &str) -> bool {
        let probe = Event::EnrollStarted { user: user.to_owned(), client_ui: false };
        self.lock().subscribers.iter().any(|s| s.viewer.filter(&probe).is_some())
    }

    pub fn emit(&self, event: &Event) {
        self.lock().subscribers.retain(|s| match s.viewer.filter(event) {
            None => true,
            Some(e) => !matches!(s.tx.try_send(e), Err(TrySendError::Disconnected(_))),
        });
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facegate_core::ipc::Outcome;

    fn viewer(uid: u32, name: &str, greeter: bool) -> Viewer {
        Viewer { uid, name: Some(name.into()), greeter }
    }

    fn auth(user: &str) -> Event {
        Event::AuthFinished { user: user.into(), outcome: Outcome::Success, message: String::new() }
    }

    fn enroll(user: &str) -> Event {
        Event::EnrollProgress { user: user.into(), done: 1, needed: 8, hint: String::new(), preview: None }
    }

    #[test]
    fn users_see_only_themselves() {
        let ali = viewer(1000, "ali", false);
        assert!(ali.filter(&auth("ali")).is_some());
        assert!(ali.filter(&enroll("ali")).is_some());
        assert!(ali.filter(&auth("bob")).is_none());
        assert!(ali.filter(&enroll("bob")).is_none());
        assert!(viewer(0, "root", false).filter(&enroll("bob")).is_some());
    }

    #[test]
    fn greeters_see_authentication_but_not_enrolment() {
        let greeter = viewer(960, "plasmalogin", true);
        assert!(greeter.filter(&auth("ali")).is_some());
        assert!(greeter.filter(&enroll("ali")).is_none());
        assert!(greeter.filter(&Event::Keepalive).is_some());
    }

    #[test]
    fn delivers_only_what_the_viewer_may_see() {
        let bus = Bus::default();
        let sub = bus.subscribe(viewer(1000, "ali", false)).unwrap();
        assert!(bus.watches_enrolment_of("ali"));
        assert!(!bus.watches_enrolment_of("bob"));
        bus.emit(&auth("bob"));
        bus.emit(&auth("ali"));
        assert_eq!(sub.rx.try_recv().unwrap(), auth("ali"));
        assert!(sub.rx.try_recv().is_err());
    }

    #[test]
    fn limits_and_releases_subscriptions() {
        let bus = Bus::default();
        let subs: Vec<_> = (0..PER_UID).map(|_| bus.subscribe(viewer(1000, "ali", false)).unwrap()).collect();
        assert!(bus.subscribe(viewer(1000, "ali", false)).is_none());
        assert!(bus.subscribe(viewer(1001, "bob", false)).is_some());
        drop(subs);
        assert!(bus.subscribe(viewer(1000, "ali", false)).is_some());
        assert!(!bus.watches_enrolment_of("ali"));
    }
}
