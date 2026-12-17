//! Deterministic, single-writer protocol. The trusted host owns the clock and transport.
mod course;
pub use course::{Course, Kind, Message, Step};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const TTL: u64 = 300_000;
const MAX_TIME: u64 = (1 << 53) - 1 - TTL;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub v: u8,
    pub session_id: String,
    pub guide_id: String,
    pub step_id: String,
    pub surface: String,
    pub checkpoint: usize,
    pub seq: u64,
    pub correlation_id: u64,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub expires_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub binding: Binding,
    pub input: Input,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum Input {
    #[serde(rename = "fact")]
    Fact { name: String, value: bool },
    #[serde(rename = "handoff.start")]
    Start { target: String },
    #[serde(rename = "handoff.return")]
    Return { target: String },
    #[serde(rename = "surface.enter")]
    Enter {},
    #[serde(rename = "checkpoint")]
    Checkpoint {},
    #[serde(rename = "verification.request")]
    Request {},
    #[serde(rename = "verification.success")]
    Success {},
    #[serde(rename = "verification.failure")]
    Failure {},
    #[serde(rename = "session.retry")]
    Retry {},
    #[serde(rename = "session.pause")]
    Pause {},
    #[serde(rename = "session.resume")]
    Resume {},
    #[serde(rename = "session.cancel")]
    Cancel {},
    #[serde(rename = "session.replay")]
    Replay {},
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Active,
    Waiting,
    Returning,
    Verifying,
    Failed,
    Paused,
    Expired,
    Completed,
    Cancelled,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    now: u64,
    event: Event,
}

/// Only restore from host storage, never from the untrusted UI.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Journal {
    session_id: String,
    guide: Course,
    started_at: u64,
    now: u64,
    entries: Vec<Entry>,
}

pub struct Runtime {
    journal: Journal,
    cursor: usize,
    status: Status,
    paused: Option<Status>,
    departure: Option<usize>,
    seq: u64,
    correlation: u64,
    deadline: Option<u64>,
}

impl Runtime {
    pub fn start(guide: Course, session_id: String, now: u64) -> Result<Self> {
        guide.validate()?;
        if !crate::key(&session_id) || now > MAX_TIME {
            return Err("invalid_start");
        }
        let journal = Journal {
            guide,
            session_id,
            started_at: now,
            now,
            entries: vec![],
        };
        Ok(Self {
            journal,
            cursor: 0,
            status: Status::Active,
            paused: None,
            departure: None,
            seq: 1,
            correlation: 1,
            deadline: None,
        })
    }

    pub fn save(&self) -> &Journal {
        &self.journal
    }

    pub fn restore(saved: Journal, now: u64) -> Result<Self> {
        let mut runtime = Self::start(saved.guide, saved.session_id, saved.started_at)?;
        for entry in saved.entries {
            runtime.apply(entry.now, entry.event)?;
        }
        runtime.tick(saved.now)?;
        runtime.tick(now)?;
        Ok(runtime)
    }
    fn step(&self) -> &Step {
        &self.journal.guide.steps[self.cursor]
    }

    pub fn binding(&self) -> Binding {
        let step = self.step();
        let waiting = matches!(
            self.paused.unwrap_or(self.status),
            Status::Waiting | Status::Returning
        );
        Binding {
            v: 1,
            session_id: self.journal.session_id.clone(),
            guide_id: self.journal.guide.id.clone(),
            step_id: step.id.clone(),
            surface: if waiting {
                step.target.clone().unwrap()
            } else {
                step.surface.clone()
            },
            checkpoint: self.cursor,
            seq: self.seq,
            correlation_id: self.correlation,
            expires_at: self.deadline,
        }
    }

    pub fn state(&self) -> Value {
        let count = if self.status == Status::Completed {
            self.cursor + 1
        } else {
            self.cursor
        };
        let facts: Vec<_> = self.journal.guide.steps[..count]
            .iter()
            .filter(|s| matches!(s.kind, Kind::Fact | Kind::Verify))
            .map(|s| &s.id)
            .collect();
        json!({"binding":self.binding(),"status":self.status,"step":self.step(),
            "total":self.journal.guide.steps.len(),"facts":facts})
    }

