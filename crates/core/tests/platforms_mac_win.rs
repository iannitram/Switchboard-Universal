use switchboard_core::platform::{loadout_probes, Os};
use switchboard_core::platforms_ext::{
    bundle_spec_for, extended_loadout_probes, keychain_read_spec, keychain_store_spec, BundleKind,
    BundleSpec,
};
use switchboard_core::CoreError;

#[test]
fn linux_probes_delegate_to_locked_table() {
    let ext = extended_loadout_probes(Os::Linux);
    let base = loadout_probes(Os::Linux);
    assert_eq!(ext.len(), base.len());
    for (a, b) in ext.iter().zip(base.iter()) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.program, b.program);
        assert_eq!(a.args, b.args);
    }
}

#[test]
fn mac_and_windows_expose_ten_probes_with_expected_os_binaries() {
    let mac = extended_loadout_probes(Os::Mac);
    assert_eq!(mac.len(), 10);
    assert_eq!(mac[0].args, &["auth", "status"]);
    assert_eq!(mac[6].name, "python3");
    assert_eq!(mac[6].program, "python3");
    assert_eq!(mac[7].name, "gemini");
    assert_eq!(mac[7].program, "agy");

    let win = extended_loadout_probes(Os::Windows);
    assert_eq!(win.len(), 10);
    assert_eq!(win[3].name, "llama-swap");
    assert_eq!(win[3].program, "curl.exe");
    assert_eq!(win[6].name, "python");
    assert_eq!(win[6].program, "py");
    assert_eq!(win[6].args, &["-3", "--version"]);
    assert_eq!(win[7].program, "agy");
}

#[test]
fn bundle_spec_formats_and_round_trips_json() {
    let linux = bundle_spec_for(Os::Linux, "x86_64-unknown-linux-gnu").unwrap();
    assert_eq!(linux.kind, BundleKind::AppImage);
    assert_eq!(linux.extension, "AppImage");
    assert_eq!(
        linux.external_cli_relpath,
        "binaries/switchboard-x86_64-unknown-linux-gnu"
    );

    let mac = bundle_spec_for(Os::Mac, "aarch64-apple-darwin").unwrap();
    assert_eq!(mac.kind, BundleKind::Dmg);
    assert_eq!(mac.extension, "dmg");
    assert_eq!(
        mac.external_cli_relpath,
        "binaries/switchboard-aarch64-apple-darwin"
    );

    let win = bundle_spec_for(Os::Windows, "x86_64-pc-windows-msvc").unwrap();
    assert_eq!(win.kind, BundleKind::Nsis);
    assert_eq!(win.extension, "exe");
    assert_eq!(
        win.external_cli_relpath,
        "binaries/switchboard-x86_64-pc-windows-msvc.exe"
    );

    let json = serde_json::to_string(&win).unwrap();
    let decoded: BundleSpec = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, win);
}

#[test]
fn bundle_spec_refuses_traversal_and_invalid_triples() {
    for bad in [
        "",
        " x86_64-unknown-linux-gnu",
        "../evil",
        "foo/bar",
        "foo\\bar",
        "has space",
        "bad\ntriple",
        "-leading-dash",
        "C:colon",
        "trailing.",
    ] {
        let err = bundle_spec_for(Os::Linux, bad).unwrap_err();
        assert!(
            matches!(err, CoreError::Refused(_)),
            "triple `{bad}` should fail"
        );
    }
}

#[test]
fn keychain_read_spec_covers_all_oses_and_refuses_linux_non_github() {
    let mac = keychain_read_spec(Os::Mac, "switchboard", "dev").unwrap();
    assert_eq!(mac.program, "security");
    assert!(!mac.stores_credential);
    assert_eq!(
        mac.args,
        vec![
            "find-generic-password",
            "-s",
            "switchboard",
            "-a",
            "dev",
            "-w"
        ]
    );

    let win = keychain_read_spec(Os::Windows, "switchboard", "dev").unwrap();
    assert_eq!(win.program, "powershell.exe");
    assert!(!win.stores_credential);
    assert_eq!(
        win.args,
        vec![
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-StoredCredential",
            "-Target",
            "switchboard"
        ]
    );

    let linux_gh = keychain_read_spec(Os::Linux, "github", "dev").unwrap();
    assert_eq!(linux_gh.program, "gh");
    assert_eq!(linux_gh.args, vec!["auth", "token"]);
    assert!(!linux_gh.stores_credential);

    let err = keychain_read_spec(Os::Linux, "caldav", "dev").unwrap_err();
    assert!(matches!(err, CoreError::Refused(_)));
}

#[test]
fn keychain_specs_block_flag_injection_and_enforce_r34_approval() {
    for (service, account) in [
        ("-s", "dev"),
        ("/delete", "dev"),
        ("github", "--all"),
        ("", "dev"),
        ("github", "dev\n"),
        ("svc;Invoke-Expression", "dev"),
        ("svc$env:PATH", "dev"),
        ("svc'quote", "dev"),
    ] {
        assert!(matches!(
            keychain_read_spec(Os::Mac, service, account),
            Err(CoreError::Refused(_))
        ));
        assert!(matches!(
            keychain_store_spec(Os::Mac, service, account, true),
            Err(CoreError::Refused(_))
        ));
    }

    for os in [Os::Linux, Os::Mac, Os::Windows] {
        let err = keychain_store_spec(os, "switchboard", "dev", false).unwrap_err();
        assert_eq!(
            err,
            CoreError::Refused(
                "storing a credential requires explicit owner approval (R34)".into()
            )
        );
    }

    let mac = keychain_store_spec(Os::Mac, "switchboard", "dev", true).unwrap();
    assert!(mac.stores_credential);
    assert_eq!(mac.program, "security");

    let win = keychain_store_spec(Os::Windows, "switchboard", "dev", true).unwrap();
    assert!(win.stores_credential);
    assert_eq!(win.program, "cmdkey");

    let linux = keychain_store_spec(Os::Linux, "switchboard", "dev", true).unwrap();
    assert!(linux.stores_credential);
    assert_eq!(linux.program, "secret-tool");
}
