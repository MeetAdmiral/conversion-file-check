//! Good files, damaged at random. The check may say anything about them, but it must not panic.
use conversion_file_check::{check, unix_time, Kind, Options};

const FILES: [&str; 3] = [
    "Parameters:TimeZone=+0000\nGoogle Click ID,Conversion Name,Conversion Time,Conversion Value,Conversion Currency\nCj0KCQiA5vb-BRCRARIsAJBKc6IkQ,Contact form,2026-12-20 09:15:00,1250.5,INR\n",
    "gclid,gbraid,wbraid,conversion_name,conversion_event_time,conversion_value,currency_code,order_id\n,0AAAAAbraid1,,Contact form,2026-12-27T09:15:00+00:00,1250.5,INR,A-77\n",
    "Email,Phone Number,Conversion Name,Conversion Time\nana@example.com,+919876543210,Lead,\"Dec 20, 2026 5:01:54 PM\"\n",
];
const PIECES: [&str; 20] = [
    "\"",
    ",",
    "\n",
    "\r",
    "é",
    "💩",
    "\u{feff}",
    "-",
    ":",
    "/",
    "\t",
    ";",
    "\0",
    "=",
    " ",
    "٣",
    "+",
    "@",
    "AM",
    "99999999999999999999",
];

struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }
}

#[test]
fn damaged_files_never_panic() {
    let mut dice = Dice(20_261_227);
    let mut options = Options::at(unix_time(2026, 12, 27, 12, 0, 0));
    for _ in 0..60_000 {
        let mut bytes = FILES[dice.roll(3)].as_bytes().to_vec();
        for _ in 0..=dice.roll(9) {
            let at = dice.roll(bytes.len() + 1);
            match dice.roll(10) {
                0..=4 => drop(bytes.splice(at..at, PIECES[dice.roll(20)].bytes())),
                5..=7 => drop(bytes.drain(at..(at + dice.roll(12)).min(bytes.len()))),
                _ => bytes.insert(at, dice.roll(256) as u8),
            }
        }
        options.kind = [None, Some(Kind::Upload), Some(Kind::DataManager)][dice.roll(3)];
        check(&bytes, &options);
    }
}
