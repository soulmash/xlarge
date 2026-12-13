use super::*;

#[test]
fn macos_installs_launchd_daemons_and_the_service_account() {
    let world = held_on("mac-install", b"server-1", OsKind::Macos);
    let runtime = native(&world);
    let installed = runtime.perform("install", &world.env).expect("install");
    assert!(installed["admin_password"].is_string());
    assert!(
        world
            .host
            .commands()
            .iter()
            .all(|(program, _)| program != "useradd"),
        "macOS creates the account with dscl"
    );
    let account = crate::macos_native::account_path();
    assert!(world.host.ran("dscl", &[".", "-create", account.as_str()]));
    assert!(world.host.ran(
        "dscl",
        &[".", "-create", account.as_str(), "UniqueID", "353"]
    ));
    assert!(world.host.ran(
        "dscl",
        &[".", "-create", account.as_str(), "PrimaryGroupID", "20"]
    ));
    assert!(world.host.ran(
        "dscl",
        &[
            ".",
            "-create",
            account.as_str(),
            "UserShell",
            "/usr/bin/false"
        ]
    ));
    let home = world.places.data.display().to_string();
    assert!(world.host.ran(
        "dscl",
        &[".", "-create", account.as_str(), "NFSHomeDirectory", &home]
    ));
    let plist = world.places.units.join("tech.yerly.xlarge.database.plist");
    assert!(world.host.ran(
        "launchctl",
        &["bootstrap", "system", &plist.display().to_string()]
    ));
    assert!(world.host.ran(
        "launchctl",
        &["enable", "system/tech.yerly.xlarge.database"]
    ));
    assert!(world.host.ran(
        "launchctl",
        &["kickstart", "-k", "system/tech.yerly.xlarge.server"]
    ));
    assert!(world.host.commands().iter().any(|(program, args)| {
        program == "chown" && args.iter().any(|arg| arg == "xlarge:staff")
    }));
    let body = std::fs::read_to_string(&plist).expect("plist");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&plist)
                .expect("plist metadata")
                .permissions()
                .mode()
                & 0o777,
            0o600,
            "the plist holds the root database password"
        );
    }
    let store = format!("surrealkv://{}/database", world.places.data.display());
    assert!(
        body.contains(&format!("<string>{store}</string>")),
        "the data path was split:\n{body}"
    );
    assert!(body.contains("127.0.0.1:8000"));
    assert!(body.contains("<key>KeepAlive</key>"));
    let database_env =
        std::fs::read_to_string(world.places.install.join("secrets").join("database.env"))
            .expect("env");
    let pass = database_env
        .lines()
        .find_map(|line| line.strip_prefix("SURREAL_PASS="))
        .expect("pass");
    let arguments = body
        .split("<key>EnvironmentVariables</key>")
        .next()
        .expect("arguments");
    assert!(!arguments.contains(pass), "{arguments}");
    assert!(body.contains(&format!("<string>{pass}</string>")));
    let server = std::fs::read_to_string(world.places.units.join("tech.yerly.xlarge.server.plist"))
        .expect("server plist");
    assert!(!server.contains(pass), "{server}");
    assert!(server.contains("XLARGE_DB_PASS_FILE"));
    assert!(server.contains("https://xl.example.com"));
    let again = runtime.perform("install", &world.env).expect("second");
    assert_eq!(installed["admin_password"], again["admin_password"]);
    let creates = world
        .host
        .commands()
        .iter()
        .filter(|(program, args)| program == "dscl" && args.len() == 3)
        .count();
    assert_eq!(creates, 1, "the account is not created twice");
    let status = runtime.perform("status", &world.env).expect("status");
    assert!(
        status["services"]
            .as_array()
            .expect("services")
            .iter()
            .all(|service| service["healthy"] == true)
    );
    let log = world.places.data.join("logs").join("server.log");
    std::fs::write(&log, "the server is ready\n").expect("log");
    let logs = runtime.perform("logs", &world.env).expect("logs");
    assert_eq!(logs["logs"], "the server is ready\n");
}

#[test]
fn macos_trust_store_is_security_add_trusted_cert() {
    let world = held_on("mac-trust", b"server-1", OsKind::Macos);
    let cert = Path::new("/Library/Application Support/yerly-xl/caddy/root.crt");
    native(&world).trust_root(cert).expect("trust");
    assert!(world.host.ran(
        "security",
        &[
            "add-trusted-cert",
            "-d",
            "-r",
            "trustRoot",
            "-k",
            "/Library/Keychains/System.keychain",
            "/Library/Application Support/yerly-xl/caddy/root.crt",
        ]
    ));
}

#[test]
fn macos_check_names_launchd() {
    let world = held_on("mac-check", b"server-1", OsKind::Macos);
    let report = native(&world).perform("check", &world.env).expect("check");
    let checks = report["checks"].as_array().expect("checks");
    let manager = checks
        .iter()
        .find(|check| check["id"] == "service_manager")
        .expect("manager");
    assert_eq!(manager["detail"], "launchd");
    assert_eq!(manager["level"], "pass");
}

#[test]
fn macos_uninstall_boots_out_and_keeps_the_data() {
    let world = held_on("mac-uninstall", b"server-1", OsKind::Macos);
    let runtime = native(&world);
    runtime.perform("install", &world.env).expect("install");
    std::fs::write(world.places.data.join("files").join("note.txt"), b"kept\n").expect("note");
    let removed = runtime.perform("uninstall", &world.env).expect("uninstall");
    assert_eq!(removed["data_kept"], true);
    assert!(world.host.ran(
        "launchctl",
        &["bootout", "system/tech.yerly.xlarge.database"]
    ));
    assert!(
        !world
            .places
            .units
            .join("tech.yerly.xlarge.server.plist")
            .exists()
    );
    assert!(!world.places.install.join("bin").exists());
    assert_eq!(
        std::fs::read(world.places.data.join("files").join("note.txt")).expect("kept"),
        b"kept\n"
    );
}
