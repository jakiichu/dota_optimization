const INVALID: &str = "Некорректный формат KeyValues";
pub fn skip(mut rest: &str) -> &str {
    loop {
        rest = rest.trim_start();
        if !rest.starts_with("//") {
            return rest;
        }
        rest = rest.split_once('\n').map_or("", |(_, tail)| tail);
    }
}

pub fn quoted(rest: &str) -> Result<(&str, &str), &'static str> {
    let text = skip(rest).strip_prefix('"').ok_or(INVALID)?;
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        if matches!(c, '\n' | '\r' | '\0') {
            return Err(INVALID);
        }
        if !escaped && c == '"' {
            return Ok((&text[..i], &text[i + 1..]));
        }
        escaped = !escaped && c == '\\';
    }
    Err(INVALID)
}
