//! Paths between Linux (WSL) and Windows: `/mnt/c/x` is `C:\x`, and a folder inside a distro is
//! `\\wsl.localhost\<distro>\x`. Pure string mapping; nothing is checked on disk.

/// A Linux path as Windows reads it: `/mnt/c/x/y` is `C:\x\y`; any other absolute path is inside
/// the distro (`\\wsl.localhost\<distro>\x`). A path already in Windows form keeps it.
pub fn linux_to_windows(path: &str, distro: &str) -> String {
    if is_windows_path(path) {
        return path.replace('/', "\\");
    }
    if let Some(rest) = path.strip_prefix("/mnt/") {
        let mut parts = rest.splitn(2, '/');
        let drive = parts.next().unwrap_or_default();
        if drive.len() == 1 && drive.chars().all(|c| c.is_ascii_alphabetic()) {
            let tail = parts.next().unwrap_or_default().trim_end_matches('/').replace('/', "\\");
            return format!("{}:\\{tail}", drive.to_ascii_uppercase());
        }
    }
    let inside = path.trim_end_matches('/').replace('/', "\\");
    format!("\\\\wsl.localhost\\{distro}{inside}")
}

/// A Windows path as WSL reads it: `C:\x` is `/mnt/c/x`; `\\wsl.localhost\<distro>\x` (or
/// `\\wsl$\…`) is `/x`. `None` for anything else (a relative path, another share).
pub fn windows_to_linux(path: &str) -> Option<String> {
    let p = path.replace('\\', "/");
    for share in ["//wsl.localhost/", "//wsl$/"] {
        if let Some(rest) = p.strip_prefix(share) {
            let inside = rest.split_once('/').map_or("", |(_, tail)| tail);
            return Some(format!("/{inside}"));
        }
    }
    if !is_windows_path(&p) {
        return None;
    }
    let drive = p.chars().next()?.to_ascii_lowercase();
    let tail = p.get(2..).unwrap_or_default().trim_start_matches('/').trim_end_matches('/');
    Some(if tail.is_empty() { format!("/mnt/{drive}") } else { format!("/mnt/{drive}/{tail}") })
}

/// Whether `path` starts with a drive letter (`C:`, `C:\…` or `C:/…`).
pub fn is_windows_path(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'\\' || b[2] == b'/')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mounted_drive_maps_both_ways() {
        assert_eq!(linux_to_windows("/mnt/c/Projects/x", "Ubuntu"), "C:\\Projects\\x");
        assert_eq!(windows_to_linux("C:\\Projects\\x").as_deref(), Some("/mnt/c/Projects/x"));
    }

    #[test]
    fn a_folder_inside_the_distro_goes_through_its_share() {
        assert_eq!(linux_to_windows("/home/me/ports", "Ubuntu"), "\\\\wsl.localhost\\Ubuntu\\home\\me\\ports");
        assert_eq!(windows_to_linux("\\\\wsl.localhost\\Ubuntu\\home\\me\\ports").as_deref(), Some("/home/me/ports"));
    }

    #[test]
    fn a_relative_or_foreign_path_does_not_map_back() {
        assert_eq!(windows_to_linux("relative\\x"), None);
        assert!(!is_windows_path("/home/me"));
    }
}
