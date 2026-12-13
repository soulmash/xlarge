use super::*;

#[test]
fn a_present_server_is_remembered_and_a_missing_one_waits_for_yes() {
    let mut file = FleetFile::default();
    let present = Script::new(vec![Step::Ok(reading(VERSION, true, 100, 50))]);
    let copy = MemCopy {
        sent: Mutex::new(Vec::new()),
    };
    let asked = std::cell::Cell::new(false);
    let mut binary = || {
        asked.set(true);
        Ok(signed_test())
    };
    let added = add_server(
        &mut file,
        "lab",
        "ops@lab",
        false,
        &present,
        &mut binary,
        &copy,
    )
    .expect("added");
    assert_eq!(
        added,
        AddResult::Added {
            version: VERSION.to_string()
        }
    );
    assert!(!asked.get());
    assert!(
        copy.sent
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .is_empty()
    );
    assert_eq!(file.servers[0].host, "ops@lab");
    assert_eq!(present.calls(), vec!["status".to_string()]);

    let missing = Script::new(vec![Step::Err(
        "lab: status: bash: xlarge: command not found".into(),
    )]);
    let offered = add_server(
        &mut file,
        "other",
        "other",
        false,
        &missing,
        &mut binary,
        &copy,
    )
    .expect("offer");
    assert_eq!(offered, AddResult::Offer);
    assert!(!asked.get());
    assert_eq!(file.servers.len(), 1);
    assert!(offer_line("other").contains("--yes"));
}

#[test]
fn a_refused_connection_is_not_an_offer_to_copy() {
    let mut file = FleetFile::default();
    let down = Script::new(vec![Step::Err(
        "lab: status: ssh: connect to host lab port 22: Connection refused".into(),
    )]);
    let copy = MemCopy {
        sent: Mutex::new(Vec::new()),
    };
    let error = add_server(
        &mut file,
        "lab",
        "lab",
        true,
        &down,
        &mut || Ok(signed_test()),
        &copy,
    )
    .expect_err("unreachable");
    assert!(matches!(error, Error::Ssh(detail) if detail.contains("Connection refused")));
    assert!(file.servers.is_empty());
    assert!(
        copy.sent
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .is_empty()
    );
}

#[test]
fn the_signed_copy_runs_only_after_yes_and_a_bad_signature_sends_nothing() {
    let mut file = FleetFile::default();
    let copy = MemCopy {
        sent: Mutex::new(Vec::new()),
    };
    let missing = Script::new(vec![Step::Err("lab: status: sh: xlarge: not found".into())]);
    let error = add_server(
        &mut file,
        "lab",
        "lab",
        true,
        &missing,
        &mut || {
            Ok(SignedBinary {
                bytes: b"Test".to_vec(),
                signatures: test_signatures(b"test"),
                keys: crate::fake::release_keys(),
            })
        },
        &copy,
    )
    .expect_err("signature");
    assert!(matches!(error, Error::Signature(_)));
    assert!(file.servers.is_empty());
    let empty_key = signed_beside(Path::new("xlarge"), &ReleaseKeys::default());
    assert!(matches!(empty_key, Err(Error::Signature(_))));
    assert!(
        copy.sent
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .is_empty()
    );

    let script = Script::new(vec![
        Step::Err("lab: status: bash: xlarge: command not found".into()),
        Step::Ok(reading(VERSION, true, 100, 50)),
    ]);
    let added = add_server(
        &mut file,
        "lab",
        "lab",
        true,
        &script,
        &mut || Ok(signed_test()),
        &copy,
    )
    .expect("copied");
    assert_eq!(
        added,
        AddResult::Added {
            version: VERSION.to_string()
        }
    );
    let sent = copy
        .sent
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[0].1, format!("{REMOTE_HARBOR}.sig"));
    assert_eq!(sent[1].1, format!("{REMOTE_HARBOR}.mldsa"));
    assert!(
        String::from_utf8_lossy(&sent[1].2).starts_with("xlarge-signature v1\n"),
        "the ML-DSA signature is copied beside the binary"
    );
    assert_eq!(sent[2].1, REMOTE_HARBOR);
    assert_eq!(sent[2].2, b"test");
    assert_eq!(file.servers.len(), 1);
    assert!(added_line("lab", "lab", VERSION).contains(VERSION));
}

#[test]
fn a_duplicate_name_or_a_bad_host_does_not_connect() {
    let mut file = FleetFile::default();
    file.servers.push(Server::new("lab", "lab"));
    let script = Script::new(vec![]);
    let copy = MemCopy {
        sent: Mutex::new(Vec::new()),
    };
    let error = add_server(
        &mut file,
        "lab",
        "lab",
        false,
        &script,
        &mut || Ok(signed_test()),
        &copy,
    )
    .expect_err("duplicate");
    assert!(matches!(error, Error::Usage(_)));
    assert!(script.calls().is_empty());
    let error = add_server(
        &mut file,
        "other",
        "-oProxyCommand",
        false,
        &script,
        &mut || Ok(signed_test()),
        &copy,
    )
    .expect_err("option");
    assert!(matches!(error, Error::Usage(_)));
    assert!(script.calls().is_empty());
}

#[test]
fn the_copy_is_scp_with_the_same_guards_as_ssh() {
    let argv = scp_argv("lab", Path::new("/tmp/xlarge"), REMOTE_HARBOR).expect("argv");
    assert_eq!(argv[0], "scp");
    assert!(argv.iter().any(|word| word == "BatchMode=yes"));
    assert!(argv.iter().any(|word| word == "StrictHostKeyChecking=yes"));
    assert!(argv.iter().any(|word| word == "ConnectTimeout=10"));
    assert_eq!(
        argv.last().map(String::as_str),
        Some("lab:/usr/local/bin/xlarge")
    );
    assert!(
        argv.iter()
            .all(|word| !word.contains(' ') && !word.contains(';'))
    );
    assert!(scp_argv("-oBad", Path::new("/tmp/xlarge"), REMOTE_HARBOR).is_err());
}

#[test]
fn scp_is_started_from_that_vector_after_the_signature_checks() {
    use crate::transport::Program;
    use std::process::Output;

    struct Shared(Arc<Mutex<Vec<Vec<String>>>>);
    impl Program for Shared {
        fn output(&self, argv: &[String]) -> Result<Output, std::io::Error> {
            self.0
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .push(argv.to_vec());
            Ok(Output {
                status: crate::transport::test_status(0),
                stdout: Vec::new(),
                stderr: Vec::new(),
            })
        }
    }
    let seen = Arc::new(Mutex::new(Vec::new()));
    let copy = ScpCopy::with_program(Shared(Arc::clone(&seen)));
    place_signed("lab", &signed_test(), &copy).expect("placed");
    let argv = seen
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    assert_eq!(argv.len(), 3);
    assert!(argv.iter().all(|words| words[0] == "scp"));
    assert!(
        argv[2]
            .iter()
            .any(|word| word.ends_with(":/usr/local/bin/xlarge"))
    );
    assert!(
        argv[0]
            .iter()
            .any(|word| word.ends_with(":/usr/local/bin/xlarge.sig"))
    );
    assert!(
        argv[1]
            .iter()
            .any(|word| word.ends_with(":/usr/local/bin/xlarge.mldsa"))
    );
}
