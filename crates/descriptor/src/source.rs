//! The source a plugin's package may carry, `source/<path>`: the project's files as they were when the package was
//! built (`celobus plugin publish --with-source`), for the owners of a private plugin to take back
//! (`celobus plugin source`). A running plugin needs none of it. The CLI and the platform hold it to the same limits.

use crate::Error;

/// The directory of the source in a package.
pub const DIR: &str = "source";
/// The largest source file.
pub const MAX_FILE: u64 = 5 << 20;
/// The most source files.
pub const MAX_FILES: usize = 2000;
/// The most the source weighs, unpacked.
pub const MAX_BYTES: u64 = 20 << 20;

/// Is a path of a package (relative, with `/`) in the source, or the directory itself?
pub fn contains(path: &str) -> bool {
    path.split('/').next() == Some(DIR)
}

/// The path of a source file in its project: `source/src/main.rs` → `src/main.rs`.
pub fn relative(path: &str) -> Option<&str> {
    path.strip_prefix(DIR)?
        .strip_prefix('/')
        .filter(|rest| !rest.is_empty())
}

/// `E_SOURCE_FILE_SIZE` for a source file of `bytes`.
pub fn too_large(path: &str, bytes: u64) -> Error {
    Error::new(
        "E_SOURCE_FILE_SIZE",
        path,
        format!(
            "{bytes} bytes; a source file is at most {} MiB",
            MAX_FILE >> 20
        ),
    )
}

/// `E_SOURCE_FILES_MANY`: more files than [`MAX_FILES`].
pub fn too_many() -> Error {
    Error::new(
        "E_SOURCE_FILES_MANY",
        DIR,
        format!("more than {MAX_FILES} source files"),
    )
}

/// `E_SOURCE_SIZE`: more than [`MAX_BYTES`] together.
pub fn too_big() -> Error {
    Error::new(
        "E_SOURCE_SIZE",
        DIR,
        format!("the source is more than {} MiB", MAX_BYTES >> 20),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_paths() {
        assert!(contains("source") && contains("source/a") && contains("source/a/b"));
        assert!(!contains("sources/a") && !contains("app/source/a"));
        assert_eq!(relative("source/src/main.rs"), Some("src/main.rs"));
        assert_eq!(relative("source"), None);
        assert_eq!(relative("source/"), None);
        assert_eq!(relative("sources/a"), None);
    }
}
