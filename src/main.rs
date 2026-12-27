//! The command line around the library.

use std::io::{self, Read, Write};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use conversion_file_check::{check, unix_time, Field, Kind, Level, Options, Report};

const HELP: &str = "\
Checks a Google Ads offline conversion file before you upload it.
The file stays on this computer.

Usage: conversion-file-check [options] <file.csv>
       conversion-file-check [options] -        read from standard input

Options:
  --for <upload|data-manager>  Which rules to use. Without it the first lines decide.
  --name <name>                A conversion name that exists in your account.
                               Repeat it for each one. Any other name is an error.
  --column <field>=<column>    Data Manager: which of your columns holds a field.
                               Fields: gclid gbraid wbraid name time value currency
                               order-id email phone ad-user-data ad-personalization
  --now <2026-12-27T12:00:00Z> Count ages from this time instead of the present.
  --all                        Show every line, not the first five of each kind.
  --json                       One JSON object for scripts.
  --strict                     End with 1 on warnings too.
  -h, --help
  -V, --version

Ends with 0 when there is nothing to fix, 1 when there are errors,
2 when the file could not be read.

More about each rule: https://meetadmiral.com/google-ads-offline-conversion-file-check
";
const FOLD: usize = 5;

struct Settings {
    file: String,
    options: Options,
    all: bool,
    json: bool,
    strict: bool,
}

fn main() -> ExitCode {
    let settings = match settings(std::env::args().skip(1)) {
        Ok(Some(settings)) => settings,
        Ok(None) => return ExitCode::SUCCESS,
        Err(problem) => return fail(&problem),
    };
    let bytes = match load(&settings.file) {
        Ok(bytes) => bytes,
        Err(e) => return fail(&format!("cannot read {}: {e}", settings.file)),
    };
    let report = check(&bytes, &settings.options);
    let text = if settings.json { json(&settings.file, &report) } else { words(&settings, &report) };
    // A closed pipe, as in `| head`, is not a problem of the file.
    let _ = io::stdout().write_all(text.as_bytes());
    let bad = report.count(Level::Error) > 0 || (settings.strict && !report.findings.is_empty());
    ExitCode::from(u8::from(bad))
}

fn fail(problem: &str) -> ExitCode {
    eprintln!("conversion-file-check: {problem}\nTry conversion-file-check --help");
    ExitCode::from(2)
}

fn load(file: &str) -> io::Result<Vec<u8>> {
    if file != "-" {
        return std::fs::read(file);
    }
    let mut bytes = Vec::new();
    io::stdin().read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// `None` after `--help` and `--version`.
fn settings(mut args: impl Iterator<Item = String>) -> Result<Option<Settings>, String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut s = Settings { file: String::new(), options: Options::at(now), all: false, json: false, strict: false };
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("conversion-file-check {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "--all" => s.all = true,
            "--json" => s.json = true,
            "--strict" => s.strict = true,
            "--for" => {
                s.options.kind = Some(match value()?.as_str() {
                    "upload" => Kind::Upload,
                    "data-manager" => Kind::DataManager,
                    other => return Err(format!("--for takes upload or data-manager, not {other}")),
                });
            }
            "--name" => {
                let name = value()?;
                s.options.names.push(name);
            }
            "--column" => {
                let pair = value()?;
                let (key, column) =
                    pair.split_once('=').ok_or("--column takes field=column, like time=\"Closed at\"")?;
                s.options
                    .columns
                    .push((field(key).ok_or(format!("--column does not know the field {key}"))?, column.into()));
            }
            "--now" => {
                let text = value()?;
                s.options.now =
                    moment(&text).ok_or(format!("--now takes a time like 2026-12-27T12:00:00Z, not {text}"))?;
            }
            other if other.starts_with('-') && other != "-" => return Err(format!("there is no option {other}")),
            _ if !s.file.is_empty() => return Err("give one file at a time".into()),
            _ => s.file = arg,
        }
    }
    if s.file.is_empty() {
        return Err("which file? Give its name, or - for standard input".into());
    }
    Ok(Some(s))
}

fn field(name: &str) -> Option<Field> {
    Some(match name {
        "gclid" => Field::Gclid,
        "gbraid" => Field::Gbraid,
        "wbraid" => Field::Wbraid,
        "name" => Field::Name,
        "time" => Field::Time,
        "value" => Field::Value,
        "currency" => Field::Currency,
        "order-id" => Field::OrderId,
        "email" => Field::Email,
        "phone" => Field::Phone,
        "ad-user-data" => Field::AdUserData,
        "ad-personalization" => Field::AdPersonalization,
        _ => return None,
    })
}

fn moment(text: &str) -> Option<i64> {
    let parts: Vec<i64> =
        text.strip_suffix('Z')?.split(['-', 'T', ':']).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    match parts[..] {
        [y, mo, d, h, mi, s] => Some(unix_time(y, mo, d, h, mi, s)),
        _ => None,
    }
}

fn many(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn words(settings: &Settings, report: &Report) -> String {
    let kind = match report.kind {
        Kind::Upload => "upload template",
        Kind::DataManager => "Data Manager",
    };
    let file = if settings.file == "-" { "standard input" } else { &settings.file };
    let mut text = format!("{file}: {}, checked by the {kind} rules\n", many(report.rows, "row"));
    let mut shown: Vec<(&str, usize)> = Vec::new();
    if !report.findings.is_empty() {
        text.push('\n');
    }
    for finding in &report.findings {
        let at = shown.iter().position(|(code, _)| *code == finding.code).unwrap_or_else(|| {
            shown.push((finding.code, 0));
            shown.len() - 1
        });
        shown[at].1 += 1;
        if settings.all || shown[at].1 <= FOLD {
            let level = if finding.level == Level::Error { "error" } else { "warning" };
            text += &format!("line {}, {level} ({}): {}\n", finding.line, finding.code, finding.message);
        }
    }
    if !settings.all {
        for (code, n) in shown.iter().filter(|(_, n)| *n > FOLD) {
            text += &format!("{} with {code}. Use --all to see them.\n", many(n - FOLD, "more line"));
        }
    }
    let (errors, warnings) = (report.count(Level::Error), report.count(Level::Warning));
    text += &match (errors, warnings) {
        (0, 0) => "Nothing to fix.\n".to_string(),
        _ => format!("\n{}, {}.\n", many(errors, "error"), many(warnings, "warning")),
    };
    text
}

fn json(file: &str, report: &Report) -> String {
    let kind = if report.kind == Kind::Upload { "upload" } else { "data-manager" };
    let findings: Vec<String> = report
        .findings
        .iter()
        .map(|f| {
            let level = if f.level == Level::Error { "error" } else { "warning" };
            format!(
                "{{\"line\":{},\"level\":\"{level}\",\"code\":\"{}\",\"message\":{}}}",
                f.line,
                f.code,
                quoted(&f.message)
            )
        })
        .collect();
    format!(
        "{{\"file\":{},\"kind\":\"{kind}\",\"rows\":{},\"errors\":{},\"warnings\":{},\"findings\":[{}]}}\n",
        quoted(file),
        report.rows,
        report.count(Level::Error),
        report.count(Level::Warning),
        findings.join(",")
    )
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            c if (c as u32) < 0x20 => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}
