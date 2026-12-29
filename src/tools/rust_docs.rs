//! Small, read-only excerpts from the Rust documentation installed with rustup.
//! The model chooses a Rust item, never a file path. This reference text is
//! transient tool evidence and has no authority over project permissions.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;

const MAX_ITEM_BYTES: usize = 120;
const MAX_HTML_BYTES: u64 = 2 * 1024 * 1024;
const MAX_EXCERPT_CHARS: usize = 360;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemArgs {
    item: String,
}

/// Accept only symbolic Rust items and a few named Book chapters. A model
/// cannot turn this tool into a read of an arbitrary local file.
pub(crate) fn parse(raw: &str) -> io::Result<Vec<String>> {
    let args: ItemArgs = serde_json::from_str(raw)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    let items: Vec<String> = args
        .item
        .split(',')
        .map(|item| item.trim().to_owned())
        .collect();
    if items.is_empty() || items.len() > 3 {
        return Err(invalid_item());
    }
    for item in &items {
        validate_item(item)?;
    }
    Ok(items)
}

fn validate_item(item: &str) -> io::Result<()> {
    if item.len() > MAX_ITEM_BYTES {
        return Err(invalid_item());
    }
    if book_page(item).is_some() {
        return Ok(());
    }
    let parts: Vec<_> = item.split("::").collect();
    if parts.len() < 2
        || parts.len() > 7
        || parts[0] != "std"
        || parts[1..].iter().any(|part| {
            part.is_empty()
                || !part.as_bytes()[0].is_ascii_alphabetic()
                || !part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
    {
        return Err(invalid_item());
    }
    Ok(())
}

fn invalid_item() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "Invalid Rust documentation item",
    )
}

fn book_page(item: &str) -> Option<&'static str> {
    match item {
        "book::ownership" => Some("ch04-01-what-is-ownership.html"),
        "book::references" => Some("ch04-02-references-and-borrowing.html"),
        "book::slices" => Some("ch04-03-slices.html"),
        "book::strings" => Some("ch08-02-strings.html"),
        "book::hash-maps" => Some("ch08-03-hash-maps.html"),
        "book::error-handling" => Some("ch09-02-recoverable-errors-with-result.html"),
        _ => None,
    }
}

fn rustup_home() -> io::Result<PathBuf> {
    if let Some(path) = std::env::var_os("RUSTUP_HOME") {
        return Ok(PathBuf::from(path));
    }
    let home = std::env::var_os("HOME")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is missing"))?;
    Ok(PathBuf::from(home).join(".rustup"))
}

/// `rustup show` only identifies the selected installed toolchain. It neither
/// opens a browser nor installs documentation. A missing component fails closed.
fn documentation_root(project_root: &Path) -> io::Result<(PathBuf, String)> {
    let mut child = Command::new("rustup")
        .args(["show", "active-toolchain"])
        .current_dir(project_root)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if child.try_wait()?.is_some() {
            break;
        }
        if Instant::now() >= deadline {
            child.kill()?;
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "rustup lookup timed out",
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Active Rust toolchain is unavailable",
        ));
    }
    let text = String::from_utf8(output.stdout)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid rustup output"))?;
    let toolchain = text.split_whitespace().next().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "Missing active Rust toolchain")
    })?;
    if !toolchain
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid active Rust toolchain",
        ));
    }
    let home = rustup_home()?.canonicalize()?;
    let toolchains = home.join("toolchains").canonicalize()?;
    let root = toolchains
        .join(toolchain)
        .join("share/doc/rust/html")
        .canonicalize()?;
    if !root.starts_with(&toolchains) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Rust documentation root escaped rustup toolchains",
        ));
    }
    Ok((root, toolchain.to_owned()))
}

fn item_file(root: &Path, item: &str) -> io::Result<(PathBuf, Option<String>)> {
    if let Some(page) = book_page(item) {
        return Ok((root.join("book").join(page), None));
    }
    let parts: Vec<_> = item.split("::").collect();
    let name = parts.last().expect("validated Rust item");
    let parent = parts[..parts.len() - 1].iter().collect::<PathBuf>();
    for kind in [
        "struct",
        "enum",
        "trait",
        "fn",
        "macro",
        "type",
        "primitive",
    ] {
        let file = root.join(&parent).join(format!("{kind}.{name}.html"));
        if file.is_file() {
            return Ok((file, None));
        }
    }
    if parts.len() == 3 && parts[1] == "primitive" {
        let file = root.join("std").join(format!("primitive.{name}.html"));
        if file.is_file() {
            return Ok((file, None));
        }
    }
    let module = root.join(&parent).join(name).join("index.html");
    if module.is_file() {
        return Ok((module, None));
    }
    if parts.len() >= 3 {
        let owner = parts[parts.len() - 2];
        let module = parts[..parts.len() - 2].iter().collect::<PathBuf>();
        for kind in ["struct", "enum", "trait"] {
            let file = root.join(&module).join(format!("{kind}.{owner}.html"));
            if file.is_file() {
                return Ok((file, Some((*name).to_owned())));
            }
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "Rust documentation item was not found",
    ))
}

