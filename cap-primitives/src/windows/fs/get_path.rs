use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// Calculates system path of `file`.
///
/// This function will automatically strip the extended prefix from the
/// resultant path to allow for joining this resultant path with relative
/// components.
pub(crate) fn get_path(file: &fs::File) -> io::Result<PathBuf> {
    // get system path to the handle
    let path = winx::file::get_file_path(file)?;

    // strip extended prefix; otherwise we will error out on any relative
    // components with `out_path`
    let wide: Vec<_> = path.as_os_str().encode_wide().collect();
    let wide_final = remove_extended_prefix(&wide);
    Ok(PathBuf::from(OsString::from_wide(&wide_final)))
}

/// Remove or translate the extended-length prefix (`\\?\`) in a final path
/// returned by `GetFinalPathNameByHandleW`, so the result can be joined with
/// relative components.
///
/// Extended paths come in several forms:
///
/// - `\\?\C:\dir\file` is a drive-letter path; drop the prefix.
/// - `\\?\UNC\server\share\dir` is a network-share path; translate the
///   `\\?\UNC\` prefix to `\\` so the result is `\\server\share\dir`.
///   Merely dropping the first four characters would produce
///   `\UNC\server\share\dir`, a rooted path with no authority that Windows
///   rejects.
/// - Other extended paths, such as `\\?\Volume{GUID}\path`, name a device
///   and have no equivalent plain path; leave them unchanged rather than
///   stripping the prefix and ruining the path.
fn remove_extended_prefix(wide: &[u16]) -> Vec<u16> {
    const EXTENDED_PREFIX: &[u16] = &['\\' as u16, '\\' as _, '?' as _, '\\' as _];
    if !wide.starts_with(EXTENDED_PREFIX) {
        return wide.to_vec();
    }
    let rest = &wide[EXTENDED_PREFIX.len()..];
    // `\\?\UNC\server\share` -> `\\server\share`
    fn eq_ignore_ascii_case(unit: u16, c: char) -> bool {
        unit == c as u16 || unit == c.to_ascii_uppercase() as u16
    }
    let is_unc = rest.len() > 4
        && eq_ignore_ascii_case(rest[0], 'u')
        && eq_ignore_ascii_case(rest[1], 'n')
        && eq_ignore_ascii_case(rest[2], 'c')
        && rest[3] == '\\' as u16;
    if is_unc {
        let mut result = vec!['\\' as u16, '\\' as u16];
        result.extend_from_slice(&rest[4..]);
        result
    } else if rest.len() >= 2
        && (('A' as u16..='Z' as u16).contains(&rest[0])
            || ('a' as u16..='z' as u16).contains(&rest[0]))
        && rest[1] == ':' as u16
    {
        // `\\?\C:\...` -> `C:\...`
        rest.to_vec()
    } else {
        // Device paths such as `\\?\Volume{GUID}\...` have no plain
        // equivalent; leave them unchanged.
        wide.to_vec()
    }
}

/// Convenience function for calling `get_path` and concatenating the result
/// with `path`.
pub(super) fn concatenate(file: &fs::File, path: &Path) -> io::Result<PathBuf> {
    let file_path = get_path(file)?;
    Ok(file_path.join(path))
}

#[cfg(test)]
mod tests {
    use super::remove_extended_prefix;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn text(wide: &[u16]) -> String {
        String::from_utf16_lossy(wide)
    }

    #[test]
    fn drive_letter_extended_path_has_prefix_dropped() {
        assert_eq!(
            text(&remove_extended_prefix(&wide(r"\\?\C:\dir\file"))),
            r"C:\dir\file"
        );
    }

    #[test]
    fn unc_extended_path_is_translated_to_a_plain_unc_path() {
        assert_eq!(
            text(&remove_extended_prefix(&wide(r"\\?\UNC\server\share\dir"))),
            r"\\server\share\dir"
        );
    }

    #[test]
    fn volume_device_path_is_left_unchanged() {
        let path = r"\\?\Volume{b75e2c83-0000-0000-0000-602f00000000}\Test\Foo.txt";
        assert_eq!(text(&remove_extended_prefix(&wide(path))), path);
    }

    #[test]
    fn plain_path_is_left_unchanged() {
        assert_eq!(
            text(&remove_extended_prefix(&wide(r"C:\dir\file"))),
            r"C:\dir\file"
        );
    }
}
