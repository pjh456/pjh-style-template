//! Integration tests for the generated CLI binary.

use std::fs;
use std::process::Output;

use assert_cmd::Command;
use tempfile::TempDir;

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

#[test]
fn check_directory_counts_files() {
    let dir = repo(&[("a.md", "alpha\n"), ("sub/b.md", "beta\n")]);
    let output = cli()
        .args(["check", "--json", dir.path().to_str().unwrap()])
        .output()
        .expect("run cli");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = json_report(&output);
    assert_eq!(report["schema_version"], "1");
    assert_eq!(report["files_checked"], 2);
    assert_eq!(report["summary"]["errors"], 0);
    assert_eq!(report["summary"]["warnings"], 0);
    assert_eq!(
        report["findings"].as_array().expect("findings array").len(),
        0
    );
}

#[test]
fn check_empty_directory_is_ok() {
    let dir = TempDir::new().expect("temp dir");
    let output = cli()
        .args(["check", "--json", dir.path().to_str().unwrap()])
        .output()
        .expect("run cli");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = json_report(&output);
    assert_eq!(report["schema_version"], "1");
    assert_eq!(report["files_checked"], 0);
    assert_eq!(report["summary"]["errors"], 0);
    assert_eq!(report["summary"]["warnings"], 0);
    assert!(report["findings"]
        .as_array()
        .expect("findings array")
        .is_empty());
}

#[test]
fn check_single_file_and_multiple_paths() {
    let dir = repo(&[
        ("solo.md", "one\n"),
        ("more/c.md", "three\n"),
        ("more/d.md", "four\n"),
    ]);
    let solo = dir.path().join("solo.md");
    let output = cli()
        .args(["check", "--json", solo.to_str().unwrap()])
        .output()
        .expect("run cli");
    assert!(output.status.success());
    assert_eq!(json_report(&output)["files_checked"], 1);

    let output = cli()
        .args([
            "check",
            "--json",
            solo.to_str().unwrap(),
            dir.path().join("more").to_str().unwrap(),
        ])
        .output()
        .expect("run cli");
    assert!(output.status.success());
    assert_eq!(json_report(&output)["files_checked"], 3);
}

#[test]
fn check_default_path_is_current_dir() {
    let dir = repo(&[("only.md", "x\n")]);
    let output = cli()
        .args(["check", "--json"])
        .current_dir(dir.path())
        .output()
        .expect("run cli");
    assert!(output.status.success());
    assert_eq!(json_report(&output)["files_checked"], 1);
}

#[test]
fn check_stdin_reads_one_document() {
    let output = cli()
        .args(["check", "--stdin", "--name", "doc.md", "--json"])
        .write_stdin("hello\n")
        .output()
        .expect("run cli");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(json_report(&output)["files_checked"], 1);

    let output = cli()
        .args(["check", "--stdin", "--json"])
        .write_stdin("hello\n")
        .output()
        .expect("run cli");
    assert!(output.status.success());
    assert_eq!(json_report(&output)["files_checked"], 1);
}

#[test]
fn check_stdin_flag_conflicts() {
    let dir = repo(&[("a.md", "a\n")]);
    let output = cli()
        .args(["check", "--stdin", dir.path().to_str().unwrap()])
        .output()
        .expect("run cli");
    assert_eq!(output.status.code(), Some(2));

    let output = cli()
        .args(["check", "--name", "x.md"])
        .output()
        .expect("run cli");
    assert_eq!(output.status.code(), Some(2));

    // A logical name needs --stdin; positional paths conflict with it.
    let output = cli()
        .args([
            "check",
            "--name",
            "x.md",
            dir.path().join("a.md").to_str().unwrap(),
        ])
        .output()
        .expect("run cli");
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn check_missing_path_exits_2_without_report() {
    let dir = repo(&[]);
    let missing = dir.path().join("nope.md");
    assert!(!missing.exists());
    let output = cli()
        .args(["check", "--json", missing.to_str().unwrap()])
        .output()
        .expect("run cli");
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty(), "stdout must stay empty on error");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("error: "), "stderr: {stderr}");
}