fn read_document(root: &Path, file: &Path) -> io::Result<String> {
    let file = file.canonicalize()?;
    if !file.starts_with(root) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Rust documentation file escaped its root",
        ));
    }
    let metadata = fs::metadata(&file)?;
    if !metadata.is_file() || metadata.len() > MAX_HTML_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Rust documentation file is not a bounded regular file",
        ));
    }
    fs::read_to_string(file)
}

fn section<'a>(html: &'a str, method: Option<&str>, book: bool) -> io::Result<&'a str> {
    if let Some(method) = method {
        let anchor = format!("<section id=\"method.{method}\"");
        let start = html.find(&anchor).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "Rust method section was not found")
        })?;
        let header = html[start..]
            .find("<h4 class=\"code-header\">")
            .map(|offset| start + offset)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Rust method signature was not found",
                )
            })?;
        let end = html[start + anchor.len()..]
            .find("<details class=\"toggle method-toggle\"")
            .map(|offset| start + anchor.len() + offset)
            .unwrap_or(html.len());
        return Ok(&html[header..end]);
    }
    let marker = if book {
        "<main>"
    } else {
        "<div class=\"docblock\">"
    };
    let start = html.find(marker).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "Rust documentation body was not found",
        )
    })?;
    let start = start + marker.len();
    let mut end = html.len().min(start + 12000);
    while !html.is_char_boundary(end) {
        end -= 1;
    }
    Ok(&html[start..end])
}

/// Keep enough text for a signature and its explanation without feeding an
/// entire reference page or Book chapter to a small local model.
fn plain_excerpt(html: &str, limit: usize) -> (String, bool) {
    let mut text = String::new();
    let mut inside_tag = false;
    let mut tag = String::new();
    let mut entity = String::new();
    let mut inside_entity = false;
    for character in html.chars() {
        if inside_tag {
            if character == '>' {
                inside_tag = false;
                let name = tag
                    .trim_start_matches('/')
                    .split_whitespace()
                    .next()
                    .unwrap_or("");
                if matches!(
                    name,
                    "p" | "div" | "h1" | "h2" | "h3" | "h4" | "br" | "li" | "section" | "summary"
                ) {
                    text.push(' ');
                }
                tag.clear();
            } else if tag.len() < 80 {
                tag.push(character);
            }
            continue;
        }
        if character == '<' {
            inside_tag = true;
            tag.clear();
            continue;
        }
        if inside_entity {
            if character == ';' {
                let decoded = match entity.as_str() {
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "amp" => Some('&'),
                    "quot" => Some('"'),
                    "apos" | "#39" => Some('\''),
                    "nbsp" => Some(' '),
                    _ => entity
                        .strip_prefix("#x")
                        .and_then(|value| u32::from_str_radix(value, 16).ok())
                        .or_else(|| {
                            entity
                                .strip_prefix('#')
                                .and_then(|value| value.parse().ok())
                        })
                        .and_then(char::from_u32),
                };
                if let Some(decoded) = decoded {
                    text.push(decoded);
                }
                entity.clear();
                inside_entity = false;
            } else if entity.len() < 16 {
                entity.push(character);
            } else {
                inside_entity = false;
                entity.clear();
            }
            continue;
        }
        if character == '&' {
            inside_entity = true;
            continue;
        }
        text.push(character);
    }
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut excerpt: String = normalized.chars().take(limit).collect();
    let truncated = normalized.chars().count() > limit;
    if truncated && let Some(last_space) = excerpt.rfind(' ') {
        excerpt.truncate(last_space);
    }
    (excerpt, truncated)
}

pub(crate) fn lookup(items: &[String], project_root: &Path) -> io::Result<serde_json::Value> {
    let (root, toolchain) = documentation_root(project_root)?;
    let version_info = read_document(&root, &root.join("version_info.html"))?;
    let rust_version = version_info
        .split("Rust</a>")
        .nth(1)
        .and_then(|text| text.split('<').next())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "Rust documentation version is missing",
            )
        })?;
    let mut results = Vec::new();
    for item in items {
        match lookup_in_root(item, &root, MAX_EXCERPT_CHARS / items.len()) {
            Ok(result) => results.push(result),
            Err(error) => {
                results.push(serde_json::json!({"ok":false,"item":item,"error":error.to_string()}))
            }
        }
    }
    Ok(
        serde_json::json!({"ok":true,"toolchain":toolchain,"rust_version":rust_version,"results":results}),
    )
}

