//! Repository snapshot loaded once and shared by all rules.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};

/// Options for [`Context::from_paths`].
#[derive(Debug, Clone, Default)]
pub struct LoadOptions {
    /// Glob patterns skipped during directory traversal; a matching
    /// directory is pruned with its whole subtree. Explicit file
    /// arguments are always checked; invalid patterns fail the load.
    pub ignore: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SourceFile {
    path: PathBuf,
    text: String,
}

impl SourceFile {
    pub fn new(path: impl Into<PathBuf>, text: impl Into<String>) -> Self {
        SourceFile {
            path: path.into(),
            text: text.into(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

#[derive(Debug)]
pub struct Context {
    files: Vec<SourceFile>,
}

/// Directory names skipped during traversal, independent of the working
/// directory.
const SKIP_DIRS: [&str; 8] = [
    ".git",
    "target",
    "node_modules",
    "dist",
    "build",
    ".cache",
    "vendor",
    ".venv",
];

impl Context {
    /// Load every explicit path into one context, sorted by display path.
    ///
    /// Each path may be a directory or a regular file. Explicit path errors
    /// (missing, unreadable, non-UTF-8) fail; directory traversal skips
    /// symlinks and non-UTF-8 files and propagates other IO errors.
    pub fn from_paths(paths: &[PathBuf], options: &LoadOptions) -> anyhow::Result<Self> {
        let ignore = compile_ignore(&options.ignore)?;
        let mut files = Vec::new();
        for path in paths {
            let meta = fs::metadata(path)
                .with_context(|| format!("cannot read path {}", path.display()))?;
            if meta.is_dir() {
                let mut prefix = normalize(path);
                prefix = prefix.trim_end_matches('/').to_string();
                if prefix == "." {
                    prefix.clear();
                }
                collect_dir(path, &prefix, &ignore, &mut files)?;
            } else if meta.is_file() {
                let text = fs::read_to_string(path)
                    .with_context(|| format!("cannot read file {}", path.display()))?;
                files.push(SourceFile::new(normalize(path), text));
            } else {
                anyhow::bail!("path is neither a file nor a directory: {}", path.display());
            }
        }
        // Repeated or overlapping explicit paths must not load the same
        // display path twice; keep the first occurrence.
        let mut seen = std::collections::HashSet::new();
        files.retain(|file| seen.insert(file.path().to_string_lossy().into_owned()));
        files.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(Context { files })
    }

    /// Wrap one in-memory document, e.g. stdin named by `--name`.
    pub fn from_text(name: impl Into<String>, text: impl Into<String>) -> Self {
        let name: String = name.into();
        Context {
            files: vec![SourceFile::new(name, text)],
        }
    }

    pub fn files(&self) -> &[SourceFile] {
        &self.files
    }
}

fn collect_dir(
    root: &Path,
    prefix: &str,
    ignore: &GlobSet,
    files: &mut Vec<SourceFile>,
) -> anyhow::Result<()> {
    let entries =
        fs::read_dir(root).with_context(|| format!("cannot read directory {}", root.display()))?;
    for entry in entries {
        let entry = entry.with_context(|| format!("cannot read entry in {}", root.display()))?;
        let file_type = entry
            .file_type()
            .with_context(|| format!("cannot read type of {}", entry.path().display()))?;
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if file_type.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            let child = join_display(prefix, &name);
            if ignore.is_match(&child) {
                continue;
            }
            collect_dir(&path, child.as_str(), ignore, files)?;
        } else if file_type.is_file() {
            let display = join_display(prefix, &name);
            if ignore.is_match(&display) {
                continue;
            }
            let text = match fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) if error.kind() == ErrorKind::InvalidData => continue,
                Err(error) => {
                    return Err(
                        anyhow::Error::new(error).context(format!("cannot read file {display}"))
                    )
                }
            };
            files.push(SourceFile::new(display, text));
        }
    }
    Ok(())
}

/// Compile ignore globs once per load; an invalid pattern fails the load.
fn compile_ignore(patterns: &[String]) -> anyhow::Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let glob = GlobBuilder::new(pattern.as_str())
            .build()
            .with_context(|| format!("invalid ignore glob {pattern:?}"))?;
        builder.add(glob);
    }
    builder.build().context("invalid ignore globs")
}

