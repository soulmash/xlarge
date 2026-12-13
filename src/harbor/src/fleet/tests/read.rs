use super::*;

#[test]
fn each_red_rule_is_named_and_a_green_server_is_not() {
    let health = reading(VERSION, false, 100, 50);
    let disk = reading(VERSION, true, 100, 10);
    let old_backup = now()
        .checked_sub(Duration::from_secs(48 * 3600))
        .expect("48h");
    let expires_soon = now()
        .checked_add(Duration::from_secs(86_400))
        .expect("one day");
    let waiting_since = now()
        .checked_sub(Duration::from_secs(20 * 86_400))
        .expect("twenty days");
    let certificate = with_time(
        reading(VERSION, true, 100, 50),
        "certificate_expires",
        expires_soon,
    );
    let update = with_time(
        reading(VERSION, true, 100, 50),
        "update_waiting_since",
        waiting_since,
    );

    let cases = [
        (
            "green",
            reading(VERSION, true, 100, 50),
            backups_at(recent()),
            vec![],
        ),
        ("health", health, backups_at(recent()), vec![Red::Health]),
        ("disk", disk, backups_at(recent()), vec![Red::Disk]),
        (
            "backup",
            reading(VERSION, true, 100, 50),
            backups_at(old_backup),
            vec![Red::Backup],
        ),
        (
            "certificate",
            certificate,
            backups_at(recent()),
            vec![Red::Certificate],
        ),
        ("update", update, backups_at(recent()), vec![Red::Update]),
        (
            "empty",
            reading(VERSION, true, 100, 50),
            no_backups(),
            vec![Red::Backup],
        ),
    ];
    let servers: Vec<Server> = cases.iter().map(|(name, _, _, _)| server(name)).collect();
    let transports: Vec<Arc<dyn Transport + Send + Sync>> = cases
        .iter()
        .map(|(_, status, backups, _)| {
            arc(Script::new(vec![
                Step::Ok(status.clone()),
                Step::Ok(backups.clone()),
            ]))
        })
        .collect();
    let overview = read_fleet(
        &servers,
        &transports,
        Thresholds::default(),
        now(),
        ReadBudget::default(),
    );
    assert_eq!(overview.servers.len(), cases.len());
    for (row, (_, _, _, red)) in overview.servers.iter().zip(&cases) {
        assert_eq!(&row.red, red, "{}", row.name);
        assert!(row.reachable, "{}", row.name);
    }
    assert_eq!(overview.servers[0].health.as_deref(), Some("green"));
    assert_eq!(overview.servers[1].health.as_deref(), Some("red"));
    assert_eq!(check_exit(&overview), 1);
    let text = render(&overview);
    assert!(text.contains("green  green"));
    assert!(text.contains("RED health"));
    assert!(text.contains("RED disk"));
    assert!(text.contains("RED backup"));
    assert!(text.contains("RED certificate"));
    assert!(text.contains("RED update"));
}

#[test]
fn the_thresholds_hold_the_line_and_the_file_can_lower_one() {
    let exact_backup = now().checked_sub(hours(26)).expect("26h");
    let over_backup = now()
        .checked_sub(hours(26) + Duration::from_secs(1))
        .expect("26h1s");
    let (held, _) = row_of(
        Script::new(vec![
            Step::Ok(reading(VERSION, true, 100, 15)),
            Step::Ok(backups_at(exact_backup)),
        ]),
        Thresholds::default(),
    );
    assert!(held.red.is_empty(), "{held:?}");
    assert_eq!(held.disk_percent, Some(85));

    let (over_disk, _) = row_of(
        Script::new(vec![
            Step::Ok(reading(VERSION, true, 100, 14)),
            Step::Ok(backups_at(exact_backup)),
        ]),
        Thresholds::default(),
    );
    assert_eq!(over_disk.red, vec![Red::Disk]);

    let (old, _) = row_of(
        Script::new(vec![
            Step::Ok(reading(VERSION, true, 100, 50)),
            Step::Ok(backups_at(over_backup)),
        ]),
        Thresholds::default(),
    );
    assert_eq!(old.red, vec![Red::Backup]);

    let low = Thresholds {
        backup_hours: 1,
        ..Thresholds::default()
    };
    let older_than_one_hour = now()
        .checked_sub(Duration::from_secs(3600 + 1))
        .expect("1h1s");
    let (lowered, _) = row_of(
        Script::new(vec![
            Step::Ok(reading(VERSION, true, 100, 50)),
            Step::Ok(backups_at(older_than_one_hour)),
        ]),
        low,
    );
    assert_eq!(lowered.red, vec![Red::Backup]);

    let exact_cert = now().checked_add(days(14)).expect("14d");
    let under_cert = now()
        .checked_add(days(14) - Duration::from_secs(1))
        .expect("14d-1s");
    let (cert_held, _) = row_of(
        Script::new(vec![
            Step::Ok(with_time(
                reading(VERSION, true, 100, 50),
                "certificate_expires",
                exact_cert,
            )),
            Step::Ok(backups_at(recent())),
        ]),
        Thresholds::default(),
    );
    assert!(cert_held.red.is_empty(), "{cert_held:?}");
    let (cert_under, _) = row_of(
        Script::new(vec![
            Step::Ok(with_time(
                reading(VERSION, true, 100, 50),
                "certificate_expires",
                under_cert,
            )),
            Step::Ok(backups_at(recent())),
        ]),
        Thresholds::default(),
    );
    assert_eq!(cert_under.red, vec![Red::Certificate]);

    let exact_update = now().checked_sub(days(14)).expect("14d ago");
    let over_update = now()
        .checked_sub(days(14) + Duration::from_secs(1))
        .expect("14d1s ago");
    let (update_held, _) = row_of(
        Script::new(vec![
            Step::Ok(with_time(
                reading(VERSION, true, 100, 50),
                "update_waiting_since",
                exact_update,
            )),
            Step::Ok(backups_at(recent())),
        ]),
        Thresholds::default(),
    );
    assert!(update_held.red.is_empty(), "{update_held:?}");
    let (update_over, _) = row_of(
        Script::new(vec![
            Step::Ok(with_time(
                reading(VERSION, true, 100, 50),
                "update_waiting_since",
                over_update,
            )),
            Step::Ok(backups_at(recent())),
        ]),
        Thresholds::default(),
    );
    assert_eq!(update_over.red, vec![Red::Update]);
}

