use super::{
    Change, Contact, Contacts, Geometry, Kind, MAX_CONTACTS, Reader, Reason, Sample, Stop,
};

const PERIOD_US: u64 = 16_667;
const VSYNC_SLOP_US: u64 = 500;

/// Driven on the foreground input thread. Use a single local monotonic clock
/// for events, display ticks and the guest's optional one-shot deadline.
pub struct Capture {
    geometry: Geometry,
    limit: usize,
    contacts: Vec<Contact>,
    time_us: u64,
    sequence: u64,
    pending: Option<(u64, u64)>,
    published: Option<(u64, u64)>,
    next_tick: u64,
    hold_us: Option<u64>,
    stop: Stop,
}

impl Capture {
    /// Construct after approval. Create a new pair on reactivation or resize.
    pub fn new(
        geometry: Geometry,
        limit: usize,
        cleanup: impl FnOnce(Reason) + Send + 'static,
    ) -> Result<(Self, Reader), Reason> {
        if !geometry.valid() {
            return Err(Reason::GeometryChanged);
        }
        if !(1..=MAX_CONTACTS).contains(&limit) {
            return Err(Reason::InvalidContacts);
        }
        let (stop, reader) = Reader::new(geometry, Box::new(cleanup));
        let capture = Self {
            geometry,
            limit,
            contacts: Vec::with_capacity(limit),
            time_us: 0,
            sequence: 0,
            pending: None,
            published: None,
            next_tick: 0,
            hold_us: None,
            stop,
        };
        Ok((capture, reader))
    }

    pub fn handle(&self) -> Stop {
        self.stop.clone()
    }

    pub fn needs_frame(&self) -> bool {
        self.pending.is_some() && self.stop.active()
    }

    /// A reply for an older contact set cannot arm a timer for a new finger.
    pub fn arm(&mut self, last_sample: u64, deadline_us: Option<u64>) {
        if self.stop.active()
            && !self.contacts.is_empty()
            && let Some((id, at)) = self.published
            && id == last_sample
        {
            // A delayed answer can already be due when it reaches the input thread.
            self.hold_us = deadline_us.filter(|&deadline| deadline > at);
        }
    }

    pub fn deadline(&self) -> Option<u64> {
        self.hold_us.filter(|_| self.stop.active())
    }

    fn check(&mut self, time_us: u64) -> Result<(), Reason> {
        if !self.stop.active() {
            return Err(Reason::Closed);
        }
        if time_us < self.time_us {
            return self.fail(Reason::ClockReversed);
        }
        self.time_us = time_us;
        Ok(())
    }

    fn fail(&self, error: Reason) -> Result<(), Reason> {
        self.stop.stop(error);
        Err(error)
    }

    /// Supply all captured contacts, including the final position on Up.
    /// Coordinates can leave the bounds while the platform retains capture.
    pub fn input(
        &mut self,
        time_us: u64,
        geometry: Geometry,
        change: Change,
        points: &[Contact],
    ) -> Result<(), Reason> {
        self.check(time_us)?;
        if self.geometry != geometry {
            return self.fail(Reason::GeometryChanged);
        }
        if !self.valid(change, points) {
            return self.fail(Reason::InvalidContacts);
        }
        if matches!(change, Change::Down(_)) && self.pending.is_some() {
            self.emit(Kind::Move)?;
        }
        self.contacts.clear();
        self.contacts.extend(points.iter().map(|p| Contact {
            id: p.id,
            x: p.x / geometry.scale,
            y: p.y / geometry.scale,
        }));
        match change {
            Change::Move => {
                self.sequence += 1;
                let first = self.pending.map_or(self.sequence, |(id, _)| id);
                self.pending = Some((first, time_us));
                Ok(())
            }
            Change::Down(_) => {
                self.next_tick = 0;
                self.hold_us = None;
                self.emit(Kind::Down)
            }
            Change::Up(id) => {
                self.next_tick = 0;
                self.hold_us = None;
                self.emit(Kind::FinalPosition)?;
                self.contacts.retain(|point| point.id != id);
                self.emit(Kind::Up)
            }
        }
    }

    fn valid(&self, change: Change, points: &[Contact]) -> bool {
        let has = |id| points.iter().any(|p| p.id == id);
        if points.is_empty()
            || points.len() > self.limit
            || matches!(points, [a,b] if a.id == b.id)
            || !self.contacts.iter().all(|p| has(p.id))
            || !points.iter().all(|p| {
                (p.x / self.geometry.scale).abs() <= 100_000.0
                    && (p.y / self.geometry.scale).abs() <= 100_000.0
            })
        {
            return false;
        }
        let count = self.contacts.len();
        match change {
            Change::Down(id) => {
                points.len() == count + 1 && has(id) && !self.contacts.iter().any(|p| p.id == id)
            }
            Change::Move => points.len() == count,
            Change::Up(id) => points.len() == count && has(id),
        }
    }

    /// Called at vsync while movement is pending, or by the one-shot timer.
    pub fn tick(&mut self, now_us: u64) -> Result<(), Reason> {
        self.check(now_us)?;
        if self.hold_us.is_some_and(|at| now_us >= at) {
            self.hold_us = None;
            return self.emit(Kind::Hold);
        }
        if self.pending.is_none() || now_us.saturating_add(VSYNC_SLOP_US) < self.next_tick {
            return Ok(());
        }
        let base = if self.next_tick == 0 || now_us.saturating_sub(self.next_tick) >= PERIOD_US {
            now_us
        } else {
            self.next_tick
        };
        self.next_tick = base.saturating_add(PERIOD_US);
        self.emit(Kind::Move)
    }

    fn emit(&mut self, kind: Kind) -> Result<(), Reason> {
        let pending = self.pending.take();
        if kind != Kind::Move {
            self.sequence += 1;
        }
        let (first_id, captured) = pending.unwrap_or((self.sequence, self.time_us));
        let time_us = if kind == Kind::Move {
            captured
        } else {
            self.time_us
        };
        self.published = Some((self.sequence, time_us));
        let points = match self.contacts.as_slice() {
            [] => Contacts::Empty,
            [one] => Contacts::One(*one),
            [a, b] => Contacts::Two([*a, *b]),
            _ => return self.fail(Reason::InvalidContacts),
        };
        self.stop.send(Sample {
            first_id,
            id: self.sequence,
            time_us,
            kind,
            points,
        })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.stop(Reason::Closed);
    }
}
