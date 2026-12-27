use std::collections::HashMap;

use crate::lists::CURRENCIES;
use crate::time::{self, Moment, Zone};
use crate::{table, Field, Finding, Kind, Level, Options, Report};

use Field::*;
use Level::{Error, Warning};

const DAY: i64 = 86_400;
const HOUR: i64 = 3600;
/// SHA-256 of an empty text.
const HASH_OF_NOTHING: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// The columns of the upload template.
const TEMPLATE: &[(&str, Option<Field>)] = &[
    ("Google Click ID", Some(Gclid)),
    ("Conversion Name", Some(Name)),
    ("Conversion Time", Some(Time)),
    ("Conversion Value", Some(Value)),
    ("Conversion Currency", Some(Currency)),
    ("Order ID", Some(OrderId)),
    ("Ad User Data", Some(AdUserData)),
    ("Ad Personalization", Some(AdPersonalization)),
    ("Attributed credit", None),
];

struct Findings(Vec<Finding>);

impl Findings {
    fn add(&mut self, line: usize, level: Level, code: &'static str, message: impl Into<String>) {
        self.0.push(Finding { line, level, code, message: message.into() });
    }
}

/// Checks the bytes of one file.
pub fn check(bytes: &[u8], options: &Options) -> Report {
    let mut out = Findings(Vec::new());
    let mut report = Report { kind: options.kind.unwrap_or(Kind::Upload), rows: 0, findings: Vec::new() };
    if let Some(text) = decode(bytes, &mut out) {
        read(text, options, &mut report, &mut out);
    }
    out.0.sort_by_key(|f| f.line);
    report.findings = out.0;
    report
}

fn decode<'a>(bytes: &'a [u8], out: &mut Findings) -> Option<&'a str> {
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"\xd0\xcf\x11\xe0") {
        out.add(1, Error, "workbook", "This is an Excel workbook. Save it as CSV and check that file.");
        return None;
    }
    if bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff") {
        out.add(1, Error, "encoding", "The file is saved as UTF-16. Save it as \"CSV UTF-8\".");
        return None;
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(e) => {
            let line = bytes[..e.valid_up_to()].iter().filter(|b| **b == b'\n').count() + 1;
            out.add(
                line,
                Error,
                "encoding",
                "This line has a character that is not UTF-8. Save the file as \"CSV UTF-8\".",
            );
            return None;
        }
    };
    let bare = text.strip_prefix('\u{feff}');
    if bare.is_some() {
        out.add(1, Warning, "byte-order-mark", "The file starts with an invisible mark that Excel adds. If Google Ads says it finds no header row, save the file as UTF-8 without BOM.");
    }
    let text = bare.unwrap_or(text);
    if text.trim().is_empty() {
        out.0.clear();
        out.add(1, Error, "empty", "The file is empty.");
        return None;
    }
    Some(text)
}

fn read(text: &str, options: &Options, report: &mut Report, out: &mut Findings) {
    let first = text.lines().next().unwrap_or("");
    let parameters = first.trim_start_matches('"').to_ascii_lowercase().starts_with("parameters:");
    let (body, first_line) = match text.split_once('\n') {
        Some((_, rest)) if parameters => (rest, 2),
        _ if parameters => ("", 2),
        _ => (text, 1),
    };
    let header_text = body.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    report.kind = options.kind.unwrap_or_else(|| {
        let h = header_text.to_ascii_lowercase();
        let template = ["google click id", "conversion name", "conversion time"].iter().any(|c| h.contains(c));
        if parameters || template {
            Kind::Upload
        } else {
            Kind::DataManager
        }
    });
    let upload = report.kind == Kind::Upload;

    let mut file_zone = None;
    if parameters && upload {
        file_zone = zone_line(first, out);
    } else if parameters {
        out.add(1, Error, "parameters-line", "Data Manager reads the first line as the column names. Remove the Parameters line and put the time zone in each time, like 2026-12-20T09:15:00-05:00.");
    }

    let tabs = header_text.contains('\t') && !header_text.contains(',');
    if header_text.contains(';') && !header_text.contains([',', '\t']) {
        out.add(first_line, Error, "semicolons", "The columns are separated by semicolons. Google Ads takes commas or tabs. Excel uses semicolons where the comma is the decimal sign: change the list separator, or save as text with tabs.");
        return;
    }
    let rows = match table::read(body, if tabs { '\t' } else { ',' }, first_line) {
        Ok(rows) => rows,
        Err(open) => {
            out.add(
                open.line,
                Error,
                "open-quote",
                "A quotation mark opens on this line and never closes, so everything after it is read as one cell.",
            );
            return;
        }
    };
    let mut rows = rows.into_iter().filter(|r| r.cells.iter().any(|c| !c.trim().is_empty()));
    let Some(header) = rows.next() else {
        out.add(first_line, Error, "empty", "There are no column names.");
        return;
    };
    let columns = if upload { template_columns(&header, out) } else { free_columns(&header, options, out) };
    let mut state =
        Rows { options, upload, columns, file_zone, width: header.cells.len(), ..Rows::default_for(options) };
    for row in rows {
        report.rows += 1;
        state.row(&row, out);
    }
    if report.rows == 0 {
        out.add(header.line, Error, "no-rows", "There are column names but no conversions under them.");
    }
    state.finish(out);
}

