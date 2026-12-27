//! Checks a Google Ads offline conversion file before you upload it.
//!
//! Google Ads takes a file of conversions that happened after the click: a call that became a
//! customer, a form that became a sale. It reports a wrong file after the upload, sometimes hours
//! later. This crate reads the file on your own computer first and names each line to fix. It
//! opens no network connection and has no dependencies.
//!
//! It knows both ways to upload, because their rules differ:
//!
//! * [`Kind::Upload`], the template with a `Google Click ID` column and a `Parameters:TimeZone` line.
//! * [`Kind::DataManager`], a table with your own column names, connected in Data Manager.
//!
//! ```
//! use conversion_file_check::{check, unix_time, Level, Options};
//!
//! let file = "Parameters:TimeZone=America/Chicago\n\
//!     Google Click ID,Conversion Name,Conversion Time\n\
//!     Cj0KCQiA5vb-BRCRARIsAJBKc6IkQ,Lead,27/12/2026 09:15:00\n";
//! let report = check(file.as_bytes(), &Options::at(unix_time(2026, 12, 27, 12, 0, 0)));
//!
//! assert_eq!(report.findings[0].line, 3);
//! assert_eq!(report.findings[0].level, Level::Error);
//! assert_eq!(report.findings[0].code, "time-format");
//! ```
//!
//! The rules come from Google's help pages on importing conversions from files, read on
//! 27 December 2026. A file without findings can still be refused for reasons only your account
//! knows, such as a click that came from another account.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod lists;
mod rules;
mod table;
mod time;

pub use rules::check;
pub use time::unix_time;

/// How the file will reach Google Ads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The upload template under Conversions, Uploads.
    Upload,
    /// A file or sheet connected in Data Manager.
    DataManager,
}

/// How sure the finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Google's own rules refuse this.
    Error,
    /// Probably not what you want.
    Warning,
}

/// What a column holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    /// `gclid`
    Gclid,
    /// `gbraid`
    Gbraid,
    /// `wbraid`
    Wbraid,
    /// Name of the conversion action.
    Name,
    /// Date and time of the conversion.
    Time,
    /// Value of the conversion.
    Value,
    /// Currency of the value.
    Currency,
    /// Your own number for the order.
    OrderId,
    /// Email address, plain or as a SHA-256 hash.
    Email,
    /// Phone number, plain or as a SHA-256 hash.
    Phone,
    /// Consent to use the person's data.
    AdUserData,
    /// Consent to personalised ads.
    AdPersonalization,
}

/// What the check needs to know beyond the file.
#[derive(Clone, Debug)]
pub struct Options {
    /// The present time in seconds since 1970, UTC. Ages are counted from here.
    pub now: i64,
    /// Which rules to use. `None` reads it from the first lines.
    pub kind: Option<Kind>,
    /// Names of your conversion actions. When given, any other name is an error.
    pub names: Vec<String>,
    /// Data Manager only: which of your columns holds a field, when the name does not say so.
    pub columns: Vec<(Field, String)>,
}

impl Options {
    /// Default options at a given time.
    pub fn at(now: i64) -> Self {
        Options { now, kind: None, names: Vec::new(), columns: Vec::new() }
    }
}

/// One thing to fix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// Line in the file, counted from 1.
    pub line: usize,
    /// Error or warning.
    pub level: Level,
    /// Short fixed name of the rule, for scripts.
    pub code: &'static str,
    /// What is wrong and what to do. Click ids are shortened, addresses and numbers left out.
    pub message: String,
}

/// The result of [`check`].
#[derive(Clone, Debug)]
pub struct Report {
    /// The rules that were used.
    pub kind: Kind,
    /// Rows with at least one filled cell.
    pub rows: usize,
    /// In the order of the lines.
    pub findings: Vec<Finding>,
}

impl Report {
    /// How many findings have this level.
    pub fn count(&self, level: Level) -> usize {
        self.findings.iter().filter(|f| f.level == level).count()
    }
}
