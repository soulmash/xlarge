//! Whether a name's DNS TXT records carry a value: how this server sees for
//! itself that a custom domain is a workspace's (spec 179).
//!
//! The question goes to the resolver this machine already uses
//! (`/etc/resolv.conf`) and to nobody else (ADR 0016), over TCP, which every
//! resolver answers (RFC 7766) and which an answer from elsewhere cannot join.

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures::future::BoxFuture;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// How long the whole question may take: a person is waiting on a save.
const TIME_LIMIT: Duration = Duration::from_secs(5);
/// TXT, and the internet's class.
const TXT: u16 = 16;
const IN: u16 = 1;

/// Whether the records of a name (the first) carry a value (the second).
pub type Carries = Arc<dyn Fn(String, String) -> BoxFuture<'static, bool> + Send + Sync>;

static STAND_IN: OnceLock<Carries> = OnceLock::new();

/// Answer every question of this process without the network: a test build,
/// or a debug build's walk. The first caller wins, and is told whether it did.
pub fn stand_in_for_this_process(carries: Carries) -> bool {
    STAND_IN.set(carries).is_ok()
}

/// Whether one of the name's TXT records is exactly this value. A resolver
/// that cannot be asked is a no: nothing was proved.
pub async fn carries(name: &str, value: &str) -> bool {
    if let Some(stand_in) = STAND_IN.get() {
        return stand_in(name.to_string(), value.to_string()).await;
    }
    let asked = async {
        for server in resolvers().await {
            match ask(server, name).await {
                Ok(Some(found)) => return found.iter().any(|text| text == value.as_bytes()),
                Ok(None) => {
                    tracing::warn!(%server, name, "a resolver did not answer a TXT question")
                }
                Err(err) => {
                    tracing::warn!(%server, name, error = %err, "a resolver could not be asked");
                }
            }
        }
        false
    };
    tokio::time::timeout(TIME_LIMIT, asked)
        .await
        .unwrap_or_else(|_| {
            tracing::warn!(name, "a TXT question took too long");
            false
        })
}

async fn resolvers() -> Vec<SocketAddr> {
    let text = tokio::fs::read_to_string("/etc/resolv.conf")
        .await
        .unwrap_or_default();
    named_in(&text)
}

fn named_in(resolv_conf: &str) -> Vec<SocketAddr> {
    resolv_conf
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            (words.next() == Some("nameserver")).then(|| words.next())?
        })
        .filter_map(|address| address.parse::<IpAddr>().ok())
        .map(|ip| SocketAddr::new(ip, 53))
        .collect()
}

/// One question to one resolver. None: it answered something else than a list
/// of records, which may still be no records.
async fn ask(server: SocketAddr, name: &str) -> std::io::Result<Option<Vec<Vec<u8>>>> {
    let Some(question) = question(name) else {
        return Ok(Some(Vec::new()));
    };
    let mut stream = tokio::net::TcpStream::connect(server).await?;
    stream.write_all(&question).await?;
    let length = stream.read_u16().await?;
    let mut answer = vec![0; usize::from(length)];
    stream.read_exact(&mut answer).await?;
    Ok(records(&answer))
}

