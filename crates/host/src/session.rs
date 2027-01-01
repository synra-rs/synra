//! Presentation state shared by native adapters. These local capabilities stay in the host.
use crate::view::{InvalidView, View};
use std::sync::{Arc, Weak};

#[cfg(test)]
mod tests;

/// Identifies exactly one outstanding read. Closing or refreshing invalidates it.
pub struct ReadTicket(pub(crate) Weak<()>);

/// Captured by the renderer, with no event name supplied by the caller.
#[derive(Clone)]
pub struct Activation {
    publication: Weak<()>,
    node: u32,
}

impl Activation {
    /// Locate the native field. Only the session can authorize this activation.
    pub fn node(&self) -> u32 {
        self.node
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PublicationError {
    Superseded,
    Invalid(InvalidView),
}

#[derive(Default)]
enum State {
    #[default]
    Inactive,
    Reading(Arc<()>),
    Active(Arc<()>),
}

/// The last good snapshot can remain visible while its actions are frozen.
#[derive(Default)]
pub struct ViewSession {
    state: State,
    snapshot: Option<Arc<View>>,
}

impl ViewSession {
    /// Background observations may be superseded by any foreground gesture.
    pub(crate) fn observe(&self) -> Option<ReadTicket> {
        let State::Active(publication) = &self.state else {
            return None;
        };
        Some(ReadTicket(Arc::downgrade(publication)))
    }

    pub(crate) fn current(&self, ticket: &ReadTicket) -> bool {
        matches!(&self.state, State::Active(publication)
            if ticket.0.ptr_eq(&Arc::downgrade(publication)))
    }

    /// Freeze the current publication before starting background work.
    pub fn begin_read(&mut self) -> ReadTicket {
        let request = Arc::new(());
        let ticket = ReadTicket(Arc::downgrade(&request));
        self.state = State::Reading(request);
        ticket
    }

    /// Late results cannot replace a newer snapshot, even across close and reopen.
    pub fn publish(
        &mut self,
        ticket: ReadTicket,
        result: Result<View, InvalidView>,
    ) -> Result<(), PublicationError> {
        self.publish_shared(ticket, result.map(Arc::new))
    }

    pub(crate) fn publish_shared(
        &mut self,
        ticket: ReadTicket,
        result: Result<Arc<View>, InvalidView>,
    ) -> Result<(), PublicationError> {
        let State::Reading(request) = &self.state else {
            return Err(PublicationError::Superseded);
        };
        let publication = ticket
            .0
            .upgrade()
            .filter(|id| Arc::ptr_eq(id, request))
            .ok_or(PublicationError::Superseded)?;
        self.state = State::Inactive;
        self.snapshot = Some(result.map_err(PublicationError::Invalid)?);
        self.state = State::Active(publication);
        Ok(())
    }

    pub fn role(&self, id: u32) -> Option<crate::ViewRole> {
        crate::ViewRole::resolve(self.view()?.component(id)?)
    }

    pub fn view(&self) -> Option<&View> {
        self.snapshot.as_deref()
    }

    /// The host authorizes a native touch surface, never a guest button binding.
    pub fn gesture_activation(&self, node: u32) -> Option<Activation> {
        let State::Active(publication) = &self.state else {
            return None;
        };
        matches!(
            self.view()?.component(node),
            Some(crate::view::Component::GestureSurface { .. })
        )
        .then(|| Activation {
            publication: Arc::downgrade(publication),
            node,
        })
    }

    pub fn activation(&self, node: u32) -> Option<Activation> {
        let State::Active(publication) = &self.state else {
            return None;
        };
        self.view()?.activation(node)?;
        Some(Activation {
            publication: Arc::downgrade(publication),
            node,
        })
    }

    /// Reject callbacks from previous renders before accessing any current editor.
    /// Only take_activation consumes the right to dispatch.
    pub fn accepts(&self, event: &Activation) -> bool {
        matches!(&self.state, State::Active(publication)
            if event.publication.upgrade().is_some_and(|p| Arc::ptr_eq(publication, &p)))
    }

    /// Consume a single publication before dispatch, including when the action fails.
    /// A fresh read is required to resume interaction.
    pub fn take_activation(&mut self, event: &Activation) -> Option<&str> {
        if !self.accepts(event) {
            return None;
        }
        let binding = self.snapshot.as_ref()?.activation(event.node)?;
        self.state = State::Inactive;
        Some(binding)
    }

    /// Permission changes and close must also discard any previously visible data.
    pub fn revoke(&mut self) {
        *self = Self::default();
    }
}
