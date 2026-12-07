//! Typed-path handling for the data selection page (utility.dart).

use std::path::{Path, PathBuf};

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}

/// Cleans up a path typed or pasted into a text field: trims surrounding
/// whitespace, expands a leading ~ to the home directory, and strips trailing
/// separators.
pub fn normalize_typed_path(path: &str) -> PathBuf {
    let v = path.trim();
    let expanded = match (v, home_dir()) {
        ("~", Some(h)) => h,
        (s, Some(h)) if s.starts_with("~/") || s.starts_with("~\\") => h.join(&s[2..]),
        (s, _) => PathBuf::from(s),
    };
    // PathBuf::components drops trailing separators and "." segments
    expanded.components().collect()
}

/// Resolves a typed path to an absolute path that satisfies `exists`.  The
/// path is tried as typed first; if it's relative and not found, it's tried
/// relative to the home directory, so "mydb" finds ~/mydb.  (An app launched
/// from the Finder has "/" as its working directory.)
pub fn resolve_typed_path(value: &str, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let v = normalize_typed_path(value);
    if v.as_os_str().is_empty() {
        return None;
    }
    if exists(&v) {
        return Some(std::path::absolute(&v).unwrap_or(v));
    }
    if v.is_relative() {
        let h = home_dir()?.join(&v);
        if exists(&h) {
            return Some(h);
        }
    }
    None
}

/// True if `dir` is an annotations database: a fjall database folder, which
/// fjall marks with a file named "version".
pub fn is_annotations_database(dir: &Path) -> bool {
    dir.join("version").is_file()
}

pub fn resolve_typed_file(value: &str) -> Option<PathBuf> {
    resolve_typed_path(value, Path::is_file)
}

/// Only database folders count, so the folders typed on the way to the real
/// path (/Users, /Users/me, ...) are never selected.
pub fn resolve_typed_database(value: &str) -> Option<PathBuf> {
    resolve_typed_path(value, is_annotations_database)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes() {
        let home = home_dir().unwrap();
        assert_eq!(normalize_typed_path("  ~/a/b/  "), home.join("a/b"));
        assert_eq!(normalize_typed_path("~"), home);
        assert_eq!(normalize_typed_path("/x/./y/"), PathBuf::from("/x/y"));
        assert_eq!(normalize_typed_path("   "), PathBuf::new());
    }

    #[test]
    fn resolves_files_and_databases() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("hits.domtblout");
        std::fs::write(&f, "x").unwrap();
        let db = dir.path().join("db");
        std::fs::create_dir(&db).unwrap();
        assert_eq!(resolve_typed_file(&format!(" {} ", f.display())), Some(f.clone()));
        assert_eq!(resolve_typed_file(&dir.path().display().to_string()), None); // a folder isn't a file
        assert_eq!(resolve_typed_database(&db.display().to_string()), None); // no version file yet
        std::fs::write(db.join("version"), "1").unwrap();
        assert_eq!(resolve_typed_database(&format!("{}/", db.display())), Some(db));
        assert_eq!(resolve_typed_file(""), None);
        assert_eq!(resolve_typed_file("no-such-file-anywhere-xyz"), None);
    }
}