/// Reads `Parameters:TimeZone=...`. `None` when the line sets no time zone at all.
fn zone_line(line: &str, out: &mut Findings) -> Option<Zone> {
    let line = line.trim_end_matches([',', '\t', '\r', ' ']);
    let value = line.split_once(':')?.1.split(';').find_map(|p| {
        let (key, value) = p.split_once('=')?;
        key.trim().eq_ignore_ascii_case("timezone").then_some(value)
    })?;
    if let Some(offset) = time::four_digit_offset(value) {
        return Some(Zone::Offset(offset));
    }
    if !time::is_place(value) {
        out.add(1, Error, "time-zone", format!("The time zone \"{}\" is not one Google Ads takes. Write a place, like America/Chicago, or a sign and four digits, like -0500, without quotation marks.", cut(value)));
    }
    Some(Zone::Named)
}

fn template_columns(header: &table::Row, out: &mut Findings) -> HashMap<Field, usize> {
    let mut found = HashMap::new();
    let mut seen: Vec<&str> = Vec::new();
    for (i, cell) in header.cells.iter().enumerate() {
        let exact = TEMPLATE.iter().find(|(name, _)| name == cell);
        let near = TEMPLATE.iter().find(|(name, _)| plain(name) == plain(cell));
        // Google shows the leads template only inside the account, so any usual name will do here.
        if let Some(field @ (Email | Phone)) = guess(&plain(cell)) {
            if found.insert(field, i).is_some() {
                out.add(header.line, Error, "doubled-column", format!("There are two columns for \"{}\".", cut(cell)));
            }
            continue;
        }
        let Some((name, field)) = exact.or(near) else {
            let what = if cell.trim().is_empty() {
                "A column has no name.".to_string()
            } else {
                format!("The template has no column \"{}\".", cut(cell))
            };
            out.add(
                header.line,
                Error,
                "unknown-column",
                format!("{what} Google asks you not to add columns: remove it."),
            );
            continue;
        };
        if exact.is_none() {
            out.add(
                header.line,
                Error,
                "column-spelling",
                format!("The column \"{}\" is written \"{name}\" in the template.", cut(cell)),
            );
        }
        if seen.contains(name) {
            out.add(header.line, Error, "doubled-column", format!("The column \"{name}\" is there twice."));
            continue;
        }
        seen.push(name);
        if let Some(field) = field {
            found.insert(*field, i);
        }
    }
    let names: Vec<(Field, &str)> = vec![(Name, "Conversion Name"), (Time, "Conversion Time")];
    require(header.line, &found, &names, "Google Click ID", out);
    found
}

