# conversion-file-check

Checks a Google Ads offline conversion file before you upload it, and names each line to fix. The file stays on your computer: the program opens no network connection.

```
$ conversion-file-check leads.csv
leads.csv: 5 rows, checked by the upload template rules

line 4, error (time-format): "27/12/2026 09:15:00" has the day first. With slashes Google reads the month first. Write it like 2026-12-20 17:01:54.
line 5, error (too-old): This conversion is 116 days old. The click came before it, and Google keeps a click id for 90 days.
line 5, error (value): "1,400.00" is not a plain number. Leave out currency signs and thousands separators and use a point for decimals: 1250.50.
line 6, warning (duplicate): Same person, conversion name and time as line 3. Google counts the two once.
line 7, warning (click-id-lowercase): The click id that starts with "eaiaiqob" has no capital letters. Something on the way may have turned it into small letters, and then Google does not know it.

3 errors, 2 warnings.
```

## Install

```
snap install conversion-file-check
cargo install conversion-file-check
```

## Two kinds of file

Google Ads takes offline conversions in two ways, and their rules differ. The first lines of the file decide which rules are used. Set it yourself with `--for`.

| | `--for upload` | `--for data-manager` |
|---|---|---|
| Where | Conversions, Uploads, with Google's template | Data Manager, with your own table |
| Column names | exactly as in the template | your own, linked in Data Manager |
| More columns | not allowed | allowed |
| First line | may be `Parameters:TimeZone=-0500` | must be the column names |
| `2026-12-20T09:15:00Z` | not in Google's list | fine |
| A time without a time zone | an error without the Parameters line | uses the fallback you pick, or skips the row |

If a column in your table has a name the program does not know, say what it holds: `--column "time=Closed at"`.

## What it looks for

| Rule | Level | Meaning |
|---|---|---|
| `workbook`, `encoding`, `empty`, `no-rows` | error | an Excel workbook, UTF-16, nothing to read |
| `byte-order-mark` | warning | an invisible mark Excel puts at the start |
| `semicolons`, `open-quote`, `cell-count` | error | the columns do not line up |
| `unknown-column`, `column-spelling`, `missing-column`, `doubled-column`, `column-name` | error | column names |
| `parameters-line` | error | a Parameters line in a Data Manager file |
| `time-zone` | error | a time zone Google does not take, such as `+05:30` in the Parameters line |
| `no-time-zone` | error or warning | no time zone in the file |
| `no-time`, `time-format` | error | a time that is empty or in none of the forms Google lists |
| `ambiguous-date` | warning | `12/01/2026` and nothing in the file that settles it |
| `too-old` | error | over 90 days with a click id, over 63 without one |
| `future` | warning | a time that has not come yet |
| `no-identifier` | error | no click id, email address or phone number |
| `click-id` | error | a web address, a space or another sign that no click id has |
| `click-id-short`, `click-id-lowercase` | warning | cut off, or turned into small letters on the way |
| `no-name`, `name-unknown` | error | an empty name, or one you did not list with `--name` |
| `name-spaces`, `name-case` | warning | a name that will not match exactly |
| `value` | error | `$10`, `1,250.50`, `10 USD` |
| `value-negative` | warning | a value below zero |
| `currency` | error or warning | not a code of ISO 4217, or in small letters |
| `duplicate`, `order-id` | warning | the same conversion or order twice |
| `consent` | error or warning | anything but `Granted`, `Denied` or empty |
| `email`, `phone` | error | an address or number that is not complete |
| `hash-kind` | error | MD5, SHA-1 or SHA-512 where Google matches SHA-256 |
| `hash-of-nothing` | error | the hash of an empty cell |
| `hash-uppercase`, `hash-mixed` | warning | capital letters in a hash, or hashed and plain rows in one column |

Findings show the first eight signs of a click id. They never show what is in the email and phone columns.

## In a script

`--json` prints one object. The program ends with 0 when there is nothing to fix, 1 when there are errors and 2 when it could not read the file. With `--strict` warnings count too.

```
conversion-file-check --json --strict leads.csv > result.json || exit 1
```

It is also a Rust library without dependencies: see the [documentation](https://docs.rs/conversion-file-check).

## What it cannot see

Some problems only show in your account: a click that belongs to another account, a conversion action that is newer than the click, or one of the wrong type. It reads conversions, not adjustments or hotel files, and CSV or tab separated text, not Excel workbooks.

The rules come from Google's help pages, read on 27 December 2026: [importing from files](https://support.google.com/google-ads/answer/7014069), [guidelines](https://support.google.com/google-ads/answer/15081888), [errors](https://support.google.com/google-ads/answer/13321563), [questions](https://support.google.com/google-ads/answer/10029210), and [preparing data for Data Manager](https://support.google.com/google-ads-data-manager/answer/14184381). If Google changes one, please open an issue.

Made by [Admiral](https://meetadmiral.com/google-ads-offline-conversion-file-check). Not made or approved by Google. Google Ads is a trademark of Google LLC. MIT licence.
