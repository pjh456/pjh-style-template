//! `.pjh-style.toml` configuration: schema version 1, upward discovery, and
//! validation. Kept free of CLI parsing so other tools can reuse it.

use std::fs;
use std::path::Path;

use anyhow::Context as _;
use serde::Deserialize;

/// Config file name, discovered from the working directory upward.
pub const FILE_NAME: &str = ".pjh-style.toml";

/// Only this config schema version is supported.
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    version: u32,
    #[serde(default)]
    ignore: Vec<String>,
    #[serde(default)]
    rules: RawRules,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRules {
    #[serde(default)]
    disable: Vec<String>,
}

/// Parsed `.pjh-style.toml`. The CLI maps `disable` prefixes onto rule
/// filtering and `ignore` globs onto directory traversal.
#[derive(Debug, Clone, Default)]
pub struct Config {
    /// Glob patterns skipped while walking directories.
    pub ignore: Vec<String>,
    /// Rule code prefixes disabled in addition to CLI filtering.
    pub disable: Vec<String>,
}

impl Config {
    /// Look for `FILE_NAME` starting at `cwd` and walking parent directories
    /// upward, using the first file found; `Ok(None)` when no ancestor has
    /// one.
    pub fn discover(cwd: &Path) -> anyhow::Result<Option<Config>> {
        let mut dir = Some(cwd.to_path_buf());
        while let Some(current) = dir {
            let candidate = current.join(FILE_NAME);
            if candidate.is_file() {
                return Ok(Some(Config::load(&candidate)?));
            }
            dir = current.parent().map(Path::to_path_buf);
        }
        Ok(None)
    }

    /// Load and validate exactly one config file.
    pub fn load(path: impl AsRef<Path>) -> anyhow::Result<Config> {
        let path = path.as_ref();
        let text = fs::read_to_string(path)
            .with_context(|| format!("cannot read config {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("invalid config {}", path.display()))
    }

    fn parse(text: &str) -> anyhow::Result<Config> {
        let raw: RawConfig = toml::from_str(text)?;
        if raw.version != SCHEMA_VERSION {
            anyhow::bail!(
                "unsupported config version {}, only {} is supported",
                raw.version,
                SCHEMA_VERSION
            );
        }
        for prefix in &raw.rules.disable {
            if prefix.is_empty() {
                anyhow::bail!("rules.disable entries must not be empty");
            }
        }
        for pattern in &raw.ignore {
            globset::Glob::new(pattern)
                .with_context(|| format!("invalid ignore glob {pattern:?}"))?;
        }
        Ok(Config {
            ignore: raw.ignore,
            disable: raw.rules.disable,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_full_config() {
        let config = Config::parse(
            "version = 1\nignore = [\"vendor/**\", \"*.generated.md\"]\n\n[rules]\ndisable = [\"__TOPIC__.example\"]\n",
        )
        .expect("parse");
        assert_eq!(config.ignore, vec!["vendor/**", "*.generated.md"]);
        assert_eq!(config.disable, vec!["__TOPIC__.example"]);
    }

    #[test]
    fn parse_minimal_config_is_empty() {
        let config = Config::parse("version = 1\n").expect("parse");
        assert!(config.ignore.is_empty());
        assert!(config.disable.is_empty());
    }

    #[test]
    fn parse_rejects_bad_configs() {
        let bad = [
            "version = 2\n",
            "ignore = []\n",
            "version = 1\nbogus = true\n",
            "version = 1\n\n[rules]\nbogus = []\n",
            "version = 1\nignore = [1]\n",
            "version = 1\nignore = [\"[bad\"]\n",
            "version = 1\n\n[rules]\ndisable = [\"\"]\n",
            "version = 1\nignore = [\n",
        ];
        for text in bad {
            assert!(Config::parse(text).is_err(), "accepted: {text:?}");
        }
    }

    #[test]
    fn load_reads_file_and_reports_missing() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, "version = 1\nignore = [\"a.md\"]\n").expect("write config");
        let config = Config::load(&path).expect("load");
        assert_eq!(config.ignore, vec!["a.md"]);

        let missing = dir.path().join("missing.toml");
        let error = Config::load(&missing).expect_err("missing file");
        assert!(
            error.to_string().contains("cannot read config"),
            "{error:#}"
        );
    }

    #[test]
    fn discover_finds_config_in_ancestor() {
        let dir = tempfile::tempdir().expect("temp dir");
        let nested = dir.path().join("a").join("b");
        fs::create_dir_all(&nested).expect("create nested");
        fs::write(
            dir.path().join(FILE_NAME),
            "version = 1\n\n[rules]\ndisable = [\"__TOPIC__\"]\n",
        )
        .expect("write config");
        let config = Config::discover(&nested).expect("discover").expect("found");
        assert_eq!(config.disable, vec!["__TOPIC__"]);
    }
}
