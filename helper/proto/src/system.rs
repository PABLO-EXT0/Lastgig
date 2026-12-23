//! Programs that must keep their internet, because the whole computer's DNS,
//! networking or remote access goes through them.

/// By file name, so it holds wherever a distribution puts the program.
const SYSTEM: &[&str] = &[
    // Windows
    "system",
    "svchost",
    "lsass",
    "services",
    "wininit",
    "winlogon",
    "csrss",
    "smss",
    "dns",
    // Linux
    "systemd",
    "systemd-resolved",
    "systemd-networkd",
    "systemd-timesyncd",
    "networkmanager",
    "nm-dhcp-helper",
    "connmand",
    "dhcpcd",
    "dhclient",
    "udhcpc",
    "wpa_supplicant",
    "iwd",
    "dnsmasq",
    "unbound",
    "named",
    "stubby",
    "dnscrypt-proxy",
    "nscd",
    "sssd",
    // Remote access
    "sshd",
    "sshd-session",
    "sshd-auth",
    "xrdp",
    "xrdp-sesman",
    "tailscaled",
];

/// Whether the program at `app_id` (a path on either system) is one of them.
pub fn is_system(app_id: &str) -> bool {
    let name = app_id.rsplit(['/', '\\']).next().unwrap_or(app_id);
    let name = name.to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    SYSTEM.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_programs() {
        for yes in [
            r"C:\Windows\System32\svchost.exe",
            r"C:\Windows\System32\OpenSSH\SSHD.EXE",
            "System",
            "/usr/lib/systemd/systemd-resolved",
            "/usr/sbin/NetworkManager",
            "/usr/sbin/sshd",
        ] {
            assert!(is_system(yes), "{yes}");
        }
        for no in [
            "/usr/bin/firefox",
            r"C:\Program Files\Steam\steam.exe",
            "/usr/bin/ssh",
            "",
        ] {
            assert!(!is_system(no), "{no}");
        }
    }
}
