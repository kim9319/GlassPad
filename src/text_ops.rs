/// Converts a Unicode character index to a UTF-8 byte index (clamped to `s.len()`).
pub fn char_to_byte_index(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(byte_idx, _)| byte_idx)
        .unwrap_or(s.len())
}

/// Converts a Unicode character index to a UTF-16 code unit offset (for Win32 RichEdit).
pub fn char_to_utf16_index(s: &str, char_idx: usize) -> usize {
    s.chars().take(char_idx).map(char::len_utf16).sum()
}

/// Converts a UTF-16 code unit offset (from Win32 RichEdit) to a Unicode character index.
pub fn utf16_to_char_index(s: &str, utf16_idx: usize) -> usize {
    let mut u16_pos = 0usize;
    let mut ch_pos = 0usize;
    for ch in s.chars() {
        if u16_pos >= utf16_idx {
            break;
        }
        u16_pos += ch.len_utf16();
        ch_pos += 1;
    }
    ch_pos
}

/// Returns 1-based `(line, column)` at the given Unicode character index.
pub fn line_col_at_char(s: &str, char_idx: usize) -> (usize, usize) {
    let mut line = 1usize;
    let mut col = 1usize;
    for (i, ch) in s.chars().enumerate() {
        if i == char_idx {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

pub fn line_count(s: &str) -> usize {
    s.chars().filter(|&c| c == '\n').count() + 1
}

/// Returns the Unicode character index at the start of `target_line_1based`.
pub fn char_index_of_line(s: &str, target_line_1based: usize) -> usize {
    if target_line_1based <= 1 {
        return 0;
    }
    let mut line = 1usize;
    for (i, ch) in s.chars().enumerate() {
        if ch == '\n' {
            line += 1;
            if line == target_line_1based {
                return i + 1;
            }
        }
    }
    s.chars().count()
}

/// Returns `(char_count, word_count)` for status bar display.
pub fn word_and_char_counts(s: &str) -> (usize, usize) {
    let chars = s.chars().count();
    let words = s.split_whitespace().count();
    (chars, words)
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn matches_whole_word(chars: &[char], start: usize, end: usize) -> bool {
    let left_ok = start == 0 || !is_word_char(chars[start - 1]);
    let right_ok = end >= chars.len() || !is_word_char(chars[end]);
    left_ok && right_ok
}

/// Finds all non-overlapping occurrences of `query` in `haystack`, returning
/// `(start_char, end_char)` spans in original `haystack` character coordinates.
pub fn find_all_matches(
    haystack: &str,
    query: &str,
    match_case: bool,
    whole_word: bool,
) -> Vec<(usize, usize)> {
    if query.is_empty() || haystack.is_empty() {
        return Vec::new();
    }

    let orig_chars: Vec<char> = haystack.chars().collect();

    if match_case {
        let needle: Vec<char> = query.chars().collect();
        let mut results = Vec::new();
        let mut i = 0;
        while i + needle.len() <= orig_chars.len() {
            if orig_chars[i..i + needle.len()] == needle[..] {
                let end = i + needle.len();
                if !whole_word || matches_whole_word(&orig_chars, i, end) {
                    results.push((i, end));
                    i = end;
                    continue;
                }
            }
            i += 1;
        }
        return results;
    }

    let mut folded: Vec<char> = Vec::with_capacity(orig_chars.len());
    let mut orig_idx_map: Vec<usize> = Vec::with_capacity(orig_chars.len());
    for (orig_i, &ch) in orig_chars.iter().enumerate() {
        for lc in ch.to_lowercase() {
            folded.push(lc);
            orig_idx_map.push(orig_i);
        }
    }
    let needle: Vec<char> = query.chars().flat_map(|c| c.to_lowercase()).collect();
    if needle.is_empty() {
        return Vec::new();
    }

    let mut results = Vec::new();
    let mut i = 0;
    while i + needle.len() <= folded.len() {
        if folded[i..i + needle.len()] == needle[..] {
            let orig_start = orig_idx_map[i];
            let orig_end = orig_idx_map[i + needle.len() - 1] + 1;
            if !whole_word || matches_whole_word(&orig_chars, orig_start, orig_end) {
                results.push((orig_start, orig_end));
                i += needle.len();
                continue;
            }
        }
        i += 1;
    }
    results
}

/// Replaces all non-overlapping matches and returns `(new_text, count)`.
pub fn replace_all_matches(
    haystack: &str,
    query: &str,
    replacement: &str,
    match_case: bool,
    whole_word: bool,
) -> (String, usize) {
    let matches = find_all_matches(haystack, query, match_case, whole_word);
    if matches.is_empty() {
        return (haystack.to_owned(), 0);
    }

    let count = matches.len();
    let mut out = String::with_capacity(haystack.len());
    let mut last_byte = 0usize;
    for (start_char, end_char) in matches {
        let start_b = char_to_byte_index(haystack, start_char);
        let end_b = char_to_byte_index(haystack, end_char);
        out.push_str(&haystack[last_byte..start_b]);
        out.push_str(replacement);
        last_byte = end_b;
    }
    out.push_str(&haystack[last_byte..]);
    (out, count)
}

/// Finds all non-overlapping regex matches of `pattern` in `haystack`, returning
/// `(start_char, end_char)` spans in original `haystack` character coordinates.
pub fn find_all_matches_regex(
    haystack: &str,
    pattern: &str,
    match_case: bool,
    whole_word: bool,
) -> Result<Vec<(usize, usize)>, String> {
    if pattern.is_empty() || haystack.is_empty() {
        return Ok(Vec::new());
    }
    let mut built = String::new();
    if !match_case {
        built.push_str("(?i)");
    }
    if whole_word {
        built.push_str(r"\b(?:");
        built.push_str(pattern);
        built.push_str(r")\b");
    } else {
        built.push_str(pattern);
    }
    let re = regex_lite::Regex::new(&built).map_err(|e| e.to_string())?;
    let mut results = Vec::new();
    for m in re.find_iter(haystack) {
        if m.start() == m.end() {
            continue;
        }
        let sc = haystack[..m.start()].chars().count();
        let ec = sc + haystack[m.start()..m.end()].chars().count();
        results.push((sc, ec));
    }
    Ok(results)
}

/// Replaces all non-overlapping regex matches (supporting capture groups like `$1`).
pub fn replace_all_matches_regex(
    haystack: &str,
    pattern: &str,
    replacement: &str,
    match_case: bool,
    whole_word: bool,
) -> Result<(String, usize), String> {
    if pattern.is_empty() || haystack.is_empty() {
        return Ok((haystack.to_owned(), 0));
    }
    let mut built = String::new();
    if !match_case {
        built.push_str("(?i)");
    }
    if whole_word {
        built.push_str(r"\b(?:");
        built.push_str(pattern);
        built.push_str(r")\b");
    } else {
        built.push_str(pattern);
    }
    let re = regex_lite::Regex::new(&built).map_err(|e| e.to_string())?;
    let count = re.find_iter(haystack).filter(|m| m.start() != m.end()).count();
    if count == 0 {
        return Ok((haystack.to_owned(), 0));
    }
    let replaced = re.replace_all(haystack, replacement).into_owned();
    Ok((replaced, count))
}

/// Returns the leading spaces/tabs of the line containing `char_idx`.
pub fn line_leading_indent(s: &str, char_idx: usize) -> String {
    let byte_idx = char_to_byte_index(s, char_idx);
    let line_start = s[..byte_idx].rfind('\n').map(|i| i + 1).unwrap_or(0);
    s[line_start..byte_idx]
        .chars()
        .take_while(|&c| c == ' ' || c == '\t')
        .collect()
}

/// Expands a `(sel_start_char, sel_end_char)` range to full line byte bounds `(start_b, end_b)`
/// (excluding trailing `\n` of the last selected line).
fn selected_line_bounds(s: &str, sel_start_char: usize, sel_end_char: usize) -> (usize, usize) {
    let a = char_to_byte_index(s, sel_start_char.min(sel_end_char));
    let mut b = char_to_byte_index(s, sel_start_char.max(sel_end_char));
    // If selection ends exactly at start of next line, don't include that extra line
    if b > a && s.as_bytes().get(b - 1) == Some(&b'\n') {
        b -= 1;
    }
    let start_b = s[..a].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let end_b = s[b..].find('\n').map(|i| b + i).unwrap_or(s.len());
    (start_b, end_b)
}

/// Duplicates the line(s) covered by `(sel_start, sel_end)`.
/// Returns `(replace_start_char, replace_end_char, insert_text, new_sel_start, new_sel_end)`.
pub fn plan_duplicate_lines(
    s: &str,
    sel_start_char: usize,
    sel_end_char: usize,
) -> (usize, usize, String, usize, usize) {
    let (start_b, end_b) = selected_line_bounds(s, sel_start_char, sel_end_char);
    let block = &s[start_b..end_b];
    let replacement = format!("{block}\n{block}");
    let start_c = s[..start_b].chars().count();
    let end_c = s[..end_b].chars().count();
    let shift = block.chars().count() + 1;
    (
        start_c,
        end_c,
        replacement,
        sel_start_char.min(sel_end_char) + shift,
        sel_end_char.max(sel_start_char) + shift,
    )
}

/// Swaps the selected line(s) with the line immediately above.
/// Returns `Some((replace_start_char, replace_end_char, replacement_text, new_sel_start, new_sel_end))`.
pub fn plan_move_lines_up(
    s: &str,
    sel_start_char: usize,
    sel_end_char: usize,
) -> Option<(usize, usize, String, usize, usize)> {
    let (start_b, end_b) = selected_line_bounds(s, sel_start_char, sel_end_char);
    if start_b == 0 {
        return None;
    }
    let prev_nl = start_b - 1;
    let prev_start_b = s[..prev_nl].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let prev_line = &s[prev_start_b..prev_nl];
    let block = &s[start_b..end_b];
    let replacement = format!("{block}\n{prev_line}");
    let shift = prev_line.chars().count() + 1;
    let r_start_c = s[..prev_start_b].chars().count();
    let r_end_c = s[..end_b].chars().count();
    Some((
        r_start_c,
        r_end_c,
        replacement,
        sel_start_char.min(sel_end_char).saturating_sub(shift),
        sel_end_char.max(sel_start_char).saturating_sub(shift),
    ))
}

/// Swaps the selected line(s) with the line immediately below.
/// Returns `Some((replace_start_char, replace_end_char, replacement_text, new_sel_start, new_sel_end))`.
pub fn plan_move_lines_down(
    s: &str,
    sel_start_char: usize,
    sel_end_char: usize,
) -> Option<(usize, usize, String, usize, usize)> {
    let (start_b, end_b) = selected_line_bounds(s, sel_start_char, sel_end_char);
    if end_b >= s.len() {
        return None;
    }
    let next_start_b = end_b + 1;
    let next_end_b = s[next_start_b..]
        .find('\n')
        .map(|i| next_start_b + i)
        .unwrap_or(s.len());
    let next_line = &s[next_start_b..next_end_b];
    let block = &s[start_b..end_b];
    let replacement = format!("{next_line}\n{block}");
    let shift = next_line.chars().count() + 1;
    let r_start_c = s[..start_b].chars().count();
    let r_end_c = s[..next_end_b].chars().count();
    Some((
        r_start_c,
        r_end_c,
        replacement,
        sel_start_char.min(sel_end_char) + shift,
        sel_end_char.max(sel_start_char) + shift,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_col_and_utf16_with_unicode() {
        let s = "Hi 世界\n🚀 line2";
        assert_eq!(line_count(s), 2);
        assert_eq!(line_col_at_char(s, 0), (1, 1));
        assert_eq!(line_col_at_char(s, 5), (1, 6));
        assert_eq!(line_col_at_char(s, 6), (2, 1));
        assert_eq!(line_col_at_char(s, 7), (2, 2));
        assert_eq!(char_index_of_line(s, 1), 0);
        assert_eq!(char_index_of_line(s, 2), 6);
        assert_eq!(char_to_utf16_index(s, 6), 6);
        assert_eq!(char_to_utf16_index(s, 7), 8); // surrogate pair
        assert_eq!(utf16_to_char_index(s, 8), 7);
    }

    #[test]
    fn find_and_replace_case_and_whole_word() {
        let text = "Hello hello HELLO_WORLD hello!\n你好世界 你好";
        assert_eq!(
            find_all_matches(text, "hello", false, false),
            vec![(0, 5), (6, 11), (12, 17), (24, 29)]
        );
        assert_eq!(
            find_all_matches(text, "hello", true, false),
            vec![(6, 11), (24, 29)]
        );
        assert_eq!(
            find_all_matches(text, "hello", false, true),
            vec![(0, 5), (6, 11), (24, 29)]
        );
        assert_eq!(
            find_all_matches(text, "你好", false, false),
            vec![(31, 33), (36, 38)]
        );

        let (replaced, count) = replace_all_matches(text, "hello", "hi", false, true);
        assert_eq!(count, 3);
        assert_eq!(replaced, "hi hi HELLO_WORLD hi!\n你好世界 你好");
    }

    #[test]
    fn find_handles_unicode_case_expansion() {
        let text = "İSTANBUL and istanbul";
        let matches = find_all_matches(text, "i\u{307}stanbul", false, false);
        assert_eq!(matches, vec![(0, 8)]);
        let (out, count) = replace_all_matches(text, "i\u{307}stanbul", "CITY", false, false);
        assert_eq!(count, 1);
        assert_eq!(out, "CITY and istanbul");
    }

    #[test]
    fn regex_find_and_replace_groups() {
        let text = "user=alice id=42\nuser=bob id=7";
        let m = find_all_matches_regex(text, r"id=\d+", false, false).unwrap();
        assert_eq!(m, vec![(11, 16), (26, 30)]);
        let (out, count) =
            replace_all_matches_regex(text, r"user=(\w+) id=(\d+)", "$1:#$2", true, false)
                .unwrap();
        assert_eq!(count, 2);
        assert_eq!(out, "alice:#42\nbob:#7");
        assert!(find_all_matches_regex(text, r"[unclosed", false, false).is_err());
    }

    #[test]
    fn auto_indent_duplicate_and_move_lines() {
        let s = "    alpha\nbeta\ngamma";
        assert_eq!(line_leading_indent(s, 7), "    ");
        assert_eq!(line_leading_indent(s, 12), "");

        let (rs, re, rep, ns, ne) = plan_duplicate_lines(s, 10, 10);
        assert_eq!(rs, 10);
        assert_eq!(re, 14);
        assert_eq!(rep, "beta\nbeta");
        assert_eq!((ns, ne), (15, 15));

        let (us, ue, urep, uns, une) = plan_move_lines_up(s, 11, 11).unwrap();
        assert_eq!((us, ue), (0, 14));
        assert_eq!(urep, "beta\n    alpha");
        assert_eq!((uns, une), (1, 1));
        assert!(plan_move_lines_up(s, 2, 2).is_none());

        let (ds, de, drep, dns, dne) = plan_move_lines_down(s, 11, 11).unwrap();
        assert_eq!((ds, de), (10, 20));
        assert_eq!(drep, "gamma\nbeta");
        assert_eq!((dns, dne), (17, 17));
        assert!(plan_move_lines_down(s, 18, 18).is_none());
    }
}
