//! Redaction before anything reaches disk.
//!
//! Paths, recording and project names, usernames and token-like strings become stable
//! placeholders. Redaction runs before writing logs, breadcrumbs and crash records.
use std::sync::Mutex;

const PLACEHOLDERS: [&str; 5] = ["<user>", "<project>", "<recording>", "<path>", "<token>"];

const AUDIO_EXTENSIONS: &[&str] = &[
    ".wav", ".mp3", ".flac", ".m4a", ".aac", ".aif", ".aiff", ".ogg", ".opus", ".wma", ".caf",
    ".m4b", ".w64", ".mp4", ".mov",
];
const PROJECT_EXTENSION: &str = ".cleanslate";

/// Extensions that end a path when unquoted prose follows it. Includes `.rs` for backtrace paths.
const STOP_EXTENSIONS: &[&str] = &[
    ".wav",
    ".mp3",
    ".flac",
    ".m4a",
    ".aac",
    ".aif",
    ".aiff",
    ".ogg",
    ".opus",
    ".wma",
    ".caf",
    ".m4b",
    ".w64",
    ".mp4",
    ".mov",
    ".cleanslate",
    ".txt",
    ".json",
    ".log",
    ".csv",
    ".pdf",
    ".png",
    ".jpg",
    ".jpeg",
    ".zip",
    ".md",
    ".doc",
    ".docx",
    ".xlsx",
    ".xml",
    ".yaml",
    ".yml",
    ".toml",
    ".rs",
];

const SECRET_PREFIXES: &[&str] = &[
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "sk-",
    "sk_live_",
    "sk_test_",
    "rk_live_",
    "AKIA",
    "ASIA",
    "AIza",
];

const SECRET_KEYS: &[&str] = &[
    "token",
    "access_token",
    "refresh_token",
    "id_token",
    "api_key",
    "apikey",
    "api-key",
    "secret",
    "client_secret",
    "password",
    "passwd",
    "pwd",
    "authorization",
    "auth",
    "cookie",
    "session",
    "private_key",
];

/// Which private name a caller knows about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameKind {
    Project,
    Recording,
}

struct PrivateName {
    kind: NameKind,
    text: String,
}

#[derive(Default)]
struct Learned {
    users: Vec<String>,
    names: Vec<PrivateName>,
}

pub(crate) struct Redactor {
    home: Option<String>,
    username: Option<String>,
    learned: Mutex<Learned>,
}

impl Redactor {
    pub(crate) fn from_environment() -> Self {
        let username = ["USERNAME", "USER", "LOGNAME"]
            .iter()
            .find_map(|key| std::env::var(key).ok())
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let home = ["USERPROFILE", "HOME"]
            .iter()
            .find_map(|key| std::env::var(key).ok())
            .map(|value| value.trim().trim_end_matches(['\\', '/']).to_owned())
            .filter(|value| !value.is_empty());
        Self {
            home,
            username,
            learned: Mutex::new(Learned::default()),
        }
    }

    pub(crate) fn add_name(&self, kind: NameKind, name: &str) {
        let name = name.trim().trim_matches(['"', '\'']);
        if name.chars().count() < 3 || PLACEHOLDERS.contains(&name) {
            return;
        }
        let mut learned = self
            .learned
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut candidates = vec![name.to_owned()];
        if let Some((stem, _)) = name.rsplit_once('.')
            && stem.chars().count() >= 3
        {
            candidates.push(stem.to_owned());
        }
        for text in candidates {
            if !learned
                .names
                .iter()
                .any(|existing| existing.text.eq_ignore_ascii_case(&text))
            {
                learned.names.push(PrivateName { kind, text });
            }
        }
    }

