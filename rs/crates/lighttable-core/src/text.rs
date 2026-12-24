//! Text people and programs send.

use crate::{Error, Result};

const MAX_TITLE_CHARS: usize = 200;

/// Shortens text to at most `max` characters.
pub fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{kept}…")
}

/// One line without control characters.
pub fn line(text: &str) -> String {
    let plain = text.replace(char::is_control, " ");
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A title as it is kept: one line, neither empty nor endless.
pub fn title(text: &str) -> Result<String> {
    let title = line(text);
    if title.is_empty() {
        return Err(Error::invalid("An artifact needs a title."));
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(Error::invalid(format!(
            "A title has at most {MAX_TITLE_CHARS} characters."
        )));
    }
    Ok(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_one_line() {
        assert_eq!(
            title(" Post\n in\tNovember ").expect("valid"),
            "Post in November"
        );
        assert!(title(" \n ").is_err());
        assert!(title(&"x".repeat(201)).is_err());
        assert_eq!(clip("abcdef", 4), "abc…");
    }
}