#[test]
fn check_explicit_non_utf8_file_exits_2() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("bad.md");
    fs::write(&path, [0xff_u8, 0xfe, 0x00]).expect("write bytes");
    let output = cli()
        .args(["check", "--json", path.to_str().unwrap()])
        .output()
        .expect("run cli");
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("error: "), "stderr: {stderr}");
}

#[test]
fn check_walk_skips_default_dirs_and_non_utf8_files() {
    let dir = repo(&[
        ("keep.md", "keep\n"),
        ("target/hidden.txt", "hidden\n"),
        ("node_modules/dep.js", "dep\n"),
        ("dist/built.md", "built\n"),
        (".cache/c.txt", "cache\n"),
        ("vendor/v.txt", "vendor\n"),
        (".venv/w.txt", "venv\n"),
        ("build/b.txt", "build\n"),
        (".git/g.txt", "git\n"),
    ]);
    fs::write(dir.path().join("binary.md"), [0xff_u8, 0xfe]).expect("write bytes");
    let output = cli()
        .args(["check", "--json", dir.path().to_str().unwrap()])
        .output()
        .expect("run cli");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(json_report(&output)["files_checked"], 1);
}

#[cfg(unix)]
#[test]
fn check_walk_skips_symlinks_and_explicit_paths_follow_them() {
    let dir = TempDir::new().expect("temp dir");
    fs::create_dir(dir.path().join("d")).expect("create dir");
    fs::write(
        dir.path().join("d/f.md"),
        "__TOPIC__.example.violation x\n",
    )
    .expect("write f");
    fs::write(dir.path().join("plain.md"), "ok\n").expect("write plain");
    std::os::unix::fs::symlink(
        dir.path().join("d/f.md"),
        dir.path().join("top.md"),
    )
    .expect("link file");
    std::os::unix::fs::symlink("d", dir.path().join("topdir")).expect("link dir");

    // Traversal sees plain.md and d/f.md; both symlinks are skipped.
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
    assert_eq!(report["files_checked"], 2);
    let paths: Vec<String> = report["findings"]
        .as_array()
        .expect("findings array")
        .iter()
        .map(|finding| finding["path"].as_str().expect("path").to_string())
        .collect();
    assert_eq!(paths, vec!["d/f.md".to_string()]);

    // An explicit symlink path is followed and keeps the supplied name.
    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--json", "top.md"])
        .output()
        .expect("run cli");
    assert!(output.status.success());
    let report = json_report(&output);
    assert_eq!(report["files_checked"], 1);
    assert_eq!(report["findings"][0]["path"], "top.md");
}

#[test]
fn check_stdin_line_numbers_survive_crlf_and_missing_final_newline() {
    // CRLF line endings: \r is stripped, line numbers still count lines.
    let output = cli()
        .args(["check", "--stdin", "--json"])
        .write_stdin("clean\r\n__TOPIC__.example.violation hit\r\n")
        .output()
        .expect("run cli");
    assert!(output.status.success());
    let report = json_report(&output);
    assert_eq!(report["findings"][0]["line"], 2);

    // No trailing newline: the final line is still scanned.
    let output = cli()
        .args(["check", "--stdin", "--json"])
        .write_stdin("one\ntwo\n__TOPIC__.example.violation")
        .output()
        .expect("run cli");
    assert!(output.status.success());
    let report = json_report(&output);
    assert_eq!(report["findings"][0]["line"], 3);

    // Empty document: one checked file, no findings.
    let output = cli()
        .args(["check", "--stdin", "--json"])
        .write_stdin("")
        .output()
        .expect("run cli");
    assert!(output.status.success());
    let report = json_report(&output);
    assert_eq!(report["files_checked"], 1);
    assert!(report["findings"]
        .as_array()
        .expect("findings array")
        .is_empty());
}

