//! Only fixture IDs reach the journal. Never include editor values or key text.
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Button,
    Select,
    Dialog,
    Input,
    Mixed,
}

impl Case {
    pub const ALL: [Self; 5] = [
        Self::Button,
        Self::Select,
        Self::Dialog,
        Self::Input,
        Self::Mixed,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Button => "BTN-01",
            Self::Select => "SEL-01",
            Self::Dialog => "DLG-01",
            Self::Input => "INP-01",
            Self::Mixed => "MIX-01",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modal {
    Search,
    Pair,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Register,
    Save,
    Send,
    Succeed,
    Fail,
    Timeout,
    Late,
    Revoke,
    Toggle,
    Pick(char),
    Reorder,
    Offline,
    Pair,
    CloseSearch,
    Reject,
    Accept,
    Snapshot,
}

pub struct Scenario {
    pub case: Case,
    pub pending: Option<usize>,
    pub requests: Vec<(usize, Option<char>)>,
    pub callbacks: usize,
    pub revoked: bool,
    pub approvals: usize,
    pub modal: Option<Modal>,
    pub search_open: bool,
    pub open: bool,
    pub order: Vec<char>,
    pub selected: char,
    pub preview: Option<char>,
    pub events: VecDeque<String>,
    pub saved: String,
    pub failed: bool,
    revision: usize,
    serial: usize,
}

impl Scenario {
    pub fn new(case: Case) -> Self {
        Self {
            case,
            pending: None,
            requests: vec![],
            callbacks: 0,
            revoked: false,
            approvals: 0,
            modal: (case == Case::Dialog).then_some(Modal::Search),
            search_open: case == Case::Dialog,
            open: false,
            order: vec!['A', 'B', 'C'],
            selected: if case == Case::Mixed { 'B' } else { 'A' },
            preview: None,
            events: VecDeque::new(),
            saved: "Desk".into(),
            failed: false,
            revision: 1,
            serial: 0,
        }
    }

    pub fn record(&mut self, event: impl AsRef<str>) {
        self.serial += 1;
        self.events
            .push_front(format!("{:02}   {}", self.serial, event.as_ref()));
        self.events.truncate(32);
    }

    pub fn change_open(&mut self, open: bool) {
        self.open = open && self.modal.is_none() && !self.revoked;
        self.preview = self
            .open
            .then_some(self.selected)
            .filter(|id| self.order.contains(id));
        self.record(if self.open {
            "list opened"
        } else {
            "list closed"
        });
    }

    pub fn step(&mut self, backwards: bool) {
        if !self.open || self.order.is_empty() {
            return;
        }
        let len = self.order.len();
        let i = self.order.iter().position(|id| Some(*id) == self.preview);
        let next = if backwards {
            (i.unwrap_or(0) + len - 1) % len
        } else {
            i.map_or(0, |i| (i + 1) % len)
        };
        let id = self.order[next];
        self.preview = Some(id);
        self.record(format!("preview {id}"));
    }

    pub fn choose(&mut self, id: Option<char>) {
        if self.open
            && !self.revoked
            && self.modal.is_none()
            && let Some(id) = id.filter(|id| self.order.contains(id))
        {
            self.selected = id;
            self.record(format!("selected {id}"));
            self.change_open(false);
        }
    }

    pub fn disabled(&self) -> bool {
        self.revoked
            || self.pending.is_some()
            || self.modal.is_some()
            || (self.case == Case::Mixed && (!self.order.contains(&self.selected) || self.open))
    }

    fn reply(&mut self, id: usize, failed: bool) {
        if self.pending != Some(id) {
            self.record(format!("ignored reply #{id}"));
            return;
        }
        self.pending = None;
        self.failed = failed;
        self.record(format!("{} #{id}", if failed { "failed" } else { "ok" }));
    }

    pub fn publish(&mut self, revision: usize, value: &str, draft: Option<&str>) {
        if revision <= self.revision {
            self.record("older revision ignored");
            return;
        }
        if draft != Some(self.saved.as_str()) {
            self.record("editing conflict");
            return;
        }
        self.revision = revision;
        self.saved = value.into();
        self.record("revision accepted");
    }

    pub fn apply(&mut self, cmd: Command, draft: Option<String>) {
        use Command::*;
        self.record(format!("{cmd:?}"));
        match cmd {
            Register | Send | Save => {
                self.callbacks += 1;
                if self.disabled() {
                    return;
                }
                if cmd == Save {
                    let Some(value) = draft
                        .filter(|v| !v.is_empty() && v != &self.saved && v.chars().count() <= 32)
                    else {
                        return;
                    };
                    self.revision += 1;
                    self.saved = value;
                }
                let id = self.requests.len() + 1;
                let target = (cmd == Send).then_some(self.selected);
                self.requests.push((id, target));
                self.record(format!("request #{id} target={target:?}"));
                if cmd != Save {
                    self.pending = Some(id);
                }
                self.failed = false;
            }
            Succeed | Fail | Timeout => {
                if let Some(id) = self.pending {
                    self.reply(id, cmd != Succeed)
                }
            }
            Late => self.reply(self.requests.len().saturating_sub(1), false),
            Revoke => {
                self.revoked = true;
                self.pending = None;
                self.change_open(false);
            }
            Toggle => self.change_open(!self.open),
            Pick(id) => self.choose(Some(id)),
            Reorder => self.order.rotate_right(1),
            Offline => {
                self.order.retain(|id| *id != 'B');
                if self.preview == Some('B') {
                    self.preview = None;
                }
            }
            Pair => {
                self.change_open(false);
                self.modal = Some(Modal::Pair);
            }
            CloseSearch => {
                self.search_open = false;
                if self.modal == Some(Modal::Search) {
                    self.modal = None
                }
            }
            Accept | Reject => {
                if self.modal == Some(Modal::Pair) && cmd == Accept {
                    self.approvals += 1;
                }
                self.modal = if self.modal == Some(Modal::Pair) && self.search_open {
                    Some(Modal::Search)
                } else {
                    self.search_open = false;
                    None
                };
            }
            Snapshot => self.publish(1, "Desk", draft.as_deref()),
        }
    }
}
