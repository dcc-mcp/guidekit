use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Course {
    pub version: u8,
    pub id: String,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub id: String,
    pub surface: String,
    pub instruction: Message,
    pub kind: Kind,
    pub anchor: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Fact,
    Handoff,
    Private,
    Return,
    Verify,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Message {
    Literal(String),
    Localized {
        key: String,
        #[serde(rename = "defaultText")]
        default_text: String,
    },
}

impl Message {
    fn valid(&self) -> bool {
        let value = match self {
            Self::Literal(value) => value,
            Self::Localized { key, default_text } if crate::key(key) => default_text,
            _ => return false,
        };
        !value.trim().is_empty() && value.len() <= 4096
    }
}

impl Course {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.version != 1 || !crate::key(&self.id) || !(1..=128).contains(&self.steps.len()) {
            return Err("invalid_course");
        }
        let home = &self.steps[0].surface;
        let mut location = home;
        let mut ids = HashSet::new();
        for step in &self.steps {
            if !crate::key(&step.id)
                || !ids.insert(&step.id)
                || !crate::key(&step.anchor)
                || !crate::key(&step.surface)
                || &step.surface != location
                || !step.instruction.valid()
            {
                return Err("invalid_step");
            }
            match (step.kind, step.target.as_ref()) {
                (Kind::Handoff, Some(to)) if location == home && to != home && crate::key(to) => {
                    location = to
                }
                (Kind::Return, Some(to)) if location != home && to == home => location = home,
                (Kind::Fact, None) => {}
                (Kind::Private, None) if location != home => {}
                (Kind::Verify, None) if location == home => {}
                _ => return Err("invalid_route"),
            }
        }
        if self.steps.last().map(|s| s.kind) != Some(Kind::Verify) {
            return Err("missing_verification");
        }
        Ok(())
    }
}