#[test]
fn check_strict_fails_on_findings() {
    let dir = repo(&[("clean.md", "clean\n")]);
    let output = cli()
        .args(["check", "--strict", dir.path().to_str().unwrap()])
        .output()
        .expect("run cli");
    assert!(output.status.success());

    let dir = repo(&[("hit.md", "__TOPIC__.example.violation\n")]);
    let output = cli()
        .args(["check", "--strict", dir.path().to_str().unwrap()])
        .output()
        .expect("run cli");
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn check_rule_panic_exits_2_with_one_error_line() {
    let dir = repo(&[("p.md", "x\n__TOPIC__.example.panic\n")]);
    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--json"])
        .output()
        .expect("run cli");
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty(), "stdout must stay empty on error");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        stderr,
        "error: rule __TOPIC__.example.rule panicked: example rule panic sentinel\n",
        "stderr: {stderr}"
    );
}

fn sentinel_dir() -> TempDir {
    repo(&[("a.md", "clean\n__TOPIC__.example.violation one\n")])
}

#[test]
fn check_sentinel_json_report() {
    let dir = sentinel_dir();
    let output = cli()
        .current_dir(dir.path())
        .args(["check"])
        .output()
        .expect("run cli");
    assert!(
        output.status.success(),
        "warnings alone exit 0; stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--strict", "--json"])
        .output()
        .expect("run cli");
    assert_eq!(output.status.code(), Some(1));
    let report = json_report(&output);
    assert_eq!(report["schema_version"], "1");
    assert_eq!(report["files_checked"], 1);
    assert_eq!(report["summary"]["errors"], 0);
    assert_eq!(report["summary"]["warnings"], 1);
    let finding = &report["findings"][0];
    assert_eq!(finding["severity"], "warning");
    assert_eq!(finding["path"], "a.md");
    assert_eq!(finding["line"], 2);
    assert_eq!(finding["message"], "example rule sentinel found");
    assert_eq!(
        finding["fix"],
        "remove the __TOPIC__.example.violation marker"
    );
    let code = finding["code"].as_str().expect("code");
    assert!(code.ends_with(".example.rule"), "code: {code}");
    assert!(
        !code.contains("violation"),
        "raw finding code leaked into report: {code}"
    );
}

#[test]
fn check_human_output_shows_fix_and_summary() {
    let dir = sentinel_dir();
    let output = cli()
        .current_dir(dir.path())
        .args(["check"])
        .output()
        .expect("run cli");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("a.md:2: warning: example rule sentinel found [__TOPIC__.example.rule]"),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains("  fix: remove the __TOPIC__.example.violation marker"),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains("checked 1 files: 0 error(s), 1 warning(s)"),
        "stdout: {stdout}"
    );
}

#[test]
fn check_github_output_is_workflow_lines_only() {
    let dir = repo(&[(
        "a.md",
        "__TOPIC__.example.violation one\nmid\n__TOPIC__.example.violation two\n",
    )]);
    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--format", "github"])
        .output()
        .expect("run cli");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout,
        "::warning file=a.md,line=1::example rule sentinel found [__TOPIC__.example.rule]\n\
         ::warning file=a.md,line=3::example rule sentinel found [__TOPIC__.example.rule]\n"
    );
    assert!(!stdout.contains("checked"), "stdout: {stdout}");
}

