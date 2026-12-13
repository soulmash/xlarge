//! The fake covers send, status, fetch and accept or reject. It opens no socket.

use xlarge_module_edocument::provider::{
    Answer, Asked, Document, Fake, Kind, Outcome, dispatch_decide, dispatch_fetch, dispatch_send,
    dispatch_status,
};
use xlarge_platform::error::Result;

fn document() -> Document {
    Document {
        bytes: b"<Invoice>same</Invoice>".to_vec(),
        uuid: "uuid-1".into(),
        number: "EDO-1".into(),
        tax_number: "1234567890".into(),
        kind: Kind::Efatura,
    }
}

fn sent_bytes(asked: &[Asked]) -> Vec<Vec<u8>> {
    asked
        .iter()
        .filter_map(|call| match call {
            Asked::Send { bytes, .. } => Some(bytes.clone()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn the_same_file_sent_twice_is_the_same_bytes_and_already_there_succeeds() -> Result<()> {
    let fake = Fake::new();
    fake.script([
        Answer::Sent {
            uuid: "uuid-1".into(),
        },
        Answer::AlreadyThere {
            uuid: "uuid-1".into(),
        },
    ]);
    let first = dispatch_send(&fake, &document()).await?;
    let second = dispatch_send(&fake, &document()).await?;
    assert!(first.succeeded());
    assert!(second.succeeded());
    assert!(matches!(second, Outcome::AlreadyThere { .. }));
    let bytes = sent_bytes(&fake.asked());
    assert_eq!(bytes.len(), 2);
    assert_eq!(bytes[0], bytes[1]);
    Ok(())
}

#[tokio::test]
async fn a_connection_failure_is_tried_again_at_most_five_times() -> Result<()> {
    let fake = Fake::new();
    let mut answers = vec![Answer::ConnectionFailed; 5];
    answers.push(Answer::Sent {
        uuid: "uuid-1".into(),
    });
    fake.script(answers);
    let outcome = dispatch_send(&fake, &document()).await?;
    assert!(matches!(outcome, Outcome::Sent { .. }));
    assert_eq!(fake.asked().len(), 6, "the first call plus five retries");

    let fake = Fake::new();
    fake.script(vec![Answer::ConnectionFailed; 8]);
    let outcome = dispatch_send(&fake, &document()).await?;
    assert!(matches!(outcome, Outcome::GaveUp));
    assert_eq!(fake.asked().len(), 6, "the sixth failure stops");
    Ok(())
}

#[tokio::test]
async fn any_other_refusal_is_not_retried() -> Result<()> {
    let fake = Fake::new();
    fake.script([
        Answer::Refused {
            code: "rejected".into(),
        },
        Answer::Sent {
            uuid: "uuid-1".into(),
        },
    ]);
    let outcome = dispatch_send(&fake, &document()).await?;
    assert_eq!(
        outcome,
        Outcome::Refused {
            code: "rejected".into()
        }
    );
    assert_eq!(fake.asked().len(), 1);
    Ok(())
}

#[tokio::test]
async fn status_fetch_and_accept_or_reject_are_one_call_and_open_no_socket() -> Result<()> {
    let fake = Fake::new();
    fake.script([
        Answer::ConnectionFailed,
        Answer::Status {
            state: "delivered".into(),
        },
    ]);
    let failed = dispatch_status(&fake, "uuid-1").await?;
    assert!(matches!(failed, Outcome::GaveUp));
    assert_eq!(fake.asked().len(), 1, "status is not retried");

    let fake = Fake::new();
    fake.script([Answer::Status {
        state: "delivered".into(),
    }]);
    let status = dispatch_status(&fake, "uuid-1").await?;
    assert_eq!(
        status,
        Outcome::Status {
            state: "delivered".into()
        }
    );

    let fake = Fake::new();
    fake.script([Answer::Fetched {
        files: vec![b"<Invoice/>".to_vec()],
    }]);
    let fetched = dispatch_fetch(&fake, "1234567890").await?;
    assert!(matches!(fetched, Outcome::Fetched { files } if files.len() == 1));

    let fake = Fake::new();
    fake.script([Answer::Decided, Answer::Decided]);
    let accepted = dispatch_decide(&fake, "uuid-1", true).await?;
    let rejected = dispatch_decide(&fake, "uuid-1", false).await?;
    assert_eq!(accepted, Outcome::Decided);
    assert_eq!(rejected, Outcome::Decided);
    assert_eq!(
        fake.asked(),
        vec![
            Asked::Decide {
                uuid: "uuid-1".into(),
                accept: true
            },
            Asked::Decide {
                uuid: "uuid-1".into(),
                accept: false
            },
        ]
    );
    Ok(())
}
