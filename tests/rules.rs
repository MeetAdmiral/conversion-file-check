//! Every rule once with a file that breaks it and, where it matters, once with a file that does not.
use conversion_file_check::{check, unix_time, Field, Kind, Level, Options, Report};

const ID: &str = "Cj0KCQiA5vb-BRCRARIsAJBKc6IkQ";
const ID2: &str = "EAIaIQobChMI8ZyT2pK_6wIVxQorCh1";
const HEAD: &str = "Google Click ID,Conversion Name,Conversion Time,Conversion Value,Conversion Currency";

fn now() -> i64 {
    unix_time(2026, 12, 27, 12, 0, 0)
}
fn run(text: &str) -> Report {
    check(text.as_bytes(), &Options::at(now()))
}
fn codes(r: &Report) -> Vec<(usize, &'static str)> {
    r.findings.iter().map(|f| (f.line, f.code)).collect()
}
fn upload(rows: &[&str]) -> Report {
    run(&format!("Parameters:TimeZone=+0000\n{HEAD}\n{}\n", rows.join("\n")))
}
fn row(time: &str) -> String {
    format!("{ID},Lead,{time},10,USD")
}
fn dm(rows: &[&str]) -> Report {
    run(&format!("gclid,conversion_name,conversion_event_time,conversion_value,currency_code\n{}\n", rows.join("\n")))
}

#[test]
fn a_good_upload_file_has_no_findings() {
    let r = upload(&[&row("2026-12-20 09:15:00"), &format!("{ID2},Lead,2026-12-21 09:15:00,,")]);
    assert_eq!((r.kind, r.rows, codes(&r)), (Kind::Upload, 2, vec![]));
}
#[test]
fn a_good_data_manager_file_has_no_findings() {
    let r = dm(&[&row("2026-12-20T09:15:00+00:00")]);
    assert_eq!((r.kind, r.rows, codes(&r)), (Kind::DataManager, 1, vec![]));
}
#[test]
fn the_kind_can_be_forced() {
    let mut o = Options::at(now());
    o.kind = Some(Kind::DataManager);
    let r = check(format!("Parameters:TimeZone=+0000\n{HEAD}\n{}\n", row("2026-12-20 09:15:00+0000")).as_bytes(), &o);
    assert_eq!(codes(&r), vec![(1, "parameters-line")]);
}