#[test]
fn check_github_clean_input_prints_nothing() {
    let dir = repo(&[("clean.md", "clean\n")]);
    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--format", "github"])
        .output()
        .expect("run cli");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stdout.is_empty(),
        "stdout: {:?}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn check_json_flag_matches_format_json_and_conflicts() {
    let dir = sentinel_dir();
    let short = cli()
        .current_dir(dir.path())
        .args(["check", "--json"])
        .output()
        .expect("run cli");
    let long = cli()
        .current_dir(dir.path())
        .args(["check", "--format", "json"])
        .output()
        .expect("run cli");
    assert!(short.status.success());
    assert_eq!(short.stdout, long.stdout);

    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--json", "--format", "human"])
        .output()
        .expect("run cli");
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn check_only_and_skip_filter_rules() {
    let dir = sentinel_dir();
    let count = |extra: &[&str]| -> usize {
        let mut args = vec!["check", "--json"];
        args.extend_from_slice(extra);
        let output = cli()
            .current_dir(dir.path())
            .args(&args)
            .output()
            .expect("run cli");
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report = json_report(&output);
        report["findings"].as_array().expect("findings array").len()
    };
    assert_eq!(count(&["--only", "__TOPIC__"]), 1);
    assert_eq!(count(&["--only", "nomatch"]), 0);
    assert_eq!(count(&["--skip", "__TOPIC__"]), 0);
    assert_eq!(count(&["--only", "__TOPIC__", "--skip", "__TOPIC__"]), 0);

    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--only", ""])
        .output()
        .expect("run cli");
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn check_findings_sorted_by_path_line_code_message() {
    let dir = repo(&[
        ("b.md", "__TOPIC__.example.violation first\nplain\n"),
        (
            "a.md",
            "x\n__TOPIC__.example.violation second\ny\n__TOPIC__.example.violation third\n",
        ),
    ]);
    let output = cli()
        .current_dir(dir.path())
        .args(["check", "--json"])
        .output()
        .expect("run cli");
    assert!(output.status.success());
    let report = json_report(&output);
    let findings = report["findings"].as_array().expect("findings array");
    let lines: Vec<(String, u64)> = findings
        .iter()
        .map(|finding| {
            (
                finding["path"].as_str().expect("path").to_string(),
                finding["line"].as_u64().expect("line"),
            )
        })
        .collect();
    assert_eq!(
        lines,
        vec![
            ("a.md".to_string(), 2),
            ("a.md".to_string(), 4),
            ("b.md".to_string(), 1),
        ]
    );
}

#[test]
fn require_gates_version() {
    let output = cli()
        .args(["require", "--min", "0.1.0"])
        .output()
        .expect("run cli");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let output = cli()
        .args(["require", "--min", "v0.1.0", "--json"])
        .output()
        .expect("run cli");
    assert!(output.status.success());
    let report = json_report(&output);
    assert_eq!(report["current"], env!("CARGO_PKG_VERSION"));
    assert_eq!(report["min"], "v0.1.0");
    assert_eq!(report["ok"], true);

    // Build metadata does not affect the comparison.
    let min_with_build = format!("{}+build.7", env!("CARGO_PKG_VERSION"));
    let output = cli()
        .args(["require", "--min", &min_with_build, "--json"])
        .output()
        .expect("run cli");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(json_report(&output)["ok"], true);

    let output = cli()
        .args(["require", "--min", "99.0.0"])
        .output()
        .expect("run cli");
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("upgrade required"), "stdout: {stdout}");
    assert!(stdout.contains("https://github.com/"), "stdout: {stdout}");

    let output = cli()
        .args(["require", "--min", "not-a-version"])
        .output()
        .expect("run cli");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("error: "), "stderr: {stderr}");
}

#[test]
fn rules_lists_example_rule() {
    let output = cli().args(["rules"]).output().expect("run cli");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("__TOPIC__.example.rule"),
        "stdout: {stdout}"
    );

    let output = cli()
        .args(["rules", "--markdown"])
        .output()
        .expect("run cli");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("| `__TOPIC__.example.rule` |"),
        "stdout: {stdout}"
    );

    let output = cli().args(["rules", "--json"]).output().expect("run cli");
    assert!(output.status.success());
    let metas: serde_json::Value = serde_json::from_slice(&output.stdout).expect("json");
    let code = metas[0]["code"].as_str().expect("code");
    assert!(code.starts_with("__TOPIC__."), "code: {code}");
}
