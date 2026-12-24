//! The names of files inside an artifact, what type they have, and which one is shown first.

use crate::{Error, Result};

const MAX_PATH_BYTES: usize = 1000;
const MAX_SEGMENT_BYTES: usize = 255;
const INDEX: &str = "index.html";
const UNKNOWN: &str = "application/octet-stream";

/// Checks the path of a file: relative, separated by `/`, and the same for every operating system that unpacks it.
pub fn check(path: &str) -> Result<()> {
    let refuse = |why: &str| Err(Error::invalid(format!("The path of a file {why}.")));
    if path.is_empty() || path.len() > MAX_PATH_BYTES {
        return refuse("has 1 to 1000 bytes");
    }
    if path.contains('\\') || path.chars().any(char::is_control) {
        return refuse("has no backslashes and no control characters");
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return refuse("is relative and has no empty, '.' or '..' parts");
        }
        if segment.len() > MAX_SEGMENT_BYTES {
            return refuse("has parts of at most 255 bytes");
        }
    }
    Ok(())
}

/// The type a file is delivered with. It follows from the name alone; what the uploader says does not count.
pub fn media_type(path: &str) -> String {
    let guess = mime_guess::from_path(path).first();
    guess.map_or_else(
        || UNKNOWN.to_owned(),
        |guess| guess.essence_str().to_owned(),
    )
}

/// What is shown first: the index page of the artifact or of its one folder, the only page, or the only file.
pub fn start_of<'a>(paths: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let paths: Vec<&str> = paths.into_iter().collect();
    if let [only] = paths[..] {
        return Some(only);
    }
    if let Some(index) = paths.iter().find(|path| **path == INDEX) {
        return Some(index);
    }
    let folder = paths.first()?.split_once('/').map(|(folder, _)| folder);
    let is_shared = |folder: &str| {
        let mut others = paths.iter().map(|path| path.split_once('/'));
        others.all(|parts| parts.is_some_and(|(first, _)| first == folder))
    };
    if let Some(folder) = folder.filter(|folder| is_shared(folder)) {
        let index = format!("{folder}/{INDEX}");
        if let Some(index) = paths.iter().find(|path| **path == index) {
            return Some(index);
        }
    }
    let mut pages = paths
        .into_iter()
        .filter(|path| !path.contains('/') && media_type(path) == "text/html");
    let page = pages.next()?;
    pages.next().is_none().then_some(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_inside_the_artifact() {
        for good in [
            "index.html",
            "assets/chart 1.png",
            "Übersicht/März.pdf",
            "..a/b..",
        ] {
            assert!(check(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "/etc/passwd",
            "a//b",
            "a/",
            "../a",
            "a/../b",
            "./a",
            "a\\b",
            "a\nb",
            "a\0",
        ] {
            assert!(check(bad).is_err(), "{bad:?}");
        }
        assert!(check(&"x".repeat(256)).is_err());
        assert!(check(&"x/".repeat(600)).is_err());
    }

    #[test]
    fn the_name_decides_the_type() {
        assert_eq!(media_type("a/Report.HTML"), "text/html");
        assert_eq!(media_type("data.unheard-of"), UNKNOWN);
        assert_eq!(media_type("README"), UNKNOWN);
        assert_eq!(media_type("x.svg"), "image/svg+xml");
    }

    #[test]
    fn the_first_page_is_found() {
        assert_eq!(start_of(["a.png", "index.html"]), Some("index.html"));
        assert_eq!(start_of(["r/a.png", "r/index.html"]), Some("r/index.html"));
        assert_eq!(start_of(["r/a.png", "s/index.html"]), None);
        assert_eq!(start_of(["report.html", "a.png"]), Some("report.html"));
        assert_eq!(start_of(["one.html", "two.html"]), None);
        assert_eq!(start_of(["offer.pdf"]), Some("offer.pdf"));
        assert_eq!(start_of(["offer.pdf", "plan.png"]), None);
        assert_eq!(start_of([]), None);
    }
}
