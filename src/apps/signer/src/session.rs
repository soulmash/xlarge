//! One pairing for the life of the helper process.

use std::sync::Mutex;

use crate::random_bytes;

/// Wrong codes allowed against one shown code. The sixth try never happens:
/// the fifth replaces the code.
const WRONG_LIMIT: u8 = 5;

/// Why the window is showing a new pairing code.
pub const CODE_REPLACED: &str = "the pairing code was wrong five times. a new code is shown.";

/// What a page hears when the code was replaced.
pub const CODE_REPLACED_PAGE: &str =
    "the pairing code was wrong five times; a new code is on the window";

/// The pairing code shown on the helper's window, and the token a page holds
/// after it has paired. Both last for this process only.
pub struct Session {
    inner: Mutex<Inner>,
}

struct Inner {
    code: Option<String>,
    token: Option<String>,
    wrong: u8,
    notice: Option<&'static str>,
}

fn fresh_code() -> String {
    hex::encode(random_bytes::<4>())
}

/// Two secrets compared in time that does not depend on where they differ.
pub fn same_secret(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let difference = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(difference) == 0
}

impl Session {
    /// A fresh pairing code, not yet spent.
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                code: Some(fresh_code()),
                token: None,
                wrong: 0,
                notice: None,
            }),
        }
    }

    /// The code the window shows. Gone after a successful pair.
    pub fn code(&self) -> Option<String> {
        self.inner.lock().expect("the session lock").code.clone()
    }

    /// Why the window is showing this code, when the last one was replaced.
    pub fn notice(&self) -> Option<&'static str> {
        self.inner.lock().expect("the session lock").notice
    }

    /// Spend the code once. Returns the session token.
    pub fn pair(&self, code: &str) -> Result<String, &'static str> {
        let mut inner = self.inner.lock().expect("the session lock");
        match inner.code.as_deref() {
            Some(wanted) if same_secret(wanted, code) => {
                let token = hex::encode(random_bytes::<32>());
                inner.code = None;
                inner.token = Some(token.clone());
                inner.wrong = 0;
                inner.notice = None;
                Ok(token)
            }
            Some(_) => {
                inner.wrong = inner.wrong.saturating_add(1);
                if inner.wrong >= WRONG_LIMIT {
                    inner.code = Some(fresh_code());
                    inner.wrong = 0;
                    inner.notice = Some(CODE_REPLACED);
                    Err(CODE_REPLACED_PAGE)
                } else {
                    Err("the pairing code is wrong")
                }
            }
            None => Err("this session is already paired"),
        }
    }

    /// Whether this bearer token is the one this session issued.
    pub fn token_matches(&self, token: &str) -> bool {
        let inner = self.inner.lock().expect("the session lock");
        match inner.token.as_deref() {
            Some(wanted) => same_secret(wanted, token),
            None => false,
        }
    }
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_is_once_per_session() {
        let session = Session::new();
        let code = session.code().expect("a code");
        let token = session.pair(&code).expect("pairs");
        assert!(session.token_matches(&token));
        assert!(session.code().is_none());
        assert_eq!(
            session.pair(&code).expect_err("spent"),
            "this session is already paired"
        );
        assert!(!session.token_matches("not-the-token"));
    }

    #[test]
    fn a_wrong_code_is_refused_and_the_code_stays() {
        let session = Session::new();
        let code = session.code().expect("a code");
        assert_eq!(
            session.pair("nope").expect_err("wrong"),
            "the pairing code is wrong"
        );
        assert_eq!(session.code().as_deref(), Some(code.as_str()));
        session.pair(&code).expect("still pairs");
    }

    #[test]
    fn five_wrong_codes_replace_the_code_and_the_window_says_why() {
        let session = Session::new();
        let first = session.code().expect("a code");
        for _ in 0..4 {
            assert_eq!(
                session.pair("deadbeef").expect_err("wrong"),
                "the pairing code is wrong"
            );
            assert_eq!(session.code().as_deref(), Some(first.as_str()));
            assert!(session.notice().is_none());
        }
        assert_eq!(
            session.pair("deadbeef").expect_err("replaced"),
            CODE_REPLACED_PAGE
        );
        let second = session.code().expect("a new code");
        assert_ne!(second, first);
        assert_eq!(session.notice(), Some(CODE_REPLACED));
        assert_eq!(
            session.pair(&first).expect_err("spent"),
            "the pairing code is wrong"
        );
        session.pair(&second).expect("the new code pairs");
        assert!(session.notice().is_none());
    }

    #[test]
    fn codes_and_tokens_are_compared_in_constant_time() {
        assert!(same_secret("abcd1234", "abcd1234"));
        assert!(!same_secret("abcd1234", "abcd1235"));
        assert!(!same_secret("abcd1234", "bbcd1234"));
        assert!(!same_secret("abcd1234", "abcd"));
        assert!(!same_secret("token-a", "token-b"));
        assert!(same_secret("", ""));
        let session = Session::new();
        let code = session.code().expect("a code");
        let token = session.pair(&code).expect("pairs");
        assert!(session.token_matches(&token));
        assert!(!session.token_matches("not-the-token"));
        let mut almost = token.clone();
        almost.replace_range(..1, if token.starts_with('a') { "b" } else { "a" });
        assert!(!session.token_matches(&almost));
    }
}
