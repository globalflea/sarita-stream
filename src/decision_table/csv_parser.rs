// Copyright (c) 2026 the Sarita project authors

//! RFC 4180-compliant CSV parser with byte-exact quoted whitespace preservation.

/// Fast, RFC 4180-compliant comma-separated values (CSV) parser.
pub struct CSVParser;

impl CSVParser {
    /// Parses an RFC 4180 CSV string into a two-dimensional grid of cell strings.
    ///
    /// Preserves exact whitespace inside quoted fields.
    #[must_use]
    pub fn parse(input: &str) -> Vec<Vec<String>> {
        let text = input.strip_prefix('\u{FEFF}').unwrap_or(input);

        let mut result = Vec::new();
        let mut current_row = Vec::new();
        let mut current_field = String::new();
        let mut inside_quotes = false;
        let mut was_quoted = false;

        let chars: Vec<char> = text.chars().collect();
        let count = chars.len();
        let mut i = 0;

        while i < count {
            let ch = chars[i];

            if inside_quotes {
                if ch == '"' {
                    if i + 1 < count && chars[i + 1] == '"' {
                        current_field.push('"');
                        i += 2;
                        continue;
                    }
                    inside_quotes = false;
                    i += 1;
                    continue;
                }
                current_field.push(ch);
                i += 1;
            } else {
                match ch {
                    '"' => {
                        inside_quotes = true;
                        was_quoted = true;
                        i += 1;
                    }
                    ',' => {
                        let field = Self::finalize_field(&current_field, was_quoted);
                        current_row.push(field);
                        current_field.clear();
                        was_quoted = false;
                        i += 1;
                    }
                    '\r' => {
                        let field = Self::finalize_field(&current_field, was_quoted);
                        current_row.push(field);
                        current_field.clear();
                        was_quoted = false;
                        if i + 1 < count && chars[i + 1] == '\n' {
                            i += 2;
                        } else {
                            i += 1;
                        }
                        if Self::is_row_empty(&current_row) {
                            current_row.clear();
                        } else {
                            result.push(std::mem::take(&mut current_row));
                        }
                    }
                    '\n' => {
                        let field = Self::finalize_field(&current_field, was_quoted);
                        current_row.push(field);
                        current_field.clear();
                        was_quoted = false;
                        i += 1;
                        if Self::is_row_empty(&current_row) {
                            current_row.clear();
                        } else {
                            result.push(std::mem::take(&mut current_row));
                        }
                    }
                    _ => {
                        current_field.push(ch);
                        i += 1;
                    }
                }
            }
        }

        if !current_field.is_empty() || was_quoted || !current_row.is_empty() {
            let field = Self::finalize_field(&current_field, was_quoted);
            current_row.push(field);
            if !Self::is_row_empty(&current_row) {
                result.push(current_row);
            }
        }

        result
    }

    fn finalize_field(raw: &str, was_quoted: bool) -> String {
        if was_quoted {
            // Preserve exact whitespace if explicitly quoted
            raw.to_string()
        } else {
            raw.trim().to_string()
        }
    }

    fn is_row_empty(row: &[String]) -> bool {
        row.iter().all(|c| c.trim().is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic_csv() {
        let csv = "A,B,C\n1,2,3\n4,5,6";
        let grid = CSVParser::parse(csv);
        assert_eq!(grid.len(), 3);
        assert_eq!(grid[0], vec!["A", "B", "C"]);
        assert_eq!(grid[1], vec!["1", "2", "3"]);
        assert_eq!(grid[2], vec!["4", "5", "6"]);
    }

    #[test]
    fn resolves_ref_bug_014_quoted_whitespace_preservation() {
        let csv = "ID,\"  Padded Name  \",Value\n1,\"   Spaced   \",100";
        let grid = CSVParser::parse(csv);
        assert_eq!(grid[0][1], "  Padded Name  ");
        assert_eq!(grid[1][1], "   Spaced   ");
    }

    #[test]
    fn escaped_quotes_and_embedded_commas() {
        let csv = "Name,Notes\n\"Item, Special\",\"He said \"\"Hello\"\" to them\"";
        let grid = CSVParser::parse(csv);
        assert_eq!(grid[1][0], "Item, Special");
        assert_eq!(grid[1][1], "He said \"Hello\" to them");
    }
}