/// Normalize a supplied path for display: `/` separators, one leading `./`
/// stripped. Returns `.` for the current directory itself.
fn normalize(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    text.strip_prefix("./").unwrap_or(&text).to_string()
}

/// Join a directory display prefix and an entry name with `/`.
fn join_display(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_strips_leading_dot_slash() {
        assert_eq!(normalize(Path::new("./README.md")), "README.md");
        assert_eq!(normalize(Path::new("docs/README.md")), "docs/README.md");
        assert_eq!(normalize(Path::new(".")), ".");
        assert_eq!(normalize(Path::new("a\\b\\c.md")), "a/b/c.md");
    }

    #[test]
    fn from_text_is_one_file() {
        let ctx = Context::from_text("doc.md", "text");
        assert_eq!(ctx.files().len(), 1);
        assert_eq!(ctx.files()[0].path(), Path::new("doc.md"));
        assert_eq!(ctx.files()[0].text(), "text");
    }

    #[test]
    fn from_paths_sorts_and_keeps_directory_prefix() {
        let dir = tempfile::tempdir().expect("temp dir");
        fs::create_dir(dir.path().join("docs")).expect("create docs");
        fs::write(dir.path().join("docs/b.md"), "b").expect("write b");
        fs::write(dir.path().join("docs/a.md"), "a").expect("write a");
        let root = format!("{}/", dir.path().join("docs").display());
        let ctx = Context::from_paths(&[PathBuf::from(root)], &LoadOptions::default())
            .expect("load docs");
        let paths: Vec<String> = ctx
            .files()
            .iter()
            .map(|file| file.path().to_string_lossy().into_owned())
            .collect();
        let prefix = dir.path().join("docs").to_string_lossy().replace('\\', "/");
        assert_eq!(
            paths,
            vec![format!("{prefix}/a.md"), format!("{prefix}/b.md")]
        );
    }

    #[test]
    fn from_paths_applies_ignore_to_traversal_only() {
        let dir = tempfile::tempdir().expect("temp dir");
        fs::create_dir(dir.path().join("gen")).expect("create gen");
        fs::write(dir.path().join("keep.md"), "k").expect("write keep");
        fs::write(dir.path().join("gen/skip.md"), "s").expect("write skip");
        fs::write(dir.path().join("deep.skip.md"), "d").expect("write deep");
        let options = LoadOptions {
            ignore: vec!["**/gen/**".into(), "**/*.skip.md".into()],
        };
        let ctx = Context::from_paths(&[PathBuf::from(dir.path())], &options).expect("load dir");
        let paths: Vec<String> = ctx
            .files()
            .iter()
            .map(|file| file.path().to_string_lossy().into_owned())
            .collect();
        assert_eq!(paths.len(), 1, "paths: {paths:?}");
        assert!(paths[0].ends_with("keep.md"), "paths: {paths:?}");

        let skipped = dir.path().join("gen/skip.md");
        let ctx = Context::from_paths(&[skipped], &options).expect("load explicit file");
        assert_eq!(ctx.files().len(), 1);
    }

    #[test]
    fn from_paths_dedupes_repeated_and_overlapping_explicit_paths() {
        let dir = tempfile::tempdir().expect("temp dir");
        fs::write(dir.path().join("a.md"), "a").expect("write a");
        fs::write(dir.path().join("b.md"), "b").expect("write b");
        let a = dir.path().join("a.md");
        let ctx = Context::from_paths(
            &[
                a.clone(),
                a.clone(),
                dir.path().to_path_buf(),
                dir.path().to_path_buf(),
            ],
            &LoadOptions::default(),
        )
        .expect("load paths");
        let paths: Vec<String> = ctx
            .files()
            .iter()
            .map(|file| file.path().to_string_lossy().into_owned())
            .collect();
        assert_eq!(paths.len(), 2, "paths: {paths:?}");
    }

    #[test]
    fn from_paths_rejects_invalid_ignore_glob() {
        let dir = tempfile::tempdir().expect("temp dir");
        fs::write(dir.path().join("a.md"), "a").expect("write a");
        let options = LoadOptions {
            ignore: vec!["[bad".into()],
        };
        let error =
            Context::from_paths(&[PathBuf::from(dir.path())], &options).expect_err("invalid glob");
        assert!(
            error.to_string().contains("invalid ignore glob"),
            "{error:#}"
        );
    }
}