    fn learn_user(&self, user: &str) {
        let user = user.trim();
        if user.len() < 2 || PLACEHOLDERS.contains(&user) {
            return;
        }
        let mut learned = self
            .learned
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !learned
            .users
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(user))
        {
            learned.users.push(user.to_owned());
        }
    }

    pub(crate) fn redact(&self, input: &str) -> String {
        if input.is_empty() {
            return String::new();
        }
        let path_pass = self.redact_paths(input);
        let users = self.usernames();
        let name_pass = self.redact_users(&path_pass, &users);
        let names = self.names();
        let named = self.redact_names(&name_pass, &names);
        redact_tokens(&named)
    }

    fn usernames(&self) -> Vec<String> {
        let mut users = Vec::new();
        if let Some(username) = &self.username {
            users.push(username.clone());
        }
        if let Some(home) = &self.home
            && let Some(owner) = extract_owner(home)
        {
            users.push(owner);
        }
        {
            let learned = self
                .learned
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            users.extend(learned.users.iter().cloned());
        }
        users.sort_by_key(|user| std::cmp::Reverse(user.len()));
        users.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        users
    }

    fn names(&self) -> Vec<PrivateName> {
        let learned = self
            .learned
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut names: Vec<PrivateName> = learned
            .names
            .iter()
            .map(|name| PrivateName {
                kind: name.kind,
                text: name.text.clone(),
            })
            .collect();
        drop(learned);
        names.sort_by_key(|name| std::cmp::Reverse(name.text.len()));
        names
    }

    fn redact_paths(&self, input: &str) -> String {
        let home = self.home.as_deref();
        let mut out = String::with_capacity(input.len());
        let mut index = 0;
        while index < input.len() {
            if let Some((end, placeholder, owner)) = path_at(input, index, home) {
                if let Some(owner) = owner {
                    self.learn_user(&owner);
                }
                out.push_str(placeholder);
                index = end;
                continue;
            }
            let ch = input[index..]
                .chars()
                .next()
                .expect("index is a char boundary");
            out.push(ch);
            index += ch.len_utf8();
        }
        out
    }

    fn redact_users(&self, input: &str, users: &[String]) -> String {
        if users.is_empty() {
            return input.to_owned();
        }
        let mut out = String::with_capacity(input.len());
        let mut index = 0;
        while index < input.len() {
            if let Some(end) = placeholder_end(input, index) {
                out.push_str(&input[index..end]);
                index = end;
                continue;
            }
            let prev = input[..index].chars().next_back();
            if prev.is_none_or(|c| !is_word_char(c))
                && let Some(end) = users.iter().find_map(|user| {
                    starts_ignore_ascii_case(&input[index..], user)
                        .then(|| index + user.len())
                        .filter(|end| {
                            input[*end..]
                                .chars()
                                .next()
                                .is_none_or(|c| !is_word_char(c))
                        })
                })
            {
                out.push_str("<user>");
                index = end;
                continue;
            }
            let ch = input[index..]
                .chars()
                .next()
                .expect("index is a char boundary");
            out.push(ch);
            index += ch.len_utf8();
        }
        out
    }

    fn redact_names(&self, input: &str, names: &[PrivateName]) -> String {
        if names.is_empty() {
            return input.to_owned();
        }
        let mut out = String::with_capacity(input.len());
        let mut index = 0;
        while index < input.len() {
            if let Some(end) = placeholder_end(input, index) {
                out.push_str(&input[index..end]);
                index = end;
                continue;
            }
            let prev = input[..index].chars().next_back();
            if prev.is_none_or(|c| !is_word_char(c) && c != ':')
                && let Some(name) = names.iter().find(|name| {
                    starts_ignore_ascii_case(&input[index..], &name.text)
                        && input[index + name.text.len()..]
                            .chars()
                            .next()
                            .is_none_or(|c| !is_word_char(c) && c != ':')
                })
            {
                out.push_str(match name.kind {
                    NameKind::Project => "<project>",
                    NameKind::Recording => "<recording>",
                });
                index += name.text.len();
                continue;
            }
            let ch = input[index..]
                .chars()
                .next()
                .expect("index is a char boundary");
            out.push(ch);
            index += ch.len_utf8();
        }
        out
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn placeholder_end(input: &str, index: usize) -> Option<usize> {
    PLACEHOLDERS
        .iter()
        .find(|placeholder| input[index..].starts_with(**placeholder))
        .map(|placeholder| index + placeholder.len())
}

fn starts_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    haystack
        .get(..needle.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(needle))
}

