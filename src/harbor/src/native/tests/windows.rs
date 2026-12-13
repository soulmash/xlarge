use super::*;

#[test]
fn windows_installs_services_acls_and_a_firewall_plan() {
    let world = held_on("win-install", b"server-1", OsKind::Windows);
    let runtime = native(&world);
    let installed = runtime.perform("install", &world.env).expect("install");
    assert!(installed["admin_password"].is_string());
    assert!(
        world
            .host
            .commands()
            .iter()
            .all(|(program, _)| program != "useradd"),
        "a virtual service account is not a useradd"
    );
    assert!(world.host.ran(
        "sc.exe",
        &[
            "create",
            "xlarge-database",
            "binPath=",
            &format!(
                "\"{}\" start --bind 127.0.0.1:8000 --import-file \"{}\" \"surrealkv://{}\"",
                world.places.install.join("bin").join("surreal").display(),
                world.places.install.join("secrets").join("namespace.surql").display(),
                world.places.data.join("database").display(),
            ),
            "start=",
            "auto",
            "obj=",
            r"NT SERVICE\xlarge-database",
            "password=",
            "",
            "DisplayName=",
            "Yerly XL database",
        ]
    ));
    assert!(world.host.commands().iter().any(|(program, args)| {
        program == "sc.exe"
            && args
                .iter()
                .any(|arg| arg == "restart/5000/restart/5000/restart/5000")
    }));
    assert!(world.host.ran("sc.exe", &["start", "xlarge-caddy"]));
    let secrets = world
        .host
        .commands()
        .into_iter()
        .find(|(program, args)| program == "icacls.exe" && args[0].ends_with("secrets"))
        .expect("secrets acl");
    let text = secrets.1.join(" ");
    assert!(
        text.contains(r"NT SERVICE\xlarge-database:(OI)(CI)R"),
        "{text}"
    );
    assert!(!text.contains("xlarge-caddy"), "{text}");
    let script =
        std::fs::read_to_string(world.places.install.join("firewall-plan.ps1")).expect("plan");
    assert!(script.contains("New-NetFirewallRule"));
    assert!(script.contains("-LocalPort 443"));
    assert!(script.contains("-Profile Domain,Private"));
    assert!(world.host.commands().iter().any(|(program, args)| {
        program == "powershell.exe" && args.iter().any(|arg| arg == "-File")
    }));
    assert_eq!(
        std::fs::read(world.places.install.join("bin").join("surreal")).expect("bytes"),
        b"surreal-bytes"
    );
    let again = runtime.perform("install", &world.env).expect("second");
    assert_eq!(installed["admin_password"], again["admin_password"]);
    let status = runtime.perform("status", &world.env).expect("status");
    assert!(
        status["services"]
            .as_array()
            .expect("services")
            .iter()
            .all(|service| service["healthy"] == true)
    );
    let env_text = world
        .host
        .commands()
        .into_iter()
        .filter(|(program, _)| program == "reg.exe")
        .map(|(_, args)| args.join(" "))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(env_text.contains("SURREAL_USER=root"), "{env_text}");
    assert!(
        env_text.contains("XLARGE_PUBLIC_URL=https://xl.example.com"),
        "{env_text}"
    );
    assert!(
        env_text.contains("XLARGE_DB=ws://127.0.0.1:8000"),
        "{env_text}"
    );
}

#[test]
fn the_windows_firewall_stays_a_plan_until_yes() {
    let mut world = held_on("win-plan", b"server-1", OsKind::Windows);
    world.env.yes = false;
    native(&world)
        .perform("install", &world.env)
        .expect("install");
    let script =
        std::fs::read_to_string(world.places.install.join("firewall-plan.ps1")).expect("plan");
    assert!(script.contains("New-NetFirewallRule"));
    assert!(
        world
            .host
            .commands()
            .iter()
            .all(|(program, _)| program != "powershell.exe")
    );
}

#[test]
fn windows_trust_store_is_certutil() {
    let world = held_on("win-trust", b"server-1", OsKind::Windows);
    let cert = Path::new(r"C:\ProgramData\Yerly XL\caddy\root.crt");
    native(&world).trust_root(cert).expect("trust");
    assert!(world.host.ran(
        "certutil.exe",
        &[
            "-addstore",
            "Root",
            r"C:\ProgramData\Yerly XL\caddy\root.crt"
        ]
    ));
}

#[test]
fn windows_check_names_iis_and_offers_the_proxy() {
    let mut world = held_on("win-iis", b"server-1", OsKind::Windows);
    world.system.busy_ports = vec![80, 443];
    world.system.listeners = vec![(80, "w3wp.exe".into()), (443, "w3wp.exe".into())];
    let report = native(&world).perform("check", &world.env).expect("check");
    let checks = report["checks"].as_array().expect("checks");
    let ports = checks
        .iter()
        .find(|check| check["id"] == "ports")
        .expect("ports");
    let detail = ports["detail"].as_str().expect("detail");
    assert!(detail.contains("w3wp.exe"), "{detail}");
    assert!(detail.contains("8080/8443"), "{detail}");
    assert!(detail.contains("system.webServer"), "{detail}");
    assert_eq!(ports["level"], "fail");
    let manager = checks
        .iter()
        .find(|check| check["id"] == "service_manager")
        .expect("manager");
    assert_eq!(manager["detail"], "Service Control Manager");
}

#[test]
fn windows_uninstall_deletes_the_services_and_keeps_the_data() {
    let world = held_on("win-uninstall", b"server-1", OsKind::Windows);
    let runtime = native(&world);
    runtime.perform("install", &world.env).expect("install");
    std::fs::write(world.places.data.join("files").join("note.txt"), b"kept\n").expect("note");
    let removed = runtime.perform("uninstall", &world.env).expect("uninstall");
    assert_eq!(removed["data_kept"], true);
    assert!(world.host.ran("sc.exe", &["delete", "xlarge-database"]));
    assert!(!world.places.install.join("bin").exists());
    assert_eq!(
        std::fs::read(world.places.data.join("files").join("note.txt")).expect("kept"),
        b"kept\n"
    );
}
