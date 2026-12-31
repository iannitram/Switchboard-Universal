use crate::platform::Os;
use crate::CoreError;

/// Generated logon-autostart service descriptor for the headless `switchboard relay`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayServiceSpec {
    pub os: Os,
    pub relative_config_path: String,
    pub format: &'static str,
    pub content: String,
}

/// Builds a platform-native logon autostart descriptor for headless `switchboard relay`.
///
/// This function is pure and never spawns processes or touches the filesystem.
///
/// # Errors
/// Returns [`CoreError::Refused`] if any path is empty/whitespace-only, contains control
/// characters, contains a `..` traversal segment, or is not absolute for the target OS.
pub fn build_relay_service_spec(
    os: Os,
    exe_path: &str,
    data_dir: &str,
    state_dir: &str,
) -> Result<RelayServiceSpec, CoreError> {
    validate_abs_path(os, "exe_path", exe_path)?;
    validate_abs_path(os, "data_dir", data_dir)?;
    validate_abs_path(os, "state_dir", state_dir)?;

    match os {
        Os::Linux => {
            let escaped_exe = escape_systemd_exec_value(exe_path);
            let escaped_data = escape_systemd_value(data_dir);
            let escaped_state = escape_systemd_value(state_dir);
            let content = format!(
                "[Unit]\n\
Description=Switchboard Universal headless relay\n\
After=network-online.target\n\
\n\
[Service]\n\
Type=simple\n\
ExecStart=\"{escaped_exe}\" \"relay\"\n\
Environment=\"SWITCHBOARD_DATA={escaped_data}\"\n\
Environment=\"SWITCHBOARD_STATE={escaped_state}\"\n\
Restart=on-failure\n\
RestartSec=5\n\
\n\
[Install]\n\
WantedBy=default.target\n"
            );
            Ok(RelayServiceSpec {
                os,
                relative_config_path: ".config/systemd/user/switchboard-relay.service".to_string(),
                format: "systemd-unit",
                content,
            })
        }
        Os::Mac => {
            let escaped_exe = escape_xml(exe_path);
            let escaped_data = escape_xml(data_dir);
            let escaped_state = escape_xml(state_dir);
            let content = [
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
                "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">",
                "<plist version=\"1.0\">",
                "<dict>",
                "    <key>Label</key>",
                "    <string>app.switchboard.relay</string>",
                "    <key>ProgramArguments</key>",
                "    <array>",
                &format!("        <string>{escaped_exe}</string>"),
                "        <string>relay</string>",
                "    </array>",
                "    <key>EnvironmentVariables</key>",
                "    <dict>",
                "        <key>SWITCHBOARD_DATA</key>",
                &format!("        <string>{escaped_data}</string>"),
                "        <key>SWITCHBOARD_STATE</key>",
                &format!("        <string>{escaped_state}</string>"),
                "    </dict>",
                "    <key>RunAtLoad</key>",
                "    <true/>",
                "    <key>KeepAlive</key>",
                "    <true/>",
                "</dict>",
                "</plist>",
                "",
            ]
            .join("\n");
            Ok(RelayServiceSpec {
                os,
                relative_config_path: "Library/LaunchAgents/app.switchboard.relay.plist"
                    .to_string(),
                format: "launchd-plist",
                content,
            })
        }
        Os::Windows => {
            let escaped_exe = escape_xml(exe_path);
            let escaped_data = escape_xml(data_dir);
            let escaped_state = escape_xml(state_dir);
            let content = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n\
  <RegistrationInfo>\n\
    <Description>Switchboard Universal headless relay (SWITCHBOARD_DATA={escaped_data}; SWITCHBOARD_STATE={escaped_state})</Description>\n\
  </RegistrationInfo>\n\
  <Triggers>\n\
    <LogonTrigger>\n\
      <Enabled>true</Enabled>\n\
    </LogonTrigger>\n\
  </Triggers>\n\
  <Actions Context=\"Author\">\n\
    <Exec>\n\
      <Command>{escaped_exe}</Command>\n\
      <Arguments>relay</Arguments>\n\
      <WorkingDirectory>{escaped_state}</WorkingDirectory>\n\
    </Exec>\n\
  </Actions>\n\
</Task>\n"
            );
            Ok(RelayServiceSpec {
                os,
                relative_config_path:
                    "AppData/Roaming/app.switchboard.desktop/switchboard-relay-task.xml".to_string(),
                format: "windows-task-xml",
                content,
            })
        }
    }
}

fn validate_abs_path(os: Os, label: &str, path: &str) -> Result<(), CoreError> {
    if path.trim().is_empty() {
        return Err(CoreError::Refused(format!(
            "{label} must not be empty or whitespace-only"
        )));
    }
    if path != path.trim() {
        return Err(CoreError::Refused(format!(
            "{label} must not have leading or trailing whitespace"
        )));
    }
    if path.chars().any(char::is_control) {
        return Err(CoreError::Refused(format!(
            "{label} must not contain control characters"
        )));
    }
    if path.split(['/', '\\']).any(|seg| seg == "." || seg == "..") {
        return Err(CoreError::Refused(format!(
            "{label} must not contain '.' or '..' path traversal segments"
        )));
    }
    let is_abs = match os {
        Os::Linux | Os::Mac => path.starts_with('/'),
        Os::Windows => {
            let bytes = path.as_bytes();
            let is_drive = bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && matches!(bytes[2], b'\\' | b'/');
            let is_valid_unc = path.strip_prefix("\\\\").is_some_and(|rest| {
                let mut segs = rest.split(['\\', '/']).filter(|s| !s.is_empty());
                segs.next().is_some() && segs.next().is_some()
            });
            is_drive || is_valid_unc
        }
    };
    if !is_abs {
        return Err(CoreError::Refused(format!(
            "{label} must be an absolute path for {os:?}"
        )));
    }
    Ok(())
}

fn escape_systemd_exec_value(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '%' => out.push_str("%%"),
            '$' => out.push_str("$$"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_systemd_value(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '%' => out.push_str("%%"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}
