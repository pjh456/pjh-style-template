//! Integration tests for `.pjh-style.toml` configuration.

use std::fs;
use std::process::Output;

use assert_cmd::Command;
use tempfile::TempDir;

const SENTINEL: &str = "__TOPIC__.example.violation\n";

fn cli() -> Command {
    Command::cargo_bin("__CLI_BIN__").expect("CLI binary is built")
}

fn json_report(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).expect("stdout is valid JSON")
}

fn repo(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().expect("temp dir");
    for (name, text) in files {
        let path = dir.path().join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("parent dir");
        }
        fs::write(&path, text).expect("write file");
    }
    dir
}

fn assert_config_error(output: &Output, case: &str) {
    assert_eq!(
        output.status.code(),
        Some(2),
        "{case}: stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "{case}: stdout must stay empty");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("error: "), "{case}: stderr: {stderr}");
    assert_eq!(stderr.lines().count(), 1, "{case}: stderr: {stderr}");
}

#[test]
fn discovery_from_subdirectory_disables_rules() {
    let dir = repo(&[
        (
            ".pjh-style.toml",
            "version = 1\n\n[rules]\ndisable = [\"__TOPIC__.example\"]\n",
        ),
        ("a.md", SENTINEL),
        ("sub/b.md", SENTINEL),
    ]);
    let output = cli()
        .current_dir(dir.path().join("sub"))
        .args(["check", "--json"])
        .output()
        .expect("run cli");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = json_report(&output);
    assert_eq!(report["files_checked"], 1);
    assert_eq!(report["summary"]["warnings"], 0);
    assert!(report["findings"]
        .as_array()
        .expect("findings array")
        .is_empty());

    // `--only` matching the rule does not re-enable a config-disabled rule.
    let output = cli()
        .current_dir(dir.path().join("sub"))
        .args(["check", "--json", "--only", "__TOPIC__"])
        .output()
        .expect("run cli");
    assert!(output.status.success());
    let report = json_report(&output);
    assert!(report["findings"]
        .as_array()
        .expect("findings array")
        .is_empty());
}

#[test]
fn ignore_skips_traversed_files_but_not_explicit_ones() {
    let dir = repo(&[
        (
            ".pjh-style.toml",
            "version = 1\nignore = [\"gen/**\", \"*.skip.md\"]\n",
        ),
        ("keep.md", SENTINEL),
        ("gen/skipme.md", SENTINEL),
        ("deep/gen.skip.md", SENTINEL),
    ]);
    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--json"])
        .output()
        .expect("run cli");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = json_report(&output);
    // Traversal keeps keep.md and .pjh-style.toml; both ignore globs skip.
    assert_eq!(report["files_checked"], 2);
    let findings = report["findings"].as_array().expect("findings array");
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["path"], "keep.md");

    // An explicitly passed ignored file is still checked.
    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--json", "gen/skipme.md"])
        .output()
        .expect("run cli");
    assert!(output.status.success());
    let report = json_report(&output);
    assert_eq!(report["files_checked"], 1);
    let findings = report["findings"].as_array().expect("findings array");
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["path"], "gen/skipme.md");
}

#[test]
fn config_flag_replaces_discovery() {
    let dir = repo(&[
        (
            ".pjh-style.toml",
            "version = 1\n\n[rules]\ndisable = [\"__TOPIC__\"]\n",
        ),
        ("plain.toml", "version = 1\n"),
        ("a.md", SENTINEL),
    ]);
    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--json"])
        .output()
        .expect("run cli");
    assert!(output.status.success());
    assert!(json_report(&output)["findings"]
        .as_array()
        .expect("findings array")
        .is_empty());

    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--json", "--config", "plain.toml"])
        .output()
        .expect("run cli");
    assert!(output.status.success());
    let report = json_report(&output);
    assert_eq!(report["summary"]["warnings"], 1);

    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--json", "--config", "missing.toml"])
        .output()
        .expect("run cli");
    assert_config_error(&output, "missing --config");
}

#[test]
fn bad_configs_exit_2_with_one_error_line() {
    let cases: &[(&str, &str)] = &[
        ("malformed", "version = 1\nignore = [\n"),
        ("unknown top-level key", "version = 1\nbogus = true\n"),
        ("unknown rules key", "version = 1\n\n[rules]\nbogus = []\n"),
        ("wrong version", "version = 2\n"),
        ("missing version", "ignore = []\n"),
        ("non-string ignore item", "version = 1\nignore = [1]\n"),
        ("invalid glob", "version = 1\nignore = [\"[bad\"]\n"),
        (
            "empty disable prefix",
            "version = 1\n\n[rules]\ndisable = [\"\"]\n",
        ),
    ];
    for (case, text) in cases {
        let dir = repo(&[(".pjh-style.toml", text), ("a.md", SENTINEL)]);
        let output = cli()
            .current_dir(dir.path())
            .args(["check", "--json"])
            .output()
            .expect("run cli");
        assert_config_error(&output, case);
    }
}

#[test]
fn stdin_check_obeys_config_disable() {
    // Discovered config from the working directory.
    let dir = repo(&[(
        ".pjh-style.toml",
        "version = 1\n\n[rules]\ndisable = [\"__TOPIC__.example\"]\n",
    )]);
    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--stdin", "--name", "doc.md", "--json"])
        .write_stdin(SENTINEL)
        .output()
        .expect("run cli");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = json_report(&output);
    assert_eq!(report["files_checked"], 1);
    assert!(report["findings"]
        .as_array()
        .expect("findings array")
        .is_empty());

    // Explicit --config as well.
    let dir = repo(&[(
        "alt.toml",
        "version = 1\n\n[rules]\ndisable = [\"__TOPIC__\"]\n",
    )]);
    let config_path = dir.path().join("alt.toml");
    let output = cli()
        .args([
            "check",
            "--stdin",
            "--name",
            "doc.md",
            "--json",
            "--config",
            config_path.to_str().expect("path"),
        ])
        .write_stdin(SENTINEL)
        .output()
        .expect("run cli");
    assert!(output.status.success());
    assert!(json_report(&output)["findings"]
        .as_array()
        .expect("findings array")
        .is_empty());

    // Control: no config keeps the finding.
    let dir = repo(&[("a.md", SENTINEL)]);
    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--stdin", "--name", "doc.md", "--json"])
        .write_stdin(SENTINEL)
        .output()
        .expect("run cli");
    assert!(output.status.success());
    assert_eq!(json_report(&output)["summary"]["warnings"], 1);
}