#[test]
fn an_unreachable_server_exits_2_and_its_ssh_error_is_shown() {
    let down = arc(Script::new(vec![Step::Err(
        "lab: status: Connection refused".into(),
    )]));
    let red = arc(Script::new(vec![
        Step::Ok(reading(VERSION, false, 100, 50)),
        Step::Ok(backups_at(recent())),
    ]));
    let overview = read_fleet(
        &[server("down"), server("ill")],
        &[down, red],
        Thresholds::default(),
        now(),
        ReadBudget::default(),
    );
    assert!(!overview.servers[0].reachable);
    assert!(overview.servers[0].red.is_empty());
    assert_eq!(overview.servers[1].red, vec![Red::Health]);
    assert_eq!(check_exit(&overview), 2);
    let text = render(&overview);
    assert!(text.contains("unreachable: lab: status: Connection refused"));
    let alone = Overview {
        servers: vec![overview.servers[1].clone()],
    };
    assert_eq!(check_exit(&alone), 1);
    let green = Overview {
        servers: vec![
            row_of(
                Script::new(vec![
                    Step::Ok(reading(VERSION, true, 100, 50)),
                    Step::Ok(backups_at(recent())),
                ]),
                Thresholds::default(),
            )
            .0,
        ],
    };
    assert_eq!(check_exit(&green), 0);
    assert_eq!(check_exit(&Overview { servers: vec![] }), 0);
    assert!(render(&Overview { servers: vec![] }).contains("no servers"));
}

#[test]
fn the_json_carries_the_harbor_version_and_the_red_names() {
    let (row, _) = row_of(
        Script::new(vec![
            Step::Ok(reading(VERSION, true, 100, 50)),
            Step::Ok(backups_at(recent())),
        ]),
        Thresholds::default(),
    );
    let value = crate::action_json(&Overview { servers: vec![row] }).expect("json");
    assert_eq!(value["harbor"], VERSION);
    assert_eq!(value["servers"][0]["health"], "green");
    assert_eq!(value["servers"][0]["red"], json!([]));
    assert_eq!(value["servers"][0]["reachable"], true);
}

#[test]
fn a_skewed_server_is_read_with_status_only() {
    let script = Arc::new(Script::new(vec![Step::Ok(reading(
        "2026.10.0",
        true,
        100,
        50,
    ))]));
    let transport: Arc<dyn Transport + Send + Sync> = Arc::clone(&script) as _;
    let overview = read_fleet(
        &[server("old")],
        &[transport],
        Thresholds::default(),
        now(),
        ReadBudget::default(),
    );
    let row = &overview.servers[0];
    assert!(row.skew);
    assert!(row.reachable);
    assert!(row.red.is_empty(), "{row:?}");
    assert_eq!(row.note.as_deref(), Some(UPDATE_HARBOR));
    assert_eq!(script.calls(), vec!["status".to_string()]);
    assert!(render(&overview).contains(UPDATE_HARBOR));
    assert_eq!(check_exit(&overview), 0);

    let ill = Arc::new(Script::new(vec![Step::Ok(reading(
        "2026.10.0",
        false,
        100,
        50,
    ))]));
    let transport: Arc<dyn Transport + Send + Sync> = Arc::clone(&ill) as _;
    let overview = read_fleet(
        &[server("old")],
        &[transport],
        Thresholds::default(),
        now(),
        ReadBudget::default(),
    );
    assert_eq!(overview.servers[0].red, vec![Red::Health]);
    assert_eq!(ill.calls(), vec!["status".to_string()]);
    assert!(render(&overview).contains("RED health"));
    assert!(render(&overview).contains(UPDATE_HARBOR));
}

