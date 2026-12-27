use std::io::Write;
use std::process::{Command, Output, Stdio};

const GOOD: &str = "Parameters:TimeZone=+0000\nGoogle Click ID,Conversion Name,Conversion Time\nCj0KCQiA5vb-BRCRARIsAJBKc6IkQ,Lead,2026-12-20 09:15:00\n";
const BAD: &str = "Parameters:TimeZone=+0000\nGoogle Click ID,Conversion Name,Conversion Time\nCj0KCQiA5vb-BRCRARIsAJBKc6IkQ,\"Say \"\"hi\"\"\",20/12/2026 09:15:00\n";

fn run(args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_conversion-file-check"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let Output { status, stdout, stderr } = child.wait_with_output().unwrap();
    (status.code().unwrap(), String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap())
}

#[test]
fn a_good_file_ends_with_zero() {
    let (code, out, err) = run(&["--now", "2026-12-27T12:00:00Z", "-"], GOOD);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("1 row") && out.contains("Nothing to fix"), "{out}");
}
#[test]
fn a_bad_file_ends_with_one_and_names_the_line() {
    let (code, out, _) = run(&["--now", "2026-12-27T12:00:00Z", "-"], BAD);
    assert_eq!(code, 1);
    assert!(out.contains("line 3") && out.contains("day first") && out.contains("1 error"), "{out}");
}
#[test]
fn warnings_pass_unless_strict() {
    let old = GOOD.replace("Lead,", "Lead ,");
    assert_eq!(run(&["--now", "2026-12-27T12:00:00Z", "-"], &old).0, 0);
    assert_eq!(run(&["--strict", "--now", "2026-12-27T12:00:00Z", "-"], &old).0, 1);
}
#[test]
fn json() {
    let (code, out, _) = run(&["--json", "--now", "2026-12-27T12:00:00Z", "-"], &BAD.replace("20/12", "\"\"20\"\"/12"));
    assert_eq!(code, 1);
    assert!(out.starts_with("{\"file\":\"-\",\"kind\":\"upload\",\"rows\":1,\"errors\":1,\"warnings\":0,\"findings\":[{\"line\":3,\"level\":\"error\",\"code\":\"time-format\",\"message\":\"\\\""), "{out}");
}
#[test]
fn many_of_a_kind_are_folded() {
    let rows: String = (0..30).map(|i| format!("Cj0KCQiA5vb-BRCRARIsAJBKc6Ik{i},Lead,soon\n")).collect();
    let text = GOOD.to_string() + &rows;
    let (_, out, _) = run(&["--now", "2026-12-27T12:00:00Z", "-"], &text);
    assert_eq!(out.matches("is not a time").count() + out.matches("no time of day").count(), 5, "{out}");
    assert!(out.contains("25 more lines"), "{out}");
    let (_, all, _) = run(&["--all", "--now", "2026-12-27T12:00:00Z", "-"], &text);
    assert_eq!(all.matches("no time of day").count(), 30, "{all}");
}
#[test]
fn names_and_columns() {
    let (_, out, _) = run(&["--name", "Lead form", "--now", "2026-12-27T12:00:00Z", "-"], GOOD);
    assert!(out.contains("not one of the conversion names"), "{out}");
    let dm = "gclid,Closed at,conversion_name\nCj0KCQiA5vb-BRCRARIsAJBKc6IkQ,2026-12-20T09:15:00Z,Lead\n";
    assert_eq!(run(&["--column", "time=Closed at", "--now", "2026-12-27T12:00:00Z", "-"], dm).0, 0);
}
#[test]
fn wrong_use_ends_with_two() {
    for args in [
        &["--colour"][..],
        &[],
        &["no-such-file.csv"],
        &["--for", "meta", "-"],
        &["--now", "tomorrow", "-"],
        &["--column", "when=x", "-"],
        &["--name"],
    ] {
        let (code, out, err) = run(args, "");
        assert_eq!((code, out.as_str()), (2, ""), "{args:?}");
        assert!(!err.is_empty() && !err.contains("panicked"), "{args:?} {err}");
    }
}
#[test]
fn help_and_version() {
    let (code, out, _) = run(&["--help"], "");
    assert!(code == 0 && out.contains("--strict") && out.contains("--column"));
    assert_eq!(run(&["--version"], "").1.trim(), format!("conversion-file-check {}", env!("CARGO_PKG_VERSION")));
}

#[test]
fn the_readme_shows_what_the_program_prints() {
    let (_, out, _) =
        run(&["--now", "2026-12-27T12:00:00Z", concat!(env!("CARGO_MANIFEST_DIR"), "/examples/leads.csv")], "");
    let out = out.replace(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/"), "");
    let readme = include_str!("../README.md").replace("\r\n", "\n");
    assert!(readme.contains(out.trim_end()), "{out}");
}
