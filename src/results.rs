//! Conversion results and the warnings collected along the way.

use std::fmt;

/// A non-fatal problem found while reading or converting a document.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Message {
    Warning(String),
}

impl Message {
    pub fn warning(message: impl Into<String>) -> Self {
        Message::Warning(message.into())
    }
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Message::Warning(message) => write!(f, "warning: {message}"),
        }
    }
}

/// A converted value plus any messages, with duplicates removed (keeping order).
#[derive(Debug, Clone, PartialEq)]
pub struct ConversionResult<T> {
    pub value: T,
    pub messages: Vec<Message>,
}

impl<T> ConversionResult<T> {
    pub fn new(value: T, messages: Vec<Message>) -> Self {
        ConversionResult {
            value,
            messages: unique(messages),
        }
    }
}

pub(crate) fn unique(messages: Vec<Message>) -> Vec<Message> {
    let mut seen = Vec::with_capacity(messages.len());
    for message in messages {
        if !seen.contains(&message) {
            seen.push(message);
        }
    }
    seen
}
