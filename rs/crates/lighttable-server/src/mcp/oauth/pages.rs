//! The two pages a person may see on the way through a sign-in.

use axum::{
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
};

/// No `form-action`: browsers apply it to every address a form leads to, and Entra may pass people on to the sign-in
/// of their own organisation. Nothing on these pages could add a form.
const CONTENT_POLICY: &str =
    "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'";

const STYLE: &str = "body{font-family:system-ui,sans-serif;max-width:34rem;margin:4rem auto;padding:0 1rem;\
line-height:1.5;color-scheme:light dark}button{font:inherit;padding:.6rem 1.2rem}";

/// The languages the web app has, too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    German,
}

impl Language {
    /// The first one of them the browser names; browsers name the one people prefer first.
    pub fn of(headers: &HeaderMap) -> Self {
        let accepted = headers.get(header::ACCEPT_LANGUAGE);
        let accepted = accepted.and_then(|value| value.to_str().ok());
        let mut known = accepted.unwrap_or_default().split(',').filter_map(|tag| {
            let tag = tag.trim().to_ascii_lowercase();
            match tag.split(['-', ';']).next() {
                Some("de") => Some(Self::German),
                Some("en") => Some(Self::English),
                _ => None,
            }
        });
        known.next().unwrap_or(Self::English)
    }

    const fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::German => "de",
        }
    }
}

/// Names the program that asks and lets the person go on. What the program is called is its own claim; where the
/// answer goes is checked.
pub fn consent(
    language: Language,
    action: &str,
    name: Option<&str>,
    host: &str,
    attempt: &str,
) -> Response {
    let host = escape(host);
    let named = |other: &str| format!("<strong>{}</strong>", escape(name.unwrap_or(other)));
    let (title, wish, warning, button) = match language {
        Language::English => (
            "Sign in to Lighttable",
            format!(
                "{} on this computer (<code>{host}</code>) wants to work with your artifacts in Lighttable in your \
                 name. It can open, change, share and delete what you can.",
                named("A program")
            ),
            "Go on only if you started this sign-in yourself.",
            "Sign in with Microsoft",
        ),
        Language::German => (
            "Bei Lighttable anmelden",
            format!(
                "{} auf diesem Computer (<code>{host}</code>) möchte in Lighttable in deinem Namen mit deinen \
                 Artefakten arbeiten. Das Programm kann öffnen, ändern, teilen und löschen, was du kannst.",
                named("Ein Programm")
            ),
            "Mach nur weiter, wenn du diese Anmeldung selbst begonnen hast.",
            "Mit Microsoft anmelden",
        ),
    };
    let body = format!(
        "<p>{wish}</p><p>{warning}</p>\
         <form method=\"post\" action=\"{action}\">\
         <input type=\"hidden\" name=\"attempt\" value=\"{attempt}\">\
         <button type=\"submit\">{button}</button></form>"
    );
    page(StatusCode::OK, language, title, &body)
}

pub fn refusal(reason: &str) -> Response {
    let body = format!("<p>{}</p>", escape(reason));
    let title = "The sign-in did not work";
    page(StatusCode::BAD_REQUEST, Language::English, title, &body)
}

fn page(status: StatusCode, language: Language, title: &str, body: &str) -> Response {
    let code = language.code();
    let html = format!(
        "<!doctype html><html lang=\"{code}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{title}</title>\
         <style>{STYLE}</style></head><body><h1>{title}</h1>{body}</body></html>"
    );
    let headers = [
        (header::CONTENT_SECURITY_POLICY, CONTENT_POLICY),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
    ];
    (status, headers, Html(html)).into_response()
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preferred_language_counts() {
        let of = |value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::ACCEPT_LANGUAGE, value.parse().expect("a header"));
            Language::of(&headers)
        };
        assert_eq!(of("de-DE,de;q=0.9,en;q=0.8"), Language::German);
        assert_eq!(of("fr, en;q=0.8, de;q=0.5"), Language::English);
        assert_eq!(of("fr"), Language::English);
        assert_eq!(Language::of(&HeaderMap::new()), Language::English);
    }

    #[test]
    fn names_are_text_and_nothing_else() {
        assert_eq!(
            escape(r#"<b onload="x('&')">"#),
            "&lt;b onload=&quot;x(&#39;&amp;&#39;)&quot;&gt;"
        );
    }
}
