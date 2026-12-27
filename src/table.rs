//! Reads comma or tab separated text and keeps the line each row starts on.

pub struct Row {
    pub line: usize,
    pub cells: Vec<String>,
}

pub struct OpenQuote {
    pub line: usize,
}

/// Splits `text` into rows. A quoted cell may hold separators, doubled quotes and line breaks.
pub fn read(text: &str, separator: char, first_line: usize) -> Result<Vec<Row>, OpenQuote> {
    let mut rows = Vec::new();
    let mut chars = text.chars().peekable();
    let mut line = first_line;
    while chars.peek().is_some() {
        let start = line;
        let mut cells = Vec::new();
        loop {
            let mut cell = String::new();
            if chars.peek() == Some(&'"') {
                chars.next();
                loop {
                    match chars.next() {
                        Some('"') if chars.peek() == Some(&'"') => {
                            chars.next();
                            cell.push('"');
                        }
                        Some('"') => break,
                        Some(c) => {
                            if c == '\n' {
                                line += 1;
                            }
                            cell.push(c);
                        }
                        None => return Err(OpenQuote { line: start }),
                    }
                }
            }
            while let Some(&c) = chars.peek() {
                if c == separator || c == '\n' {
                    break;
                }
                chars.next();
                if !(c == '\r' && matches!(chars.peek(), Some('\n') | None)) {
                    cell.push(c);
                }
            }
            cells.push(cell);
            if chars.next() != Some(separator) {
                break;
            }
        }
        line += 1;
        rows.push(Row { line: start, cells });
    }
    Ok(rows)
}
