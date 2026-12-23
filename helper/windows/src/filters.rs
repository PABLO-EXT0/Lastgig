//! What to pause and how the helper is set up: the parts of the service that do
//! not call Windows, so they are tested everywhere.

/// Only a program with a full path on a drive can be paused. The kernel's own
/// traffic (`System`) and programs that were gone before they could be named
/// (`pid:N`) cannot.
pub fn has_path(app_id: &str) -> bool {
    let mut chars = app_id.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic()) && app_id[1..].starts_with(":\\")
}

/// Windows paths name the same file whatever the capitals.
pub fn same_path(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// True if `path` is a file somewhere inside the directory `dir`.
pub fn inside(path: &str, dir: &str) -> bool {
    let (path, dir) = (path.to_lowercase(), dir.to_lowercase());
    let dir = dir.trim_end_matches('\\');
    !dir.is_empty()
        && !path.split('\\').any(|part| part == "..")
        && path
            .strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('\\'))
}

/// A user's security identifier, checked before it goes into a permission list.
pub fn is_sid(text: &str) -> bool {
    text.len() < 200
        && text.strip_prefix("S-1-").is_some_and(|rest| {
            rest.split('-')
                .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
}

/// Who may use the pipe: the system fully, the one user to read and write.
/// 0x12019b leaves out the right to create more pipes of this name, which
/// "generic write" would give.
pub fn pipe_permissions(sid: &str) -> Option<String> {
    is_sid(sid).then(|| format!("D:P(A;;GA;;;SY)(A;;0x12019b;;;{sid})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert!(has_path(r"C:\Program Files\a.exe"));
        for no in ["System", "Idle", "pid:12", "", "é:\\x", r"\\server\a.exe"] {
            assert!(!has_path(no), "{no}");
        }
        assert!(same_path(r"C:\A\b.EXE", r"c:\a\B.exe"));
        assert!(inside(r"C:\Program Files\L\l.exe", r"c:\program files"));
        assert!(!inside(
            r"C:\Program Files (x86)\l.exe",
            r"C:\Program Files"
        ));
        assert!(!inside(r"C:\Program Files\..\x.exe", r"C:\Program Files"));
        assert!(!inside(r"C:\x.exe", ""));
    }

    #[test]
    fn permissions() {
        assert!(is_sid("S-1-5-21-1-2-3-1001"));
        for bad in ["", "S-1-", "S-1-5)(A;;GA;;;WD", "WD", "S-1--5"] {
            assert!(!is_sid(bad), "{bad}");
            assert_eq!(pipe_permissions(bad), None);
        }
        assert_eq!(
            pipe_permissions("S-1-5-21-7").unwrap(),
            "D:P(A;;GA;;;SY)(A;;0x12019b;;;S-1-5-21-7)"
        );
    }
}
