//! Links share the desktop admission rules. Provider grants expire without being read.
use super::{Intent, RequestId};
use crate::opening::{Inbox, Open, VALID_MS};
use gpui::{App, Global};
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

pub(crate) struct Links(pub Arc<Inbox>);
impl Global for Links {}

type Entries = VecDeque<(RequestId, Intent, Instant)>;

#[derive(Default)]
pub(super) struct Pending(pub(super) Entries);
impl Global for Pending {}

impl Pending {
    fn current(&mut self) -> &mut Entries {
        while self
            .0
            .front()
            .is_some_and(|(_, _, at)| *at <= Instant::now())
        {
            self.0.pop_front();
        }
        &mut self.0
    }

    pub(super) fn visible(&self) -> Option<&Entries> {
        (self.0.front()?.2 > Instant::now()).then_some(&self.0)
    }

    pub(super) fn consume(&mut self, id: RequestId) -> Option<Intent> {
        if self.current().front()?.0 != id {
            return None;
        }
        self.0.pop_front().map(|(_, item, _)| item)
    }

    fn append(&mut self, mut items: Vec<Intent>, deadline: Instant) {
        if self.current().len() + items.len() > 8 {
            if self
                .0
                .iter()
                .any(|(_, item, _)| matches!(item, Intent::Invalid))
            {
                return;
            }
            items = vec![Intent::Invalid];
        }
        for item in items {
            self.0.push_back((RequestId::new(), item, deadline));
        }
    }
}

type Batch = (Instant, Vec<Intent>);
#[derive(Clone)]
pub struct Sender(async_channel::Sender<Batch>);
pub struct Receiver(async_channel::Receiver<Batch>);

impl Sender {
    pub fn send(&self, batch: Vec<Intent>) -> bool {
        (1..=8).contains(&batch.len()) && self.0.try_send((Instant::now(), batch)).is_ok()
    }
}

pub fn channel() -> (Sender, Receiver) {
    let (tx, rx) = async_channel::bounded(8);
    (Sender(tx), Receiver(rx))
}

pub fn listen(cx: &mut App, receiver: &Receiver) {
    let rx = receiver.0.clone();
    cx.spawn(async move |cx| {
        while let Ok((created, batch)) = rx.recv().await {
            cx.update(|cx| {
                let deadline = created + Duration::from_millis(VALID_MS);
                if deadline <= Instant::now() {
                    return;
                }
                let mut imports = Vec::new();
                for item in batch {
                    let link = match item {
                        Intent::Link(raw) if Open::is_link(raw.as_ref()) => {
                            Open::argument(raw.as_ref()).ok()
                        }
                        Intent::Link(_) => None,
                        Intent::Text(body) => Some(Open::shared_text(body)),
                        other => {
                            imports.push(other);
                            continue;
                        }
                    };
                    if !link.is_some_and(|open| {
                        cx.try_global::<Links>()
                            .is_some_and(|links| links.0.admit(open).is_ok())
                    }) {
                        imports.push(Intent::Invalid);
                    }
                }
                if !imports.is_empty() {
                    cx.default_global::<Pending>().append(imports, deadline);
                    let timer = cx
                        .background_executor()
                        .timer(deadline.saturating_duration_since(Instant::now()));
                    cx.spawn(async move |cx| {
                        timer.await;
                        cx.update(|cx| {
                            cx.global_mut::<Pending>().current();
                            cx.refresh_windows();
                        });
                    })
                    .detach();
                }
                cx.refresh_windows();
            });
        }
    })
    .detach();
}

#[test]
fn expired_grant_is_dropped_without_reading_or_consuming_its_successor() {
    let mut pending = Pending::default();
    let now = Instant::now();
    pending.append(
        vec![Intent::Install(Box::new(|| panic!("must not read")))],
        now,
    );
    let expired = pending.0.front().unwrap().0;
    pending.append(vec![Intent::Invalid], now + Duration::from_secs(60));
    assert!(pending.consume(expired).is_none());
    let current = pending.visible().unwrap().front().unwrap().0;
    assert!(matches!(pending.consume(current), Some(Intent::Invalid)));
    assert!(pending.visible().is_none());
}