// The file itself
#[test]
fn empty_file() {
    assert_eq!(codes(&run("")), vec![(1, "empty")]);
    assert_eq!(codes(&run("\n \n")), vec![(1, "empty")]);
}
#[test]
fn header_without_rows() {
    assert_eq!(codes(&upload(&[])), vec![(2, "no-rows")]);
}
#[test]
fn excel_workbook_and_utf16() {
    let o = Options::at(now());
    assert_eq!(codes(&check(b"PK\x03\x04rest", &o)), vec![(1, "workbook")]);
    assert_eq!(codes(&check(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1", &o)), vec![(1, "workbook")]);
    assert_eq!(codes(&check(b"\xff\xfeG\0o\0", &o)), vec![(1, "encoding")]);
    assert_eq!(codes(&check(b"Google Click ID,\xe9\n", &o)), vec![(1, "encoding")]);
}
#[test]
fn byte_order_mark_is_accepted_with_a_warning() {
    let r = run(&format!("\u{feff}{HEAD}\n{}\n", row("2026-12-20 09:15:00+0000")));
    assert_eq!((r.findings.len(), r.findings[0].level, r.findings[0].code), (1, Level::Warning, "byte-order-mark"));
}
#[test]
fn semicolons() {
    assert_eq!(codes(&run(&HEAD.replace(',', ";"))), vec![(1, "semicolons")]);
}
#[test]
fn tabs_windows_line_ends_and_quotes_are_fine() {
    let t = format!("{HEAD}\r\n{ID},\"Lead, \"\"big\"\"\",2026-12-20 09:15:00+0000,10,USD\r\n");
    assert_eq!(codes(&run(&t)), vec![]);
    assert_eq!(codes(&run(&format!("{HEAD}\n{}\n", row("2026-12-20 09:15:00+0000")).replace(',', "\t"))), vec![]);
}
#[test]
fn a_line_break_inside_quotes_does_not_shift_line_numbers() {
    let r = run(&format!("{HEAD}\n{ID},\"Lead\nform\",2026-12-20 09:15:00+0000,10,USD\n{ID2},Lead,never,10,USD\n"));
    assert_eq!(codes(&r), vec![(4, "time-format")]);
}
#[test]
fn an_open_quote() {
    assert_eq!(codes(&run(&format!("{HEAD}\n{ID},\"Lead,2026-12-20 09:15:00+0000,10,USD\n"))), vec![(2, "open-quote")]);
}
#[test]
fn wrong_number_of_cells() {
    assert_eq!(codes(&upload(&[&format!("{ID},Lead,2026-12-20 09:15:00,1,250,USD")])), vec![(3, "cell-count")]);
}
#[test]
fn empty_lines_are_skipped() {
    assert_eq!(codes(&upload(&["", ",,,,", &row("2026-12-20 09:15:00")])), vec![]);
}

// Columns
#[test]
fn column_the_template_does_not_have() {
    assert_eq!(
        codes(&run(&format!("{HEAD},Salesperson\n{},Ana\n", row("2026-12-20 09:15:00+0000")))),
        vec![(1, "unknown-column")]
    );
}
#[test]
fn column_spelled_differently_names_the_right_spelling() {
    let r =
        run(&format!("{}\n{}\n", HEAD.replace("Google Click ID", "Google Click Id"), row("2026-12-20 09:15:00+0000")));
    assert_eq!(codes(&r), vec![(1, "column-spelling")]);
    assert!(r.findings[0].message.contains("\"Google Click ID\""), "{}", r.findings[0].message);
}
#[test]
fn missing_and_doubled_columns() {
    assert_eq!(codes(&run(&format!("Google Click ID,Conversion Name\n{ID},Lead\n"))), vec![(1, "missing-column")]);
    assert_eq!(
        codes(&run("Conversion Name,Conversion Time\nLead,2026-12-20 09:15:00+0000\n")),
        vec![(1, "missing-column")]
    );
    assert_eq!(
        codes(&run(&format!("{HEAD},Conversion Name\n{},Lead\n", row("2026-12-20 09:15:00+0000")))),
        vec![(1, "doubled-column")]
    );
}
#[test]
fn data_manager_allows_extra_columns_and_named_ones() {
    let t = format!("gclid,Deal stage,Closed at,conversion_name\n{ID},Won,2026-12-20T09:15:00Z,Lead\n");
    assert_eq!(codes(&run(&t)), vec![(1, "missing-column")]);
    let mut o = Options::at(now());
    o.columns.push((Field::Time, "Closed at".into()));
    assert_eq!(codes(&check(t.as_bytes(), &o)), vec![]);
    o.columns.push((Field::Value, "Amount".into()));
    assert_eq!(codes(&check(t.as_bytes(), &o)), vec![(1, "missing-column")]);
}
#[test]
fn data_manager_header_must_start_with_a_letter() {
    assert_eq!(
        codes(&run(&format!("gclid,conversion_name,conversion_time,2nd call\n{ID},Lead,2026-12-20T09:15:00Z,x\n"))),
        vec![(1, "column-name")]
    );
}

// Time zone
#[test]
fn time_zone_line() {
    for good in ["+0000", "-0500", "+0530", "America/Chicago", "Asia/Kolkata"] {
        assert_eq!(
            codes(&run(&format!("Parameters:TimeZone={good}\n{HEAD}\n{}\n", row("2026-12-20 09:15:00")))),
            vec![],
            "{good}"
        );
    }
    for bad in ["+05:30", "+5", "GMT+5", "\"America/Chicago\"", "America/Chigaco", "EST", "+2500", ""] {
        let c = codes(&run(&format!("Parameters:TimeZone={bad}\n{HEAD}\n{}\n", row("2026-12-20 09:15:00"))));
        assert_eq!(c, vec![(1, "time-zone")], "{bad}");
    }
}
#[test]
fn time_zone_line_padded_with_empty_cells_is_fine() {
    assert_eq!(
        codes(&run(&format!("Parameters:TimeZone=+0000,,,,\n{HEAD}\n{}\n", row("2026-12-20 09:15:00")))),
        vec![]
    );
}
#[test]
fn no_time_zone_anywhere() {
    assert_eq!(codes(&run(&format!("{HEAD}\n{}\n", row("2026-12-20 09:15:00")))), vec![(2, "no-time-zone")]);
}
#[test]
fn data_manager_without_a_zone_is_a_warning() {
    let r = dm(&[&row("2026-12-20 09:15:00")]);
    assert_eq!((codes(&r), r.findings[0].level), (vec![(2, "no-time-zone")], Level::Warning));
}

// Times
#[test]
fn all_nine_formats_google_lists() {
    for t in [
        "12/20/2026 5:01:54 PM",
        "\"Dec 20, 2026 5:01:54 PM\"",
        "\"Dec 20,2026 05:01:54 PM\"",
        "12/20/2026 17:01:54",
        "2026-12-20 13:00:00",
        "2026-12-20T13:00:00",
        "2026-12-20 13:00:00+0500",
        "2026-12-20T13:00:00-0100",
        "2026-12-20 13:00:00 America/Los_Angeles",
        "2026-12-20T13:00:00 America/Los_Angeles",
    ] {
        assert_eq!(codes(&upload(&[&row(t)])), vec![], "{t}");
    }
}
#[test]
fn times_an_upload_does_not_take() {
    for t in [
        "2026-12-20",
        "20-12-2026 13:00:00",
        "2026-12-20 13:00",
        "12/20/2026 13:00:00 PM",
        "2026-12-20T13:00:00Z",
        "2026-12-20 13:00:00+05:00",
        "46376.5",
        "2026-02-30 13:00:00",
        "2026-12-20 25:00:00",
        "20/12/2026 13:00:00",
        "2026-12-20 13:00:00 America/Los_Angles",
    ] {
        assert_eq!(codes(&upload(&[&row(t)])), vec![(3, "time-format")], "{t}");
    }
}
#[test]
fn day_first_dates_are_explained() {
    assert!(upload(&[&row("20/12/2026 13:00:00")]).findings[0].message.contains("month first"));
}
#[test]
fn data_manager_takes_more_formats() {
    for t in [
        "\"12/20/2026, 5:01:54 PM GMT-7\"",
        "2026-12-20T13:00:00Z",
        "2026-12-20 13:00:00+05:00",
        "2026-12-20 13:00:00.250-07",
        "12/20/2026 5:01:54 PM GMT-7",
        "\"Dec 20, 2026 13:00:00 PST\"",
        "\"December 20, 2026 13:00:00 Pacific Standard Time\"",
        "20 December 2026 13:00:00 GMT-07:00",
        "20-Dec-2026 13:00:00 America/Los_Angeles",
    ] {
        assert_eq!(codes(&dm(&[&row(t)])), vec![], "{t}");
    }
}
#[test]
fn data_manager_day_first_and_ambiguous() {
    assert_eq!(codes(&dm(&[&row("20/12/2026 13:00:00Z")])), vec![(2, "time-format")]);
    let r = dm(&[&row("12/01/2026 13:00:00Z"), &format!("{ID2},Lead,12/02/2026 13:00:00Z,1,USD")]);
    assert_eq!((codes(&r), r.findings[0].level), (vec![(2, "ambiguous-date")], Level::Warning));
    assert_eq!(codes(&dm(&[&row("12/01/2026 13:00:00Z"), &format!("{ID2},Lead,12/20/2026 13:00:00Z,1,USD")])), vec![]);
}
#[test]
fn missing_time() {
    assert_eq!(codes(&upload(&[&row("")])), vec![(3, "no-time")]);
}
#[test]
fn ninety_days_to_the_second() {
    assert_eq!(codes(&upload(&[&row("2026-09-28 12:00:00")])), vec![]);
    assert_eq!(codes(&upload(&[&row("2026-09-28 11:59:59")])), vec![(3, "too-old")]);
}
#[test]
fn a_named_zone_gets_the_benefit_of_the_doubt() {
    assert_eq!(codes(&upload(&[&row("2026-09-28 01:00:00 America/Los_Angeles")])), vec![]);
    assert_eq!(codes(&upload(&[&row("2026-09-27 01:00:00 America/Los_Angeles")])), vec![(3, "too-old")]);
}
#[test]
fn sixty_three_days_without_a_click_id() {
    let f = |d: &str| run(&format!("Email,Conversion Name,Conversion Time\nana@example.com,Lead,{d} 12:00:00+0000\n"));
    assert_eq!(codes(&f("2026-10-25")), vec![]);
    assert_eq!(codes(&f("2026-10-24")), vec![(2, "too-old")]);
}
#[test]
fn future_time_is_a_warning() {
    let r = upload(&[&row("2026-12-28 12:00:00")]);
    assert_eq!((codes(&r), r.findings[0].level), (vec![(3, "future")], Level::Warning));
}

// Click ids
#[test]
fn click_ids() {
    for (id, code) in [
        ("", "no-identifier"),
        ("https://a.example/?gclid=abc", "click-id"),
        ("Cj0KCQiA 5vb-BRCRARIsAJBKc6IkQ", "click-id"),
        ("1.23E+15", "click-id"),
        ("test", "click-id-short"),
        ("cj0kcqia5vb-brcrarisajbkc6ikqa8z", "click-id-lowercase"),
    ] {
        assert_eq!(codes(&upload(&[&format!("{id},Lead,2026-12-20 09:15:00,10,USD")])), vec![(3, code)], "{id}");
    }
}
#[test]
fn findings_do_not_repeat_a_whole_click_id_or_an_address() {
    let r = run(&format!("Google Click ID,Email,Conversion Name,Conversion Time\n{ID}!,ana.maria@@example.com,Lead,2026-12-20 09:15:00+0000\n"));
    assert_eq!(codes(&r), vec![(2, "click-id"), (2, "email")]);
    for f in &r.findings {
        assert!(!f.message.contains(ID) && !f.message.contains("ana.maria"), "{}", f.message);
    }
}

// Names
#[test]
fn names() {
    let n = |s: &str| upload(&[&format!("{ID},{s},2026-12-20 09:15:00,10,USD")]);
    assert_eq!(codes(&n("")), vec![(3, "no-name")]);
    assert_eq!(codes(&n("Lead ")), vec![(3, "name-spaces")]);
    let r = upload(&[&row("2026-12-20 09:15:00"), &format!("{ID},lead,2026-12-20 09:15:01,10,USD")]);
    assert_eq!(codes(&r), vec![(4, "name-case")]);
}
#[test]
fn names_against_the_list_you_give() {
    let mut o = Options::at(now());
    o.names.push("Lead form".into());
    let r = check(format!("{HEAD}\n{}\n", row("2026-12-20 09:15:00+0000")).as_bytes(), &o);
    assert_eq!((codes(&r), r.findings[0].level), (vec![(2, "name-unknown")], Level::Error));
}

// Values and currencies
#[test]
fn values() {
    let v = |s: &str| upload(&[&format!("{ID},Lead,2026-12-20 09:15:00,{s},USD")]);
    for good in ["0", "10", "1250.50", "7.5", "\"10\""] {
        assert_eq!(codes(&v(good)), vec![], "{good}");
    }
    for bad in ["$10", "\"1,250.50\"", "\"10,50\"", "ten", "1e3", "10 USD", "NaN", "."] {
        assert_eq!(codes(&v(bad)), vec![(3, "value")], "{bad}");
    }
    assert_eq!(codes(&v("-5")), vec![(3, "value-negative")]);
}
#[test]
fn currencies() {
    let c = |s: &str| upload(&[&format!("{ID},Lead,2026-12-20 09:15:00,10,{s}")]);
    for good in ["USD", "INR", "EUR", "JPY", "PLN"] {
        assert_eq!(codes(&c(good)), vec![], "{good}");
    }
    for bad in ["usd", "US$", "RS", "EURO", "XYZ"] {
        assert_eq!(codes(&c(bad)), vec![(3, "currency")], "{bad}");
    }
}

// The same conversion twice
#[test]
fn duplicates() {
    let r = upload(&[&row("2026-12-20 09:15:00"), &row("2026-12-20 09:15:00"), &row("2026-12-20 09:15:01")]);
    assert_eq!((codes(&r), r.findings[0].level), (vec![(4, "duplicate")], Level::Warning));
    assert_eq!(
        codes(&upload(&[&row("2026-12-20 09:15:00"), &row("2026-12-20 14:45:00+0530")])),
        vec![(4, "duplicate")]
    );
}
#[test]
fn repeated_order_id() {
    let r = run(&format!("Google Click ID,Conversion Name,Conversion Time,Order ID\n{ID},Sale,2026-12-20 09:15:00+0000,A-7\n{ID2},Sale,2026-12-21 09:15:00+0000,A-7\n"));
    assert_eq!(codes(&r), vec![(3, "order-id")]);
}

// Consent, email, phone
#[test]
fn consent() {
    let c = |s: &str| run(&format!("{HEAD},Ad User Data\n{},{s}\n", row("2026-12-20 09:15:00+0000")));
    for good in ["", "Granted", "Denied"] {
        assert_eq!(codes(&c(good)), vec![], "{good}");
    }
    for bad in ["yes", "TRUE", "granted"] {
        assert_eq!(codes(&c(bad)), vec![(2, "consent")], "{bad}");
    }
}
#[test]
fn emails_and_phones() {
    let h = "973dfe463ec85785f5f95af5ba3906eedb2d931c24e69824a89ea65dba4e813b";
    let e = |mail: &str, phone: &str| {
        codes(&run(&format!(
            "Email,Phone Number,Conversion Name,Conversion Time\n{mail},{phone},Lead,2026-12-20 09:15:00+0000\n"
        )))
    };
    for good in [("ana@example.com", ""), ("", "+919876543210"), (h, ""), (h, h)] {
        assert_eq!(e(good.0, good.1), vec![], "{good:?}");
    }
    for bad in [
        "ana@example",
        "ana@@example.com",
        "ana..b@example.com",
        ".ana@example.com",
        "ana b@example.com",
        "Ana <ana@example.com>",
    ] {
        assert_eq!(e(bad, ""), vec![(2, "email")], "{bad}");
    }
    for bad in ["9876543210", "+91 98765 43210", "+91-9876543210", "+12"] {
        assert_eq!(e("", bad), vec![(2, "phone")], "{bad}");
    }
    assert_eq!(e("5f4dcc3b5aa765d61d8327deb882cf99", ""), vec![(2, "hash-kind")]);
    assert_eq!(e("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855", ""), vec![(2, "hash-of-nothing")]);
    assert_eq!(e(&h.to_uppercase(), ""), vec![(2, "hash-uppercase")]);
    assert_eq!(e("", ""), vec![(2, "no-identifier")]);
}
#[test]
fn hashed_and_plain_in_one_column() {
    let h = "973dfe463ec85785f5f95af5ba3906eedb2d931c24e69824a89ea65dba4e813b";
    let r = run(&format!("Email,Conversion Name,Conversion Time\n{h},Lead,2026-12-20 09:15:00+0000\nbo@example.com,Lead,2026-12-20 09:15:00+0000\n"));
    assert_eq!(codes(&r), vec![(3, "hash-mixed")]);
}

#[test]
fn an_address_in_the_wrong_column_is_not_shown() {
    let r = upload(&[&format!("{ID},Lead,ana@example.com,ana@example.com,ana@example.com")]);
    assert_eq!(codes(&r), vec![(3, "time-format"), (3, "value"), (3, "currency")]);
    assert!(r.findings.iter().all(|f| !f.message.contains("ana")));
}

#[test]
fn control_signs_and_addresses_in_a_click_id_are_not_shown() {
    for id in ["\u{1b}[2J\u{1b}[31mred", "a\u{9b}31mb", "ana@example.com"] {
        let r = upload(&[&format!("{id},Lead,2026-12-20 09:15:00,10,USD")]);
        assert_eq!(codes(&r), vec![(3, "click-id")]);
        let message = &r.findings[0].message;
        assert!(!message.contains(char::is_control) && !message.contains("ana"), "{message:?}");
    }
}

#[test]
fn email_and_phone_columns_have_more_than_one_name() {
    // Google shows the leads template only inside the account, so no spelling is called wrong here.
    for (mail, phone) in [("Email", "Phone Number"), ("Email Address", "Phone"), ("email", "phone number")] {
        let head = format!("{mail},{phone},Conversion Name,Conversion Time");
        let r = run(&format!("{head}\nana@example.com,+919876543210,Lead,2026-12-20 09:15:00+0000\n"));
        assert_eq!((r.kind, codes(&r)), (Kind::Upload, vec![]), "{head}");
    }
}