fn free_columns(header: &table::Row, options: &Options, out: &mut Findings) -> HashMap<Field, usize> {
    let mut found = HashMap::new();
    for (i, cell) in header.cells.iter().enumerate() {
        let name = cell.trim();
        if !name.starts_with(|c: char| c.is_alphabetic() || c == '_') || name.chars().count() > 256 {
            out.add(
                header.line,
                Error,
                "column-name",
                format!(
                    "The column name \"{}\" must start with a letter or an underscore and have at most 256 characters.",
                    cut(name)
                ),
            );
        }
        if let Some(field) = guess(&plain(name)) {
            found.entry(field).or_insert(i);
        }
    }
    let mut asked = Vec::new();
    for (field, name) in &options.columns {
        match header.cells.iter().position(|c| c.trim() == name.trim()) {
            Some(i) => {
                found.insert(*field, i);
            }
            None => {
                asked.push(*field);
                out.add(header.line, Error, "missing-column", format!("There is no column \"{}\".", cut(name)));
            }
        }
    }
    let names: Vec<(Field, &str)> = [(Name, "conversion_name"), (Time, "conversion_time")]
        .into_iter()
        .filter(|(f, _)| !asked.contains(f))
        .collect();
    require(header.line, &found, &names, "gclid", out);
    found
}

fn require(line: usize, found: &HashMap<Field, usize>, names: &[(Field, &str)], id: &str, out: &mut Findings) {
    for (field, name) in names {
        if !found.contains_key(field) {
            out.add(line, Error, "missing-column", format!("I found no column for \"{name}\"."));
        }
    }
    if ![Gclid, Gbraid, Wbraid, Email, Phone].iter().any(|f| found.contains_key(f)) {
        out.add(
            line,
            Error,
            "missing-column",
            format!(
                "I found no column that says whose conversion it is: \"{id}\", an email address or a phone number."
            ),
        );
    }
}

/// Lower case letters and digits only, so `Order_ID`, `order id` and `OrderId` are one name.
fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn guess(name: &str) -> Option<Field> {
    Some(match name {
        "gclid" | "googleclickid" | "clickid" => Gclid,
        "gbraid" => Gbraid,
        "wbraid" => Wbraid,
        "conversionname" | "conversionaction" | "conversionactionname" => Name,
        "conversiontime"
        | "conversioneventtime"
        | "conversiondateandtime"
        | "conversiondatetime"
        | "conversiondate"
        | "conversiontimestamp" => Time,
        "conversionvalue" | "value" => Value,
        "conversioncurrency" | "currency" | "currencycode" => Currency,
        "orderid" | "transactionid" => OrderId,
        "email" | "emailaddress" | "hashedemail" => Email,
        "phone" | "phonenumber" | "hashedphone" | "hashedphonenumber" => Phone,
        "aduserdata" => AdUserData,
        "adpersonalization" => AdPersonalization,
        _ => return None,
    })
}

/// Everything that has to be remembered from one row to the next.
struct Rows<'a> {
    options: &'a Options,
    upload: bool,
    columns: HashMap<Field, usize>,
    file_zone: Option<Zone>,
    width: usize,
    zone_missed: bool,
    first_slashes: Option<usize>,
    month_first: bool,
    spellings: HashMap<String, String>,
    conversions: HashMap<(String, String, i64, bool), usize>,
    orders: HashMap<(String, String), usize>,
    hashed: HashMap<Field, bool>,
    mixed: Vec<Field>,
}

impl<'a> Rows<'a> {
    fn default_for(options: &'a Options) -> Self {
        Rows {
            options,
            upload: true,
            columns: HashMap::new(),
            file_zone: None,
            width: 0,
            zone_missed: false,
            first_slashes: None,
            month_first: false,
            spellings: HashMap::new(),
            conversions: HashMap::new(),
            orders: HashMap::new(),
            hashed: HashMap::new(),
            mixed: Vec::new(),
        }
    }

