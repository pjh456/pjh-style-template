//! Repository snapshot loaded once and shared by all rules.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SourceFile {
    path: PathBuf,
    text: String,
}

impl SourceFile {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

#[derive(Debug)]
pub struct Context {
    root: PathBuf,
    files: Vec<SourceFile>,
}

impl Context {
    /// Load UTF-8 files under `root`, skipping build and vendor directories.
    pub fn load(root: &Path) -> Self {
        let mut files = Vec::new();
        collect_files(root, root, &mut files);
        files.sort_by(|left, right| left.path.cmp(&right.path));
        Context {
            root: root.to_path_buf(),
            files,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn files(&self) -> &[SourceFile] {
        &self.files
    }
}

fn collect_files(root: &Path, dir: &Path, files: &mut Vec<SourceFile>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if file_type.is_dir() {
            if matches!(
                name.as_ref(),
                ".git" | "target" | "node_modules" | "dist" | "build"
            ) {
                continue;
            }
            collect_files(root, &path, files);
        } else if file_type.is_file() {
            if let Ok(text) = fs::read_to_string(&path) {
                let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                files.push(SourceFile {
                    path: relative,
                    text,
                });
            }
        }
    }
}
