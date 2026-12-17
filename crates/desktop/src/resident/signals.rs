use async_channel::{Receiver, Sender};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wake {
    Show,
    Prompt,
}

/// A single pending show is enough. Closing the channel is a sticky quit,
/// observable even when a show is already queued.
#[derive(Clone)]
pub struct Signals(Sender<Wake>);

impl Signals {
    pub(super) fn new() -> (Self, Receiver<Wake>) {
        let (tx, rx) = async_channel::bounded(1);
        (Self(tx), rx)
    }

    pub(super) fn show(&self) {
        let _ = self.0.force_send(Wake::Show);
    }

    pub fn prompt(&self) {
        // Never replace an explicit request for foreground focus.
        let _ = self.0.try_send(Wake::Prompt);
    }

    pub fn quit(&self) {
        self.0.close();
    }

    pub fn stopping(&self) -> bool {
        self.0.is_closed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_activation_takes_precedence_over_a_background_prompt() {
        let (signals, queue) = Signals::new();
        signals.prompt();
        signals.show();
        signals.prompt();
        assert_eq!(queue.try_recv().unwrap(), Wake::Show);
        assert!(queue.is_empty());
    }

    #[test]
    fn a_flood_of_show_requests_cannot_delay_or_undo_quit() {
        let (signals, queue) = Signals::new();
        for _ in 0..10_000 {
            signals.show();
        }
        assert_eq!(queue.len(), 1);
        signals.quit();
        signals.show();
        signals.quit();
        assert!(queue.is_closed());
        queue.try_recv().unwrap();
        assert!(queue.try_recv().unwrap_err().is_closed());
    }
}
