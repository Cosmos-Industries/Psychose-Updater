//! Meldet im Klartext, was gerade passiert. Kommandozeile und Oberfläche zeigen denselben Text.
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub text: String,
    pub done: u64,
    /// 0, wenn sich der Fortschritt nicht zählen lässt
    pub total: u64,
    pub bytes: u64,
}

pub type Progress<'a> = &'a (dyn Fn(Step) + Sync);

impl Step {
    pub fn new(text: impl Into<String>) -> Step {
        Step { text: text.into(), ..Default::default() }
    }
    pub fn of(text: impl Into<String>, done: u64, total: u64) -> Step {
        Step { text: text.into(), done, total, bytes: 0 }
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.text)?;
        if self.total > 0 {
            write!(f, ", {} von {}", self.done, self.total)?;
        }
        if self.bytes >= 1 << 20 {
            write!(f, ", {} MB geladen", self.bytes >> 20)?;
        }
        Ok(())
    }
}