/// The question as it goes over TCP, its length first. None for a name DNS
/// cannot hold.
fn question(name: &str) -> Option<Vec<u8>> {
    // The only question of its connection, so its number says nothing; then
    // "recursion desired", one question and no records.
    let mut body = vec![0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    let start = body.len();
    for label in name.split('.') {
        let length = u8::try_from(label.len())
            .ok()
            .filter(|length| (1..=63).contains(length))?;
        body.push(length);
        body.extend_from_slice(label.as_bytes());
    }
    body.push(0);
    if body.len() - start > 255 {
        return None;
    }
    body.extend_from_slice(&TXT.to_be_bytes());
    body.extend_from_slice(&IN.to_be_bytes());
    let mut sent = u16::try_from(body.len()).ok()?.to_be_bytes().to_vec();
    sent.extend_from_slice(&body);
    Some(sent)
}

/// The TXT records of an answer, each one's strings joined. None when it is
/// not a whole answer, or says the resolver failed.
fn records(answer: &[u8]) -> Option<Vec<Vec<u8>>> {
    let flags = number(answer, 2)?;
    // An answer, whole, and either "here it is" or "no such name".
    if flags & 0x8000 == 0 || flags & 0x0200 != 0 {
        return None;
    }
    match flags & 0x000f {
        0 => {}
        3 => return Some(Vec::new()),
        _ => return None,
    }
    let mut at = 12;
    for _ in 0..number(answer, 4)? {
        at = past_name(answer, at)? + 4;
    }
    let mut found = Vec::new();
    for _ in 0..number(answer, 6)? {
        at = past_name(answer, at)?;
        let (kind, class) = (number(answer, at)?, number(answer, at + 2)?);
        let end = at + 10 + usize::from(number(answer, at + 8)?);
        let mut data = answer.get(at + 10..end)?;
        at = end;
        if kind != TXT || class != IN {
            continue;
        }
        let mut text = Vec::new();
        while let Some((length, rest)) = data.split_first() {
            let length = usize::from(*length);
            text.extend_from_slice(rest.get(..length)?);
            data = rest.get(length..)?;
        }
        found.push(text);
    }
    Some(found)
}

fn number(answer: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*answer.get(at)?, *answer.get(at + 1)?]))
}

/// Where a name ends: at its empty label, or at a pointer to the rest of it.
fn past_name(answer: &[u8], mut at: usize) -> Option<usize> {
    loop {
        match *answer.get(at)? {
            0 => return Some(at + 1),
            length if length >= 0xc0 => return Some(at + 2),
            length => at += 1 + usize::from(length),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer to `question`: an alias first, then a TXT record in two strings.
    fn answered(question: &[u8]) -> Vec<u8> {
        let mut answer = question[2..].to_vec();
        answer[2..4].copy_from_slice(&[0x81, 0x80]);
        answer[7] = 2;
        answer.extend_from_slice(&[0xc0, 12, 0, 5, 0, 1, 0, 0, 0, 60, 0, 2, 0xc0, 12]);
        answer.extend_from_slice(&[0xc0, 12, 0, 16, 0, 1, 0, 0, 0, 60, 0, 7]);
        answer.extend_from_slice(b"\x03abc\x02de");
        answer
    }

    #[tokio::test]
    async fn a_resolver_is_asked_over_tcp_and_its_strings_are_joined() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port");
        let server = listener.local_addr().expect("its address");
        let name = "_xlarge-site.shop.customer.test";
        let sent = question(name).expect("a question");
        let expected = sent.clone();
        let resolver = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("a caller");
            let mut got = vec![0; expected.len()];
            stream.read_exact(&mut got).await.expect("a question");
            assert_eq!(got, expected);
            let answer = answered(&got);
            let length = u16::try_from(answer.len()).expect("short");
            stream.write_u16(length).await.expect("its length");
            stream.write_all(&answer).await.expect("an answer");
        });
        let found = ask(server, name).await.expect("asked");
        assert_eq!(found, Some(vec![b"abcde".to_vec()]));
        resolver.await.expect("the resolver");
    }

    #[test]
    fn a_cut_answer_proves_nothing_and_never_panics() {
        let whole = answered(&question("a.test").expect("a question"));
        assert_eq!(records(&whole), Some(vec![b"abcde".to_vec()]));
        for end in 0..whole.len() {
            assert_eq!(records(&whole[..end]), None, "cut at {end}");
        }
        let mut missing = whole.clone();
        missing[3] = 0x83;
        assert_eq!(records(&missing), Some(Vec::new()), "no such name");
        let mut failed = whole;
        failed[3] = 0x82;
        assert_eq!(records(&failed), None, "the resolver failed");
    }

    #[test]
    fn a_name_dns_cannot_hold_is_not_asked() {
        assert!(question("a..test").is_none());
        assert!(question(&format!("{}.test", "a".repeat(64))).is_none());
        assert!(question(&vec!["a".repeat(60); 5].join(".")).is_none());
    }

    #[test]
    fn the_resolvers_are_the_machines_own() {
        let text = "# a note\nsearch lan\nnameserver 127.0.0.11\nnameserver ::1\nnameserver x\n";
        let expected: Vec<SocketAddr> = vec![
            "127.0.0.11:53".parse().expect("an address"),
            "[::1]:53".parse().expect("an address"),
        ];
        assert_eq!(named_in(text), expected);
    }
}
