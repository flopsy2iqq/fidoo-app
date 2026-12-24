//! Linux keeps keyboards away from programs until a rule of udev lets the user in.

use crate::i18n::tr;
use std::process::Command;

/// The keyboards of CIDOO with their dongle, and the oldest QK61. Written the way `printf` wants it.
const RULES: &str = concat!(
    r#"KERNEL=="hidraw*", ATTRS{idVendor}=="36b0", TAG+="uaccess"\n"#,
    r#"KERNEL=="hidraw*", ATTRS{idVendor}=="28e9", ATTRS{idProduct}=="3008", TAG+="uaccess"\n"#
);
const FILE: &str = "/etc/udev/rules.d/60-fidoo.rules";
const RELOAD: &str = "udevadm control --reload";
/// Without this a new rule does nothing for what is plugged in already, and a dongle is always plugged in.
const APPLY: &str = "udevadm trigger --subsystem-match=hidraw";

/// For the terminal.
pub fn command() -> String {
    format!("printf '{RULES}' | sudo tee {FILE} && sudo {RELOAD} && sudo {APPLY}")
}

/// Does the same after the system has asked for the password in its own window.
pub fn allow() -> Result<(), String> {
    let script = format!("printf '{RULES}' > {FILE} && {RELOAD} && {APPLY}");
    as_root(&["sh", "-c", &script])
}

/// Runs a program with the rights of the administrator, if the user agrees.
pub fn as_root(what: &[&str]) -> Result<(), String> {
    let done = Command::new("pkexec").args(what).output().map_err(|_| {
        tr("в системе нет pkexec, поэтому нужна команда в терминале", "there is no pkexec here, so it takes the command in a terminal").to_owned()
    })?;
    match done.status.code() {
        Some(0) => Ok(()),
        Some(126 | 127) => Err(tr("пароль не введён", "no password was given").into()),
        _ => Err(String::from_utf8_lossy(&done.stderr).trim().to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_can_be_pasted_as_one_line() {
        let c = command();
        assert!(!c.contains('\n') && c.matches('\'').count() == 2, "{c}");
        for part in ["36b0", "28e9", "sudo tee /etc/udev/rules.d/60-fidoo.rules", "sudo udevadm trigger"] {
            assert!(c.contains(part), "{part} is missing in {c}");
        }
        for readme in [include_str!("../README.md"), include_str!("../README.en.md")] {
            assert!(readme.lines().any(|l| l == c), "the README has another command");
        }
    }
}
