//! The SMS port's test stand-in (spec 192). It records every call and answers
//! from a script. It opens no socket, so a test proves the request and the
//! answer without a provider.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use crate::error::{AppError, Result};

use super::{Message, Receipt, Report, Sms, State};

/// A scripted provider.
#[derive(Debug, Default)]
pub struct Fake {
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    sends: VecDeque<Result<String>>,
    many: VecDeque<Result<Vec<String>>>,
    reports: VecDeque<Result<(String, State)>>,
    asked: Vec<Asked>,
}

/// One recorded call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Send(Message),
    SendMany(Vec<Message>),
    Report(String),
}

impl Fake {
    pub fn new() -> Self {
        Self::default()
    }

    /// What the next `send` calls answer, in order.
    pub fn script(&self, answers: impl IntoIterator<Item = Result<String>>) {
        self.lock().sends.extend(answers);
    }

    /// What the next `send_many` calls answer, in order.
    pub fn script_many(&self, answers: impl IntoIterator<Item = Result<Vec<String>>>) {
        self.lock().many.extend(answers);
    }

    /// What the next `report` calls answer, in order.
    pub fn script_report(&self, answers: impl IntoIterator<Item = Result<(String, State)>>) {
        self.lock().reports.extend(answers);
    }

    pub fn asked(&self) -> Vec<Asked> {
        self.lock().asked.clone()
    }

    pub fn calls(&self) -> usize {
        self.lock().asked.len()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

impl Sms for Fake {
    fn send<'a>(
        &'a self,
        message: &'a Message,
    ) -> Pin<Box<dyn Future<Output = Result<Receipt>> + Send + 'a>> {
        Box::pin(async move {
            let mut inner = self.lock();
            inner.asked.push(Asked::Send(message.clone()));
            let answer = inner
                .sends
                .pop_front()
                .unwrap_or_else(|| Err(AppError::new("sms.no_script")));
            answer.map(|id| Receipt { id })
        })
    }

    fn send_many<'a>(
        &'a self,
        messages: &'a [Message],
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Receipt>>> + Send + 'a>> {
        Box::pin(async move {
            let mut inner = self.lock();
            inner.asked.push(Asked::SendMany(messages.to_vec()));
            let answer = inner
                .many
                .pop_front()
                .unwrap_or_else(|| Err(AppError::new("sms.no_script")))?;
            Ok(answer.into_iter().map(|id| Receipt { id }).collect())
        })
    }

    fn report<'a>(
        &'a self,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Report>> + Send + 'a>> {
        Box::pin(async move {
            let mut inner = self.lock();
            inner.asked.push(Asked::Report(id.to_string()));
            let (said, state) = inner
                .reports
                .pop_front()
                .unwrap_or_else(|| Ok((String::new(), State::Unknown)))?;
            Ok(Report {
                id: id.to_string(),
                state,
                said,
            })
        })
    }
}
