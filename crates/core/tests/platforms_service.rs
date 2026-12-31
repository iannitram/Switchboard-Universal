use switchboard_core::platform::Os;
use switchboard_core::platforms_service::build_relay_service_spec;
use switchboard_core::CoreError;

#[test]
fn linux_systemd_unit_escapes_percent_quotes_and_spaces() {
    let spec = build_relay_service_spec(
        Os::Linux,
        "/opt/switch board/bin/switchboard",
        "/var/lib/switchboard/data%1/\"main\"",
        "/var/lib/switchboard/state\\v1",
    )
    .expect("linux spec should build");

    assert_eq!(spec.os, Os::Linux);
    assert_eq!(
        spec.relative_config_path,
        ".config/systemd/user/switchboard-relay.service"
    );
    assert_eq!(spec.format, "systemd-unit");
    assert!(spec.content.contains("[Unit]"));
    assert!(spec.content.contains("[Service]"));
    assert!(spec.content.contains("Type=simple"));
    assert!(spec
        .content
        .contains("ExecStart=\"/opt/switch board/bin/switchboard\" \"relay\""));
    assert!(spec
        .content
        .contains("Environment=\"SWITCHBOARD_DATA=/var/lib/switchboard/data%%1/\\\"main\\\"\""));
    assert!(spec
        .content
        .contains("Environment=\"SWITCHBOARD_STATE=/var/lib/switchboard/state\\\\v1\""));
    assert!(spec.content.contains("Restart=on-failure"));
    assert!(spec.content.contains("RestartSec=5"));
    assert!(spec.content.contains("WantedBy=default.target"));
}

#[test]
fn macos_launchd_plist_escapes_xml_entities() {
    let spec = build_relay_service_spec(
        Os::Mac,
        "/Applications/Switchboard & Relay.app/Contents/MacOS/switchboard",
        "/Library/Application Support/Switchboard/<data>",
        "/Library/Application Support/Switchboard/state'1",
    )
    .expect("mac spec should build");

    assert_eq!(spec.os, Os::Mac);
    assert_eq!(
        spec.relative_config_path,
        "Library/LaunchAgents/app.switchboard.relay.plist"
    );
    assert_eq!(spec.format, "launchd-plist");
    assert!(spec
        .content
        .contains("<string>app.switchboard.relay</string>"));
    assert!(spec.content.contains(
        "<string>/Applications/Switchboard &amp; Relay.app/Contents/MacOS/switchboard</string>"
    ));
    assert!(spec.content.contains("<string>relay</string>"));
    assert!(spec
        .content
        .contains("<string>/Library/Application Support/Switchboard/&lt;data&gt;</string>"));
    assert!(spec
        .content
        .contains("<string>/Library/Application Support/Switchboard/state&apos;1</string>"));
    assert!(spec.content.contains("<key>RunAtLoad</key>\n    <true/>"));
    assert!(spec.content.contains("<key>KeepAlive</key>\n    <true/>"));
}

#[test]
fn windows_task_xml_uses_logon_trigger_and_escapes_entities() {
    let spec = build_relay_service_spec(
        Os::Windows,
        r"C:\Program Files\Switchboard\switchboard.exe",
        r"C:\ProgramData\Switchboard\data&main",
        r"C:\ProgramData\Switchboard\state",
    )
    .expect("windows spec should build");

    assert_eq!(spec.os, Os::Windows);
    assert_eq!(
        spec.relative_config_path,
        "AppData/Roaming/app.switchboard.desktop/switchboard-relay-task.xml"
    );
    assert_eq!(spec.format, "windows-task-xml");
    assert!(spec.content.contains("<Task version=\"1.2\""));
    assert!(spec.content.contains("<LogonTrigger>"));
    assert!(spec
        .content
        .contains(r"<Command>C:\Program Files\Switchboard\switchboard.exe</Command>"));
    assert!(spec.content.contains("<Arguments>relay</Arguments>"));
    assert!(spec
        .content
        .contains(r"SWITCHBOARD_DATA=C:\ProgramData\Switchboard\data&amp;main"));
    assert!(spec
        .content
        .contains(r"SWITCHBOARD_STATE=C:\ProgramData\Switchboard\state"));
}

#[test]
fn refuses_relative_paths_and_traversal_and_control_chars() {
    let cases = [
        (
            Os::Linux,
            "bin/switchboard",
            "/var/data",
            "/var/state",
            "relative linux exe",
        ),
        (
            Os::Mac,
            "/opt/switchboard",
            "relative/data",
            "/var/state",
            "relative mac data",
        ),
        (
            Os::Windows,
            r"Program Files\switchboard.exe",
            r"C:\data",
            r"C:\state",
            "relative windows exe",
        ),
        (
            Os::Linux,
            "/opt/switchboard",
            "/var/lib/../escape",
            "/var/state",
            "parent traversal",
        ),
        (
            Os::Windows,
            r"C:\Program Files\switchboard.exe",
            r"C:\data",
            r"C:\state\..\other",
            "windows parent traversal",
        ),
        (
            Os::Linux,
            "/opt/switchboard\nExecStart=/bin/sh",
            "/var/data",
            "/var/state",
            "newline injection",
        ),
        (
            Os::Mac,
            "/opt/switchboard",
            "/var/data\0evil",
            "/var/state",
            "nul injection",
        ),
        (
            Os::Linux,
            "/opt/switchboard",
            "   ",
            "/var/state",
            "whitespace-only data_dir",
        ),
        (
            Os::Linux,
            "/opt/switchboard",
            "/var/data",
            "/var/state\ttab",
            "tab control char",
        ),
    ];

    for (os, exe, data, state, label) in cases {
        let err = build_relay_service_spec(os, exe, data, state)
            .expect_err(&format!("case should be refused: {label}"));
        assert!(
            matches!(err, CoreError::Refused(_)),
            "expected Refused for {label}, got {err:?}"
        );
    }
}

#[test]
fn carbon_regression_utf8_header_unc_dot_whitespace_and_systemd_dollar() {
    let win = build_relay_service_spec(
        Os::Windows,
        r"\\fileserver\share\switchboard.exe",
        r"C:\ProgramData\Switchboard\data",
        r"C:\ProgramData\Switchboard\state",
    )
    .expect("valid UNC share");
    assert!(win
        .content
        .starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));

    let linux = build_relay_service_spec(
        Os::Linux,
        "/opt/$HOME/switchboard",
        "/var/lib/$DATA",
        "/var/lib/state",
    )
    .expect("dollar sign escaped in ExecStart");
    assert!(linux
        .content
        .contains("ExecStart=\"/opt/$$HOME/switchboard\" \"relay\""));
    assert!(linux
        .content
        .contains("Environment=\"SWITCHBOARD_DATA=/var/lib/$DATA\""));

    for (os, bad) in [
        (Os::Windows, r"\\"),
        (Os::Windows, r"\\server_only"),
        (Os::Linux, "/opt/./switchboard"),
        (Os::Linux, "/opt/switchboard "),
    ] {
        assert!(matches!(
            build_relay_service_spec(os, bad, "/var/data", "/var/state"),
            Err(CoreError::Refused(_))
        ));
    }
}