fn normalize_slashes(path: &str) -> String {
    path.replace('\\', "/")
}

fn path_at(
    input: &str,
    index: usize,
    home: Option<&str>,
) -> Option<(usize, &'static str, Option<String>)> {
    let rest = &input[index..];
    let first = rest.chars().next()?;
    if first == '<' {
        return None;
    }
    let prev = input[..index].chars().next_back();
    let boundary = prev.is_none_or(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '\'' | '"' | '`' | '(' | '[' | '{' | '=' | ',' | ';' | ':'
            )
    });
    if !boundary {
        return None;
    }

    let bytes = rest.as_bytes();
    let drive_start = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    let unc_start = rest.starts_with(r"\\") || (rest.starts_with("//") && rest.len() > 2);
    let tilde_start = rest.starts_with("~/") || rest.starts_with(r"~\");
    let unix_start = first == '/'
        && !rest.starts_with("//")
        && rest.len() > 1
        && rest[1..].chars().next().is_some_and(|c| !c.is_whitespace());

    let quote = prev.filter(|c| matches!(c, '\'' | '"' | '`'));
    let quoted_end = quote.and_then(|quote| {
        let end = rest.char_indices().find_map(|(offset, ch)| {
            (ch == quote || ch == '\n' || ch == '\r').then_some(index + offset)
        })?;
        let content = input[index..end].trim();
        if content.contains('\\') || content.contains('/') || has_stop_extension(content) {
            Some(end)
        } else {
            None
        }
    });

    let immediate = immediate_token(rest);
    let allow_spaces = drive_start || unc_start || tilde_start || unix_start;
    let relative_start = immediate.starts_with("./")
        || immediate.starts_with(r".\")
        || immediate.starts_with("../")
        || immediate.starts_with(r"..\")
        || immediate.contains('\\')
        || immediate.contains('/')
        || has_stop_extension(immediate);
    if quoted_end.is_none()
        && !(drive_start || unc_start || tilde_start || unix_start || relative_start)
    {
        return None;
    }

    let end = if let Some(end) = quoted_end {
        end
    } else if allow_spaces {
        span_end(input, index, true)
    } else {
        /// A relative path stops at the first space; quoting handles names with spaces.
        fn immediate_end(input: &str, index: usize) -> usize {
            let mut end = input.len();
            for (offset, ch) in input[index..].char_indices() {
                if ch.is_whitespace() || stop_at(input, index + offset) {
                    end = index + offset;
                    break;
                }
            }
            let raw = &input[index..end];
            if let Some(offset) = find_stop_extension(raw) {
                index + offset
            } else {
                end
            }
        }
        immediate_end(input, index)
    };
    let end = end.max(index + first.len_utf8());
    let raw = input[index..end].trim_end_matches(['.', ',', ';', ':', ' ']);
    let end = index + raw.len();
    if raw.is_empty() {
        return None;
    }

    let owner = extract_owner(raw);
    let trimmed = raw.trim_end_matches(['.', ',', ';', ':']);
    let lower = trimmed.to_ascii_lowercase();
    let placeholder = if AUDIO_EXTENSIONS.iter().any(|ext| lower.ends_with(ext)) {
        "<recording>"
    } else if lower.ends_with(PROJECT_EXTENSION) {
        "<project>"
    } else if is_app_source_path(trimmed) {
        return None;
    } else if is_user_directory(trimmed, home) {
        "<user>"
    } else {
        "<path>"
    };
    Some((end, placeholder, owner))
}

fn span_end(input: &str, start: usize, allow_spaces: bool) -> usize {
    let mut end = input.len();
    let mut index = start;
    while index < input.len() {
        if index - start > 1024 {
            end = index;
            break;
        }
        let ch = input[index..]
            .chars()
            .next()
            .expect("index is a char boundary");
        if stop_at(input, index) || (!allow_spaces && ch.is_whitespace()) {
            end = index;
            break;
        }
        if ch == '.'
            && let Some(length) = stop_extension_at(&input[index..])
        {
            let after = index + length;
            if boundary_after_extension(input, after) {
                end = after;
                break;
            }
        }
        index += ch.len_utf8();
    }
    end
}

fn is_stop_char(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r'
            | '\t'
            | '"'
            | '\''
            | '`'
            | '<'
            | '>'
            | '|'
            | '('
            | ')'
            | '['
            | ']'
            | '{'
            | '}'
            | ','
            | ';'
    )
}

fn immediate_token(rest: &str) -> &str {
    let end = rest
        .char_indices()
        .find_map(|(offset, ch)| (ch.is_whitespace() || stop_at(rest, offset)).then_some(offset))
        .unwrap_or(rest.len());
    &rest[..end]
}

/// Like `is_stop_char`, except an apostrophe inside a word belongs to the path.
fn stop_at(input: &str, index: usize) -> bool {
    let ch = input[index..].chars().next().unwrap_or(' ');
    if ch != '\'' {
        return is_stop_char(ch);
    }
    let prev = input[..index].chars().next_back();
    let next = input[index + 1..].chars().next();
    !(prev.is_some_and(is_word_char) && next.is_some_and(is_word_char))
}

fn stop_extension_at(input: &str) -> Option<usize> {
    STOP_EXTENSIONS
        .iter()
        .find_map(|extension| starts_ignore_ascii_case(input, extension).then_some(extension.len()))
}

fn boundary_after_extension(input: &str, index: usize) -> bool {
    input[index..]
        .chars()
        .next()
        .is_none_or(|c| !is_word_char(c) && c != '.')
}

fn find_stop_extension(token: &str) -> Option<usize> {
    let bytes = token.as_bytes();
    for (offset, byte) in bytes.iter().enumerate() {
        if *byte != b'.' {
            continue;
        }
        if let Some(length) = stop_extension_at(&token[offset..])
            && boundary_after_extension(token, offset + length)
        {
            return Some(offset + length);
        }
    }
    None
}

fn has_stop_extension(token: &str) -> bool {
    find_stop_extension(token).is_some()
}

fn is_app_source_path(path: &str) -> bool {
    let stripped = path
        .strip_prefix("./")
        .or_else(|| path.strip_prefix(r".\"))
        .unwrap_or(path);
    let normalized = normalize_slashes(stripped);
    if normalized.split('/').any(|part| part == "..") {
        return false;
    }
    normalized.starts_with("src/")
        || normalized.starts_with("tests/")
        || normalized.starts_with("crates/")
}

fn extract_owner(path: &str) -> Option<String> {
    let parts: Vec<&str> = path
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .collect();
    for pair in parts.windows(2) {
        if pair[0].eq_ignore_ascii_case("users")
            && !pair[1].eq_ignore_ascii_case("public")
            && pair[1].chars().count() >= 2
        {
            return Some(pair[1].to_owned());
        }
        if pair[0].eq_ignore_ascii_case("home") && pair[1].chars().count() >= 2 {
            return Some(pair[1].to_owned());
        }
    }
    None
}

fn is_user_directory(path: &str, home: Option<&str>) -> bool {
    let trimmed = path.trim_end_matches(['\\', '/']);
    if let Some(home) = home
        && normalize_slashes(trimmed).eq_ignore_ascii_case(&normalize_slashes(home))
    {
        return true;
    }
    let parts: Vec<&str> = trimmed
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .collect();
    match parts.as_slice() {
        [drive, users, owner] => {
            drive.len() == 2
                && drive.ends_with(':')
                && users.eq_ignore_ascii_case("users")
                && !owner.is_empty()
        }
        [users, owner] => {
            (users.eq_ignore_ascii_case("home") || users.eq_ignore_ascii_case("users"))
                && !owner.is_empty()
        }
        _ => false,
    }
}

fn redact_tokens(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        if let Some(end) = placeholder_end(input, index) {
            out.push_str(&input[index..end]);
            index = end;
            continue;
        }
        if let Some((end, replacement)) = token_assignment(input, index) {
            out.push_str(&replacement);
            index = end;
            continue;
        }
        let ch = input[index..]
            .chars()
            .next()
            .expect("index is a char boundary");
        if is_token_char(ch) {
            let mut end = index + ch.len_utf8();
            while end < input.len() {
                let next = input[end..]
                    .chars()
                    .next()
                    .expect("index is a char boundary");
                if !is_token_char(next) {
                    break;
                }
                end += next.len_utf8();
            }
            let word = &input[index..end];
            if looks_like_secret(word) {
                out.push_str("<token>");
            } else {
                out.push_str(word);
            }
            index = end;
            continue;
        }
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn token_assignment(input: &str, index: usize) -> Option<(usize, String)> {
    let prev = input[..index].chars().next_back();
    if prev.is_some_and(is_word_char) {
        return None;
    }
    for key in SECRET_KEYS {
        if !starts_ignore_ascii_case(&input[index..], key) {
            continue;
        }
        let cursor = index + key.len();
        let after_key = input[cursor..].chars().next();
        if after_key.is_some_and(is_word_char) {
            continue;
        }
        let mut separator = cursor;
        while let Some(ch) = input[separator..].chars().next()
            && ch == ' '
        {
            separator += ch.len_utf8();
        }
        let ch = input[separator..].chars().next()?;
        if !matches!(ch, '=' | ':') {
            if matches!(*key, "authorization" | "cookie") && ch.is_whitespace() {
                // `Authorization Bearer token` without a colon.
            } else {
                continue;
            }
        } else {
            separator += ch.len_utf8();
        }
        while let Some(ch) = input[separator..].chars().next()
            && ch == ' '
        {
            separator += ch.len_utf8();
        }
        let replacement = format!("{}<token>", &input[index..separator]);
        let mut value_end = separator;
        if let Some(c) = input[value_end..].chars().next()
            && matches!(c, '"' | '\'')
        {
            let quote = c;
            value_end += c.len_utf8();
            while value_end < input.len() {
                let next = input[value_end..].chars().next().expect("char boundary");
                if next == quote || next == '\n' || next == '\r' {
                    if next == quote {
                        value_end += next.len_utf8();
                    }
                    break;
                }
                value_end += next.len_utf8();
            }
            return Some((value_end, replacement));
        }
        // `Bearer`, `Basic` and similar schemes carry the token in the next word.
        let mut scheme_end = value_end;
        while let Some(c) = input[scheme_end..].chars().next()
            && is_token_char(c)
        {
            scheme_end += c.len_utf8();
        }
        let scheme = &input[value_end..scheme_end];
        if scheme.eq_ignore_ascii_case("bearer") || scheme.eq_ignore_ascii_case("basic") {
            let mut next = scheme_end;
            while let Some(c) = input[next..].chars().next()
                && c == ' '
            {
                next += c.len_utf8();
            }
            value_end = next;
        }
        let mut end = value_end;
        while end < input.len() {
            let next = input[end..].chars().next().expect("char boundary");
            if next.is_whitespace() || matches!(next, ',' | ';' | ')' | ']' | '}' | '"' | '\'') {
                break;
            }
            end += next.len_utf8();
        }
        if end == value_end {
            // Nothing to redact (for example `token: <token>` already redacted).
            continue;
        }
        if PLACEHOLDERS
            .iter()
            .any(|placeholder| input[value_end..end].starts_with(placeholder))
        {
            // Keep an existing placeholder instead of nesting another one.
            return Some((end, input[index..end].to_owned()));
        }
        return Some((end, replacement));
    }
    None
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '/' | '=' | '.')
}

fn looks_like_secret(word: &str) -> bool {
    if SECRET_PREFIXES
        .iter()
        .any(|prefix| word.starts_with(prefix))
    {
        return true;
    }
    if word.starts_with("eyJ") && word.split('.').count() >= 3 && word.len() >= 20 {
        return true;
    }
    if word.len() < 32
        || word.starts_with("_R")
        || word.starts_with("_ZN")
        || word.starts_with("0x")
        || word.starts_with("0X")
    {
        return false;
    }
    let has_digit = word.bytes().any(|byte| byte.is_ascii_digit());
    let has_letter = word.bytes().any(|byte| byte.is_ascii_alphabetic());
    has_digit && has_letter
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redactor() -> Redactor {
        Redactor::from_environment()
    }

    #[test]
    fn paths_and_usernames_become_placeholders() {
        let redactor = redactor();
        let text = concat!(
            "Could not open 'C:\\Users\\AliceW\\Music\\The Secret Show\\episode 42.wav' ",
            "or /home/alicew/recordings/other show/part 2.flac ",
            "or C:\\Users\\AliceW\\Documents\\Private\\plan.cleanslate ",
            "or C:\\Users\\AliceW\\Documents\\notes.txt ",
            "for AliceW"
        );
        let redacted = redactor.redact(text);
        for private in [
            "AliceW",
            "alicew",
            "Secret Show",
            "episode 42",
            "other show",
            "part 2",
            "Private",
            "plan",
            "notes.txt",
        ] {
            assert!(!redacted.contains(private), "{private} leaked: {redacted}");
        }
        assert!(redacted.contains("<recording>"), "{redacted}");
        assert!(redacted.contains("<project>"), "{redacted}");
        assert!(redacted.contains("<path>"), "{redacted}");
        assert!(redacted.contains("<user>"), "{redacted}");
    }

    #[test]
    fn tokens_and_assignments_are_redacted_without_touching_symbols() {
        let redactor = redactor();
        let token = "ghp_1234567890abcdefghijklmnopqrstuvwxyz";
        let text = format!(
            "Authorization: Bearer abcdef1234567890 token={token} password: hunter2 \
             rust_app::support::tests::panic_site 0123456789abcdef0123456789abcdef"
        );
        let redacted = redactor.redact(&text);
        for private in [
            token,
            "abcdef1234567890",
            "hunter2",
            "0123456789abcdef0123456789abcdef",
        ] {
            assert!(!redacted.contains(private), "{private} leaked: {redacted}");
        }
        assert!(redacted.contains("<token>"), "{redacted}");
        assert!(
            redacted.contains("rust_app::support::tests::panic_site"),
            "{redacted}"
        );
    }

    #[test]
    fn registered_names_are_redacted_case_insensitively() {
        let redactor = redactor();
        redactor.add_name(NameKind::Recording, "The Secret Show");
        redactor.add_name(NameKind::Project, "Client Interview.cleanslate");
        let redacted = redactor.redact("Failed to analyze the secret show in Client Interview");
        assert!(!redacted.contains("secret show"), "{redacted}");
        assert!(!redacted.contains("Client Interview"), "{redacted}");
        assert!(redacted.contains("<recording>"), "{redacted}");
        assert!(redacted.contains("<project>"), "{redacted}");
    }

    #[test]
    fn registered_names_match_whole_words_and_ignore_short_stems() {
        let redactor = redactor();
        redactor.add_name(NameKind::Recording, "mix.wav");
        redactor.add_name(NameKind::Recording, "in.wav");
        let text = "finished rust_app::audio::mix and cleanslate_engine 2.0.0";
        let redacted = redactor.redact(text);
        assert_eq!(redacted, text);
    }

    #[test]
    fn apostrophes_inside_names_stay_in_the_path() {
        let redactor = redactor();
        let text = "opened C:\\Users\\O'Brien\\Music\\episode.wav and C:\\Shows\\O'Brien today";
        let redacted = redactor.redact(text);
        assert!(!redacted.contains("Brien"), "{redacted}");
        assert!(!redacted.contains("O'Brien"), "{redacted}");
        assert!(redacted.contains("<recording>"), "{redacted}");
        assert!(redacted.contains("<path>"), "{redacted}");
    }
}
