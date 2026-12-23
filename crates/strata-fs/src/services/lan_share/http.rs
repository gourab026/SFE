// SPDX-License-Identifier: MIT

//! The little HTTP the share speaks: GET and HEAD for one secret page and the
//! files listed on it, and nothing else.

use std::{io::Read, net::TcpStream, time::Instant};

/// A request head larger than this is refused.
pub(super) const MAX_HEAD: usize = 8 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Method {
    Get,
    Head,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Request {
    Valid {
        method: Method,
        target: String,
    },
    /// Any method other than GET and HEAD.
    Unsupported,
    Malformed,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Route {
    Index,
    File(usize),
    NotFound,
}

/// Reads up to the blank line ending the request head, within [`MAX_HEAD`] and
/// before `deadline`, however slowly the bytes arrive.
pub(super) fn read_head(stream: &mut TcpStream, deadline: Instant) -> Option<Vec<u8>> {
    let mut head = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        let left = deadline.saturating_duration_since(Instant::now());
        // A zero timeout is refused, which ends the request too.
        stream.set_read_timeout(Some(left)).ok()?;
        let read = stream.read(&mut chunk).ok().filter(|read| *read > 0)?;
        head.extend_from_slice(&chunk[..read]);
        if head.len() > MAX_HEAD {
            return None;
        }
    }
    Some(head)
}

pub(super) fn parse(head: &[u8]) -> Request {
    let Some(line) = head
        .split(|byte| *byte == b'\n')
        .next()
        .and_then(|line| std::str::from_utf8(line).ok())
    else {
        return Request::Malformed;
    };
    let mut parts = line.trim_end_matches('\r').split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Request::Malformed;
    };
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') {
        return Request::Malformed;
    }
    let method = match method {
        "GET" => Method::Get,
        "HEAD" => Method::Head,
        _ => return Request::Unsupported,
    };
    Request::Valid {
        method,
        target: target.to_owned(),
    }
}

/// `/<token>/` is the page; `/<token>/<n>` is the n-th file. Anything else,
/// including a wrong token, is not found.
pub(super) fn route(target: &str, token: &str, files: usize) -> Route {
    let rest = target.strip_prefix('/').unwrap_or_default();
    let (secret, item) = rest.split_once('/').unwrap_or((rest, ""));
    if !same_secret(secret.as_bytes(), token.as_bytes()) {
        return Route::NotFound;
    }
    if item.is_empty() {
        return Route::Index;
    }
    if !item.bytes().all(|byte| byte.is_ascii_digit()) || item.len() > 6 {
        return Route::NotFound;
    }
    match item.parse::<usize>() {
        Ok(index) if index < files => Route::File(index),
        _ => Route::NotFound,
    }
}

/// Compares in time that does not depend on where the inputs differ.
pub(super) fn same_secret(given: &[u8], expected: &[u8]) -> bool {
    if given.len() != expected.len() {
        return false;
    }
    given
        .iter()
        .zip(expected)
        .fold(0u8, |difference, (a, b)| difference | (a ^ b))
        == 0
}

/// A status line and headers that keep browsers from caching, sniffing or
/// passing the secret address on.
pub(super) fn response_head(
    status: &str,
    content_type: &str,
    length: u64,
    extra: &[String],
) -> String {
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {length}\r\n\
         X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\nConnection: close\r\n"
    );
    for header in extra {
        head.push_str(header);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    head
}

/// Saves under the file's own name, without letting the name add headers.
pub(super) fn disposition(name: &str) -> String {
    let fallback: String = name
        .chars()
        .map(|character| {
            if (character.is_ascii_graphic() && !matches!(character, '"' | '\\' | ';' | '%'))
                || character == ' '
            {
                character
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = name
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect();
    format!("Content-Disposition: attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

pub(super) fn escape_html(text: &str) -> String {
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

/// The page the phone opens: one download link per file, no scripts.
pub(super) fn index_page(token: &str, files: &[(String, u64)]) -> String {
    let rows: String = files
        .iter()
        .enumerate()
        .map(|(index, (name, size))| {
            format!(
                "<li><a href=\"/{token}/{index}\" download>{}</a><span>{}</span></li>",
                escape_html(name),
                human_size(*size)
            )
        })
        .collect();
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>Files from SFE</title><style>\
         body{{font:16px system-ui,sans-serif;margin:24px;background:#111;color:#eee}}\
         ul{{list-style:none;padding:0}}li{{display:flex;justify-content:space-between;\
         gap:12px;padding:14px;margin:8px 0;border:1px solid #444;border-radius:10px}}\
         a{{color:#8fd;word-break:break-all}}span{{color:#aaa;white-space:nowrap}}\
         </style></head><body><h1>Files from SFE</h1><ul>{rows}</ul></body></html>"
    )
}

/// The page allows its own inline style and nothing else.
pub(super) const PAGE_POLICY: &str = "Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; form-action 'none'; frame-ancestors 'none'";

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