    pub fn tick(&mut self, now: u64) -> Result<()> {
        if now < self.journal.now || now > MAX_TIME {
            return Err("invalid_time");
        }
        self.journal.now = now;
        if self.deadline.is_some_and(|d| now >= d) {
            self.cursor = self.departure.take().unwrap_or(self.cursor);
            self.status = Status::Expired;
            self.paused = None;
            self.deadline = None;
            self.seq += 1;
            self.correlation = self.seq;
        }
        Ok(())
    }
    fn begin(&mut self, status: Status) {
        self.status = status;
        self.correlation = self.seq + 1;
        self.deadline = Some(self.journal.now + TTL);
    }
    fn advance(&mut self) {
        if self.cursor + 1 == self.journal.guide.steps.len() {
            self.status = Status::Completed;
        } else {
            self.cursor += 1;
            self.status = Status::Active;
        }
    }

    pub fn apply(&mut self, now: u64, event: Event) -> Result<()> {
        use Input::*;
        use Status::*;
        self.tick(now)?;
        if event.binding != self.binding() {
            return Err("stale_or_unbound");
        }
        if self.journal.entries.len() >= 2048 {
            return Err("journal_full");
        }
        let step = self.step();
        match (self.status, step.kind, &event.input) {
            (_, _, Replay {}) => {
                self.cursor = 0;
                self.status = Active;
                self.deadline = None;
                self.paused = None;
                self.departure = None;
                self.correlation = self.seq + 1;
            }
            (Completed | Cancelled, _, _) => return Err("terminal"),
            (_, _, Cancel {}) => {
                self.status = Cancelled;
                self.paused = None;
                self.deadline = None;
                self.departure = None;
            }
            (Paused, _, Resume {}) => self.status = self.paused.take().unwrap(),
            (Active | Waiting | Returning | Failed | Verifying, _, Pause {}) => {
                self.paused = Some(self.status);
                self.status = Paused;
            }
            (Expired | Failed, _, Retry {}) => self.status = Active,
            (Active, Kind::Fact, Fact { name, value }) if name == &step.id => {
                if !value {
                    return Err("condition_false");
                }
                self.advance()
            }
            (Active, Kind::Handoff, Start { target }) if step.target.as_ref() == Some(target) => {
                self.departure = Some(self.cursor);
                self.begin(Waiting);
            }
            (Active, Kind::Return, Return { target }) if step.target.as_ref() == Some(target) => {
                self.status = Returning;
            }
            (Waiting, _, Enter {}) => self.advance(),
            (Returning, _, Enter {}) => {
                self.departure = None;
                self.deadline = None;
                self.advance()
            }
            (Active, Kind::Private, Checkpoint {}) => self.advance(),
            (Active, Kind::Verify, Request {}) => self.begin(Verifying),
            (Verifying, Kind::Verify, Success {}) => {
                self.deadline = None;
                self.advance()
            }
            (Verifying, Kind::Verify, Failure {}) => {
                self.status = Failed;
                self.deadline = None;
            }
            _ => return Err("invalid_transition"),
        }
        self.seq += 1;
        self.journal.entries.push(Entry { now, event });
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Start {
        guide: Course,
        session_id: String,
        now: u64,
    },
    Restore {
        journal: Journal,
        now: u64,
    },
    State {
        now: u64,
    },
    Event {
        event: Event,
        now: u64,
    },
    Save {},
}

#[derive(Default)]
pub struct Session {
    current: Option<Runtime>,
}
impl Session {
    pub fn handle(&mut self, line: &str) -> Value {
        match self.run(line) {
            Ok(value) => value,
            Err(error) => json!({"ok":false,"error":error}),
        }
    }
    fn run(&mut self, line: &str) -> Result<Value> {
        let cmd = serde_json::from_str(line).map_err(|_| "invalid_request")?;
        match cmd {
            Command::Start {
                guide,
                session_id,
                now,
            } if self.current.is_none() => {
                self.current = Some(Runtime::start(guide, session_id, now)?)
            }
            Command::Restore { journal, now } if self.current.is_none() => {
                self.current = Some(Runtime::restore(journal, now)?)
            }
            Command::Start { .. } | Command::Restore { .. } => return Err("already_started"),
            other => {
                let rt = self.current.as_mut().ok_or("no_session")?;
                match other {
                    Command::State { now } => rt.tick(now)?,
                    Command::Event { now, event } => rt.apply(now, event)?,
                    Command::Save {} => return Ok(json!({"ok":true,"journal":rt.save()})),
                    _ => unreachable!(),
                }
            }
        }
        Ok(json!({"ok":true,"state":self.current.as_ref().unwrap().state()}))
    }
}