#[test]
fn a_backup_id_is_a_time_when_the_line_has_no_timestamp() {
    let value = json!({
        "entries": [{
            "id": "20261102T220000Z",
            "time": "not a time",
            "version": null,
            "tenant": "acme",
            "bytes": 1,
            "files": 1
        }]
    });
    let (row, _) = row_of(
        Script::new(vec![
            Step::Ok(reading(VERSION, true, 100, 50)),
            Step::Ok(value),
        ]),
        Thresholds::default(),
    );
    assert_eq!(row.backup_age_hours, Some(2));
    assert!(row.red.is_empty(), "{row:?}");
}

#[test]
fn one_server_hanging_does_not_block_the_one_waiting_behind_it() {
    struct Hang {
        go: Arc<(Mutex<bool>, Condvar)>,
        finished: Arc<AtomicBool>,
    }
    impl Transport for Hang {
        fn run(&self, action: &str, _: &[&str]) -> Result<Value, Error> {
            if action == "status" {
                let (lock, cv) = &*self.go;
                let mut go = lock.lock().unwrap_or_else(|error| error.into_inner());
                while !*go {
                    go = cv.wait(go).unwrap_or_else(|error| error.into_inner());
                }
                return Ok(reading(VERSION, true, 100, 50));
            }
            self.finished.store(true, Ordering::SeqCst);
            Ok(backups_at(recent()))
        }
    }
    let go = Arc::new((Mutex::new(false), Condvar::new()));
    let finished = Arc::new(AtomicBool::new(false));
    let hang: Arc<dyn Transport + Send + Sync> = Arc::new(Hang {
        go: Arc::clone(&go),
        finished: Arc::clone(&finished),
    });
    let fast = Arc::new(Script::new(vec![
        Step::Ok(reading(VERSION, true, 100, 50)),
        Step::Ok(backups_at(recent())),
    ]));
    let fast_transport: Arc<dyn Transport + Send + Sync> = Arc::clone(&fast) as _;
    let overview = read_fleet(
        &[server("stuck"), server("fast")],
        &[hang, fast_transport],
        Thresholds::default(),
        now(),
        ReadBudget {
            at_once: 1,
            each: Duration::from_secs(1),
        },
    );
    // The stuck server lets go only below, so being here is the budget's work.
    assert!(!overview.servers[0].reachable);
    assert!(
        overview.servers[0]
            .error
            .as_deref()
            .unwrap_or("")
            .contains("timed out")
    );
    assert!(overview.servers[1].reachable, "{:?}", overview.servers[1]);
    assert!(overview.servers[1].red.is_empty());
    assert_eq!(
        fast.calls(),
        vec!["status".to_string(), "backup_list".to_string()]
    );
    assert!(render(&overview).contains("unreachable:"));
    {
        let mut flag = go.0.lock().unwrap_or_else(|error| error.into_inner());
        *flag = true;
        go.1.notify_all();
    }
    let wait_until = Instant::now() + Duration::from_secs(300);
    while !finished.load(Ordering::SeqCst) && Instant::now() < wait_until {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        finished.load(Ordering::SeqCst),
        "the abandoned read did not finish"
    );
}

#[test]
fn at_most_eight_reads_run_at_once() {
    struct Count {
        current: Arc<AtomicUsize>,
        max: Arc<AtomicUsize>,
    }
    impl Transport for Count {
        fn run(&self, action: &str, _: &[&str]) -> Result<Value, Error> {
            let now = self.current.fetch_add(1, Ordering::SeqCst) + 1;
            self.max.fetch_max(now, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(30));
            self.current.fetch_sub(1, Ordering::SeqCst);
            if action == "backup_list" {
                Ok(backups_at(recent()))
            } else {
                Ok(reading(VERSION, true, 100, 50))
            }
        }
    }
    let current = Arc::new(AtomicUsize::new(0));
    let max = Arc::new(AtomicUsize::new(0));
    let mut servers = Vec::new();
    let mut transports: Vec<Arc<dyn Transport + Send + Sync>> = Vec::new();
    for index in 0..10 {
        servers.push(server(&format!("s{index}")));
        transports.push(Arc::new(Count {
            current: Arc::clone(&current),
            max: Arc::clone(&max),
        }));
    }
    let overview = read_fleet(
        &servers,
        &transports,
        Thresholds::default(),
        now(),
        ReadBudget {
            at_once: 8,
            each: Duration::from_secs(5),
        },
    );
    assert!(
        overview
            .servers
            .iter()
            .all(|row| row.reachable && row.red.is_empty())
    );
    assert!(
        max.load(Ordering::SeqCst) <= 8,
        "max {}",
        max.load(Ordering::SeqCst)
    );
    assert!(max.load(Ordering::SeqCst) > 1, "the reads did not overlap");
}