    /// The cell of a field: `None` without the column, `Some("")` when the cell is empty.
    fn cell<'r>(&self, row: &'r table::Row, field: Field) -> Option<&'r str> {
        self.columns.get(&field).map(|i| row.cells[*i].as_str())
    }

    fn filled<'r>(&self, row: &'r table::Row, field: Field) -> Option<&'r str> {
        self.cell(row, field).filter(|c| !c.trim().is_empty())
    }

    fn row(&mut self, row: &table::Row, out: &mut Findings) {
        let line = row.line;
        if row.cells.len() != self.width {
            out.add(line, Error, "cell-count", format!("This line has {} cells and the column names are {}. A comma inside a cell, as in 1,250, needs quotation marks around the cell.", row.cells.len(), self.width));
            return;
        }
        let ids = [Gclid, Gbraid, Wbraid];
        let click = ids.iter().find_map(|f| self.filled(row, *f));
        let person = [Email, Phone].iter().find_map(|f| self.filled(row, *f));
        for field in ids {
            if let Some(id) = self.filled(row, field) {
                click_id(line, id, field == Gclid, out);
            }
        }
        for field in [Email, Phone] {
            if let Some(cell) = self.filled(row, field) {
                self.person(line, field, cell, out);
            }
        }
        let has_column = ids.iter().chain(&[Email, Phone]).any(|f| self.columns.contains_key(f));
        if has_column && click.is_none() && person.is_none() {
            out.add(
                line,
                Error,
                "no-identifier",
                "There is no click id, email address or phone number, so Google cannot tell whose conversion this is.",
            );
        }

        let name = self.cell(row, Name);
        if let Some(name) = name {
            self.name(line, name, out);
        }
        let at = self.cell(row, Time).and_then(|t| self.time(line, t, click.is_some(), out));
        self.money(row, out);
        for field in [AdUserData, AdPersonalization] {
            if let Some(cell) = self.filled(row, field) {
                if !matches!(cell, "Granted" | "Denied") {
                    let near = ["granted", "denied"].contains(&cell.trim().to_lowercase().as_str());
                    out.add(
                        line,
                        if near { Warning } else { Error },
                        "consent",
                        format!(
                            "Consent is written Granted or Denied, not \"{}\". An empty cell means not set.",
                            cut(cell)
                        ),
                    );
                }
            }
        }

        let who = click.or(person).unwrap_or("").trim().to_string();
        let name = name.unwrap_or("").trim().to_string();
        if who.is_empty() {
            return;
        }
        if let Some((clock, exact)) = at {
            if let Some(before) = self.conversions.insert((who, name.clone(), clock, exact), line) {
                out.add(
                    line,
                    Warning,
                    "duplicate",
                    format!("Same person, conversion name and time as line {before}. Google counts the two once."),
                );
                return;
            }
        }
        if let Some(order) = self.filled(row, OrderId) {
            if let Some(before) = self.orders.insert((order.trim().to_string(), name), line) {
                out.add(
                    line,
                    Warning,
                    "order-id",
                    format!("Line {before} has the same order id for the same conversion name."),
                );
            }
        }
    }

    fn name(&mut self, line: usize, name: &str, out: &mut Findings) {
        let bare = name.trim();
        if bare.is_empty() {
            out.add(line, Error, "no-name", "The conversion name is empty.");
        } else if !self.options.names.is_empty() {
            if !self.options.names.iter().any(|n| n == name) {
                let near = self.options.names.iter().find(|n| plain(n) == plain(name));
                let hint = near.map(|n| format!(" Did you mean \"{n}\"?")).unwrap_or_default();
                out.add(
                    line,
                    Error,
                    "name-unknown",
                    format!("\"{}\" is not one of the conversion names you gave.{hint}", cut(name)),
                );
            }
        } else if bare != name {
            out.add(
                line,
                Warning,
                "name-spaces",
                format!(
                    "There is a space before or after \"{}\". The name has to match the conversion action exactly.",
                    cut(bare)
                ),
            );
        } else {
            let first = self.spellings.entry(bare.to_lowercase()).or_insert_with(|| bare.to_string());
            if first != bare {
                out.add(
                    line,
                    Warning,
                    "name-case",
                    format!(
                        "\"{}\" is written \"{}\" further up. Capital letters have to match the conversion action.",
                        cut(bare),
                        cut(first)
                    ),
                );
            }
        }
    }

    /// Gives back the time to compare rows by, and whether its time zone is known.
    fn time(&mut self, line: usize, cell: &str, has_click: bool, out: &mut Findings) -> Option<(i64, bool)> {
        let cell = cell.trim();
        if cell.is_empty() {
            out.add(line, Error, "no-time", "The conversion time is empty.");
            return None;
        }
        let read = if self.upload { time::upload(cell) } else { time::data_manager(cell) };
        let Some(Moment { clock, mut zone, slashes }) = read else {
            out.add(line, Error, "time-format", self.time_help(cell));
            return None;
        };
        if let Some((a, b)) = slashes {
            self.month_first |= b > 12;
            if a != b {
                self.first_slashes.get_or_insert(line);
            }
        }
        if zone == Zone::Missing {
            match self.file_zone {
                Some(file) => zone = file,
                None if !self.zone_missed => {
                    self.zone_missed = true;
                    if self.upload {
                        out.add(line, Error, "no-time-zone", "No time zone. Put a line like Parameters:TimeZone=America/Chicago above the column names, or end each time with an offset like -0500. Reported once.");
                    } else {
                        out.add(line, Warning, "no-time-zone", "This time has no time zone. Data Manager then uses the fallback time zone you pick there, and skips the row if you picked none. Reported once.");
                    }
                }
                None => {}
            }
        }
        let (earliest, latest) = match zone {
            Zone::Offset(o) => (clock - o, clock - o),
            _ => (clock - 14 * HOUR, clock + 12 * HOUR),
        };
        let days = if has_click { 90 } else { 63 };
        if latest < self.options.now - days * DAY {
            let ago = (self.options.now - latest) / DAY;
            out.add(line, Error, "too-old", if has_click {
                format!("This conversion is {ago} days old. The click came before it, and Google keeps a click id for 90 days.")
            } else {
                format!("This conversion is {ago} days old. Without a click id Google takes it for 63 days after the click.")
            });
        } else if earliest > self.options.now {
            out.add(line, Warning, "future", "This time has not come yet. Check the date and the time zone.");
        }
        Some(match zone {
            Zone::Offset(o) => (clock - o, true),
            _ => (clock, false),
        })
    }

    fn time_help(&self, cell: &str) -> String {
        let shown = cut(cell);
        let example = if self.upload { "2026-12-20 17:01:54" } else { "2026-12-20T17:01:54-05:00" };
        let first: Option<i64> = cell.split(['/', '-', '.']).next().and_then(|n| n.parse().ok());
        if cell.contains('/') && first.is_some_and(|n| (13..=31).contains(&n)) {
            return format!(
                "\"{shown}\" has the day first. With slashes Google reads the month first. Write it like {example}."
            );
        }
        if cell.parse::<f64>().is_ok() {
            return format!(
                "\"{shown}\" is a date as Excel stores it. Format the column as text like {example} before saving."
            );
        }
        if !cell.contains(':') {
            return format!("\"{shown}\" has no time of day. Write it like {example}.");
        }
        format!("\"{shown}\" is not a time in one of the forms Google lists. Write it like {example}.")
    }

    fn money(&self, row: &table::Row, out: &mut Findings) {
        if let Some(cell) = self.filled(row, Value) {
            let value = cell.trim();
            let digits = value.strip_prefix('-').unwrap_or(value);
            let (whole, part) = digits.split_once('.').unwrap_or((digits, "0"));
            let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            if !number(whole) || !number(part) {
                out.add(row.line, Error, "value", format!("\"{}\" is not a plain number. Leave out currency signs and thousands separators and use a point for decimals: 1250.50.", cut(value)));
            } else if value.starts_with('-') {
                out.add(
                    row.line,
                    Warning,
                    "value-negative",
                    "The value is below zero. To take back a conversion, upload an adjustment instead.",
                );
            }
        }
        if let Some(cell) = self.filled(row, Currency) {
            let code = cell.trim();
            if CURRENCIES.binary_search(&code).is_err() {
                let upper = code.to_uppercase();
                if CURRENCIES.binary_search(&upper.as_str()).is_ok() {
                    out.add(row.line, Warning, "currency", format!("Write the currency in capital letters: {upper}."));
                } else {
                    out.add(
                        row.line,
                        Error,
                        "currency",
                        format!("\"{}\" is not a currency code. It has three letters, like USD or EUR.", cut(code)),
                    );
                }
            }
        }
    }

    fn person(&mut self, line: usize, field: Field, cell: &str, out: &mut Findings) {
        let what = if field == Email { "email address" } else { "phone number" };
        let bare = cell.trim();
        let hex = bare.bytes().all(|b| b.is_ascii_hexdigit());
        let hashed = hex && bare.len() == 64;
        if hashed {
            if bare.eq_ignore_ascii_case(HASH_OF_NOTHING) {
                out.add(
                    line,
                    Error,
                    "hash-of-nothing",
                    format!("This is the hash of an empty cell, so there was no {what} to hash. Leave the cell empty."),
                );
            } else if bare.bytes().any(|b| b.is_ascii_uppercase()) {
                out.add(
                    line,
                    Warning,
                    "hash-uppercase",
                    "The hash has capital letters. SHA-256 is normally written in small ones.",
                );
            }
        } else if hex && matches!(bare.len(), 32 | 40 | 128) {
            let kind = match bare.len() {
                32 => "MD5",
                40 => "SHA-1",
                _ => "SHA-512",
            };
            out.add(line, Error, "hash-kind", format!("This looks like a {kind} hash. Google matches SHA-256 only."));
            return;
        } else if field == Email && !is_email(bare) {
            out.add(
                line,
                Error,
                "email",
                "The email address is not complete or has a sign that does not belong there.",
            );
        } else if field == Phone {
            let digits = bare.strip_prefix('+').unwrap_or("");
            if !(8..=15).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
                out.add(
                    line,
                    Error,
                    "phone",
                    "Write the phone number with a plus and the country code, without spaces or dashes: +12025550123.",
                );
            }
        }
        if *self.hashed.entry(field).or_insert(hashed) != hashed && !self.mixed.contains(&field) {
            self.mixed.push(field);
            out.add(line, Warning, "hash-mixed", format!("Some rows have a hashed {what} and some a plain one. Google Ads asks once for the whole file which it is. Reported once."));
        }
    }

    fn finish(&self, out: &mut Findings) {
        if let (false, false, Some(line)) = (self.upload, self.month_first, self.first_slashes) {
            out.add(line, Warning, "ambiguous-date", "The dates with slashes could have the day or the month first, and no row settles it. Google reads the month first. Write 2026-12-20 instead. Reported once.");
        }
    }
}