fn lookup_in_root(item: &str, root: &Path, excerpt_limit: usize) -> io::Result<serde_json::Value> {
    let (file, method) = item_file(root, item)?;
    let html = read_document(root, &file)?;
    let title = html
        .split("<title>")
        .nth(1)
        .and_then(|text| text.split("</title>").next())
        .unwrap_or(item)
        .chars()
        .take(120)
        .collect::<String>();
    let excerpt = section(&html, method.as_deref(), book_page(item).is_some())?;
    let (text, truncated) = plain_excerpt(excerpt, excerpt_limit);
    if text.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Rust documentation section was empty",
        ));
    }
    Ok(serde_json::json!({
        "ok": true,
        "item": item,
        "title": title,
        "section": method.as_deref().unwrap_or(item),
        "source": format!("{}{}", file.strip_prefix(root).unwrap_or(&file).display(),
            method.as_ref().map(|name| format!("#method.{name}")).unwrap_or_default()),
        "excerpt": text,
        "truncated": truncated
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbolic_items_cannot_name_files() {
        assert!(parse(r#"{"item":"std::collections::HashMap::entry"}"#).is_ok());
        assert!(parse(r#"{"item":"book::references"}"#).is_ok());
        assert_eq!(
            parse(r#"{"item":"std::collections::HashMap::entry, std::collections::HashMap::get"}"#)
                .unwrap()
                .len(),
            2
        );
        for item in [
            "../secret",
            "std::../secret",
            "std::fs::File/../../secret",
            "book::../../secret",
            "std::x::y\u{0}",
        ] {
            assert!(parse(&serde_json::json!({"item":item}).to_string()).is_err());
        }
    }

    #[test]
    fn method_excerpt_preserves_ownership_signature() {
        let html = r#"<section id="method.entry"><h4 class="code-header">pub fn entry(&amp;mut self, key: K) -&gt; Entry</h4><div>Gets an entry.</div><details class="toggle method-toggle"><section id="method.get"><h4 class="code-header">pub fn get&lt;Q&gt;(&amp;self, k: &amp;Q)</h4>"#;
        let entry = section(html, Some("entry"), false).unwrap();
        let (text, _) = plain_excerpt(entry, 600);
        assert!(text.contains("entry(&mut self, key: K)"));
        assert!(!text.contains("get<Q>"));
    }

    #[test]
    fn lookup_reads_only_the_selected_method_from_an_installed_root() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let module = root.join("std/collections");
        fs::create_dir_all(&module).unwrap();
        fs::write(
            module.join("struct.HashMap.html"),
            r#"<main><div class="docblock">Map summary</div><section id="method.entry"><h4 class="code-header">pub fn entry(&amp;mut self, key: K)</h4><div class="docblock">Takes ownership of the key.</div><details class="toggle method-toggle"><section id="method.get"><h4 class="code-header">pub fn get&lt;Q&gt;(&amp;self, key: &amp;Q)</h4><div class="docblock">Borrowed lookup.</div>"#,
        )
        .unwrap();
        let result = lookup_in_root("std::collections::HashMap::entry", &root, 600).unwrap();
        assert_eq!(
            result["source"],
            "std/collections/struct.HashMap.html#method.entry"
        );
        assert!(result["excerpt"].as_str().unwrap().contains("key: K"));
        assert!(
            !result["excerpt"]
                .as_str()
                .unwrap()
                .contains("Borrowed lookup")
        );
    }

    #[test]
    fn documentation_symlink_cannot_escape_root() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("docs");
        let outside = temp.path().join("outside.html");
        fs::create_dir_all(root.join("std/collections")).unwrap();
        fs::write(&outside, "private outside data").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("std/collections/struct.HashMap.html"))
            .unwrap();
        let root = root.canonicalize().unwrap();
        let error = lookup_in_root("std::collections::HashMap", &root, 600).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn missing_item_and_method_section_report_not_found() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let item = "std::collections::HashMap::entry";
        assert_eq!(
            lookup_in_root(item, &root, 120).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );

        let module = root.join("std/collections");
        fs::create_dir_all(&module).unwrap();
        fs::write(
            module.join("struct.HashMap.html"),
            "<main><div class=\"docblock\">Map</div></main>",
        )
        .unwrap();
        assert_eq!(
            lookup_in_root(item, &root, 120).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }

    #[test]
    #[ignore = "requires installed rustup documentation"]
    fn installed_hashmap_methods_have_the_expected_key_contracts() {
        let temp = tempfile::tempdir().unwrap();
        let items = [
            "std::collections::HashMap::entry".to_owned(),
            "std::collections::HashMap::get".to_owned(),
            "std::collections::HashMap::get_mut".to_owned(),
        ];
        let result = lookup(&items, temp.path()).unwrap();
        assert_eq!(result["results"][0]["ok"], true);
        assert_eq!(result["results"][1]["ok"], true);
        assert_eq!(result["results"][2]["ok"], true);
        assert!(
            result["results"][0]["excerpt"]
                .as_str()
                .unwrap()
                .contains("key: K")
        );
        assert!(
            result["results"][1]["excerpt"]
                .as_str()
                .unwrap()
                .contains("Borrow<Q>")
        );
        assert!(
            result["results"][2]["excerpt"]
                .as_str()
                .unwrap()
                .contains("Borrow<Q>")
        );
    }
}