fn click_id(line: usize, id: &str, gclid: bool, out: &mut Findings) {
    let shown = start(id.trim(), 8);
    if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        out.add(line, Error, "click-id", format!("The click id that starts with \"{shown}\" has a sign that no click id has. It holds letters, digits, - and _ only: not a web address, no spaces."));
    } else if gclid && id.len() < 20 {
        out.add(line, Warning, "click-id-short", format!("The click id that starts with \"{shown}\" has {} characters. They are much longer, so it may be cut off or a test.", id.len()));
    } else if gclid && !id.bytes().any(|b| b.is_ascii_uppercase()) {
        out.add(line, Warning, "click-id-lowercase", format!("The click id that starts with \"{shown}\" has no capital letters. Something on the way may have turned it into small letters, and then Google does not know it."));
    }
}

fn is_email(s: &str) -> bool {
    let Some((local, domain)) = s.split_once('@') else { return false };
    let edge = |p: &str| p.is_empty() || p.starts_with('.') || p.ends_with('.');
    s.is_ascii()
        && !s.contains(|c: char| c.is_whitespace() || c.is_control() || "<>,;:\"()[]".contains(c))
        && !domain.contains('@')
        && !s.contains("..")
        && !edge(local)
        && !edge(domain)
        && domain.contains('.')
}

/// Shortens a cell for a message.
fn cut(s: &str) -> String {
    if s.chars().count() <= 40 {
        return start(s, 40);
    }
    start(s, 37) + if s.contains('@') { "" } else { "..." }
}

/// The first signs of a cell, safe to print: control signs become spaces, so a file cannot send
/// commands to the terminal, and an address in the wrong column stays out.
fn start(s: &str, length: usize) -> String {
    if s.contains('@') {
        return "(an address)".into();
    }
    s.chars().take(length).map(|c| if c.is_control() { ' ' } else { c }).collect()
}
