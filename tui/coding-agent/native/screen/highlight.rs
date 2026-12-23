//! Colors for code in a reply. This reads tokens, not grammar: an unknown
//! language keeps its text and gets strings, numbers and comments. A block
//! without a language is often prose or program output and stays plain.
use super::Ink::{self, *};

#[derive(Clone, Copy, PartialEq)]
enum Family {
    Rust,
    Spec,
    Go,
    Script,
    Python,
    Shell,
    Sql,
    Data,
    Config,
    Markup,
    Other,
}
use Family::*;

fn family(language: &str) -> Family {
    match language.to_ascii_lowercase().as_str() {
        "rust" | "rs" => Rust,
        "spec" => Spec,
        "go" | "golang" => Go,
        "js" | "javascript" | "jsx" | "ts" | "typescript" | "tsx" | "vue" => Script,
        "py" | "python" | "rb" | "ruby" => Python,
        "sh" | "bash" | "zsh" | "fish" | "shell" | "console" | "dockerfile" => Shell,
        "sql" | "lua" => Sql,
        "json" | "jsonc" | "json5" => Data,
        "yaml" | "yml" | "toml" | "ini" | "hcl" | "terraform" => Config,
        "html" | "xml" | "svg" => Markup,
        _ => Other,
    }
}

fn keyword(family: Family, word: &str) -> bool {
    let common = matches!(
        word,
        "break"
            | "const"
            | "continue"
            | "else"
            | "enum"
            | "for"
            | "if"
            | "import"
            | "in"
            | "return"
            | "struct"
            | "type"
            | "while"
    );
    match family {
        Rust => {
            common
                || matches!(
                    word,
                    "as" | "async"
                        | "await"
                        | "crate"
                        | "dyn"
                        | "fn"
                        | "impl"
                        | "let"
                        | "loop"
                        | "match"
                        | "mod"
                        | "move"
                        | "mut"
                        | "pub"
                        | "ref"
                        | "self"
                        | "Self"
                        | "static"
                        | "super"
                        | "trait"
                        | "unsafe"
                        | "use"
                        | "where"
                )
        }
        Spec => {
            common
                || matches!(
                    word,
                    "else"
                        | "expect"
                        | "extend"
                        | "fn"
                        | "invariant"
                        | "let"
                        | "operation"
                        | "package"
                        | "query"
                        | "refused"
                        | "require"
                        | "scenario"
                        | "state"
                        | "step"
                        | "system"
                        | "systems"
                        | "update"
                        | "use"
                )
        }
        Go => {
            common
                || matches!(
                    word,
                    "case"
                        | "chan"
                        | "default"
                        | "defer"
                        | "func"
                        | "go"
                        | "interface"
                        | "map"
                        | "package"
                        | "range"
                        | "select"
                        | "switch"
                        | "var"
                )
        }
        Python => {
            common
                || matches!(
                    word,
                    "and"
                        | "as"
                        | "async"
                        | "await"
                        | "class"
                        | "def"
                        | "del"
                        | "elif"
                        | "end"
                        | "except"
                        | "finally"
                        | "from"
                        | "is"
                        | "lambda"
                        | "not"
                        | "or"
                        | "pass"
                        | "raise"
                        | "self"
                        | "try"
                        | "with"
                        | "yield"
                )
        }
        Shell => matches!(
            word,
            "case"
                | "do"
                | "done"
                | "elif"
                | "else"
                | "esac"
                | "export"
                | "fi"
                | "for"
                | "function"
                | "if"
                | "in"
                | "local"
                | "return"
                | "then"
                | "until"
                | "while"
        ),
        Sql => matches!(
            word.to_ascii_lowercase().as_str(),
            "and"
                | "as"
                | "asc"
                | "by"
                | "create"
                | "delete"
                | "desc"
                | "distinct"
                | "end"
                | "from"
                | "function"
                | "group"
                | "having"
                | "if"
                | "in"
                | "index"
                | "inner"
                | "insert"
                | "into"
                | "is"
                | "join"
                | "left"
                | "limit"
                | "local"
                | "not"
                | "on"
                | "or"
                | "order"
                | "return"
                | "select"
                | "set"
                | "table"
                | "then"
                | "update"
                | "values"
                | "where"
                | "with"
        ),
        Data | Config | Markup => false,
        Script | Other => {
            common
                || matches!(
                    word,
                    "as" | "async"
                        | "await"
                        | "case"
                        | "catch"
                        | "class"
                        | "def"
                        | "default"
                        | "export"
                        | "extends"
                        | "finally"
                        | "fn"
                        | "from"
                        | "func"
                        | "function"
                        | "impl"
                        | "interface"
                        | "let"
                        | "match"
                        | "mut"
                        | "new"
                        | "package"
                        | "private"
                        | "pub"
                        | "public"
                        | "static"
                        | "switch"
                        | "this"
                        | "throw"
                        | "try"
                        | "typeof"
                        | "use"
                        | "var"
                        | "void"
                )
        }
    }
}

/// The start of a comment that runs to the end of the line.
fn remark(family: Family, rest: &str) -> bool {
    match family {
        Python | Shell | Config => rest.starts_with('#'),
        Sql => rest.starts_with("--"),
        Markup => false,
        Other => rest.starts_with("//") || rest.starts_with("# "),
        _ => rest.starts_with("//"),
    }
}

/// A delimiter that can stay open across lines, with its end.
fn opens(family: Family, rest: &str) -> Option<(&'static str, &'static str, Ink)> {
    let pairs: &[(&str, &str, Ink)] = match family {
        Python => &[("\"\"\"", "\"\"\"", Literal), ("'''", "'''", Literal)],
        Markup => &[("<!--", "-->", Quiet)],
        Script => &[("/*", "*/", Quiet), ("`", "`", Literal)],
        Shell | Config | Data => &[],
        _ => &[("/*", "*/", Quiet)],
    };
    pairs.iter().find(|p| rest.starts_with(p.0)).copied()
}

fn quoted(rest: &str, mark: char) -> usize {
    let mut escaped = false;
    for (at, ch) in rest.char_indices().skip(1) {
        if ch == mark && !escaped {
            return at + ch.len_utf8();
        }
        escaped = ch == '\\' && !escaped;
    }
    rest.len()
}

/// The spans of each line. Their text joins back to the source line.
pub(super) fn lines<'a>(code: &'a str, language: &str) -> Vec<Vec<(&'a str, Ink)>> {
    if matches!(language, "diff" | "patch") {
        return code
            .split('\n')
            .map(|row| vec![(row, change(row))])
            .collect();
    }
    if matches!(
        language,
        "" | "text" | "txt" | "plain" | "plaintext" | "output" | "log" | "md" | "markdown"
    ) {
        return code.split('\n').map(|row| vec![(row, Body)]).collect();
    }
    let family = family(language);
    let mut open = None;
    code.split('\n')
        .map(|row| spans(row, family, &mut open))
        .collect()
}

/// The size of the numbers before an item: its lines, its offset, its limit.
fn numbers(row: &str) -> Option<usize> {
    let mut rest = row;
    for n in 0..5 {
        let (word, more) = rest.trim_start_matches(' ').split_once(' ')?;
        let digits = !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit());
        if !(digits || n == 1 && word == "to") {
            return None;
        }
        rest = more;
    }
    Some(row.len() - rest.len())
}

/// The rows of an outline, or None when `call` is the row of another call. The
/// numbers stay quiet and an item has the colors of its file.
pub(super) fn outline<'a>(call: &str, text: &'a str) -> Option<Vec<Vec<(&'a str, Ink)>>> {
    let (head, _) = call.rsplit_once("  ✓  ")?;
    let path = head.strip_prefix("outline  ")?;
    let language = path.rsplit_once('.').map_or("", |(_, end)| end);
    let rows = text.split('\n').map(|row| {
        let Some(size) = numbers(row) else {
            return vec![(row, Muted)];
        };
        let item = lines(&row[size..], language).into_iter().flatten();
        std::iter::once((&row[..size], Quiet)).chain(item).collect()
    });
    Some(rows.collect())
}

fn change(row: &str) -> Ink {
    match row.as_bytes().first() {
        Some(b'+') => Literal,
        Some(b'-') => Error,
        Some(b'@') => Muted,
        _ => Body,
    }
}

fn spans<'a>(
    row: &'a str,
    family: Family,
    open: &mut Option<(&'static str, Ink)>,
) -> Vec<(&'a str, Ink)> {
    let mut out: Vec<(&str, Ink)> = Vec::new();
    let mut rest = row;
    let mut first = true;
    while let Some(c) = rest.chars().next() {
        let (size, ink) = if let Some((end, ink)) = *open {
            match rest.find(end) {
                Some(at) => {
                    *open = None;
                    (at + end.len(), ink)
                }
                None => (rest.len(), ink),
            }
        } else if remark(family, rest) {
            (rest.len(), Quiet)
        } else if let Some((start, end, ink)) = opens(family, rest) {
            match rest[start.len()..].find(end) {
                Some(at) => (start.len() + at + end.len(), ink),
                None => {
                    *open = Some((end, ink));
                    (rest.len(), ink)
                }
            }
        } else if c == '\'' && family == Rust && !rest[1..].chars().take(3).any(|c| c == '\'') {
            let n = rest[1..]
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .map_or(rest.len(), |n| n + 1);
            (n, Keyword)
        } else if matches!(c, '"' | '\'' | '`') {
            let n = quoted(rest, c);
            let key = family == Data && rest[n..].trim_start().starts_with(':');
            (n, if key { Muted } else { Literal })
        } else if family == Shell && c == '$' && rest.len() > 1 {
            let n = rest[1..]
                .find(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '{' | '}'))
                .map_or(rest.len(), |n| n + 1);
            (n, if n > 1 { Number } else { Quiet })
        } else if family == Shell && c == '-' && row[..row.len() - rest.len()].ends_with(' ') {
            (rest.find([' ', '=']).unwrap_or(rest.len()), Number)
        } else if c.is_alphanumeric() || c == '_' {
            let dash = matches!(family, Shell | Config);
            let n = rest
                .find(|c: char| !c.is_alphanumeric() && c != '_' && !(dash && c == '-'))
                .unwrap_or(rest.len());
            let word = &rest[..n];
            let after = rest[n..].trim_start();
            let ink = if keyword(family, word) {
                Keyword
            } else if matches!(
                word,
                "true" | "false" | "null" | "nil" | "None" | "True" | "False"
            ) || c.is_ascii_digit()
            {
                Number
            } else if rest[n..].starts_with('(')
                || (rest[n..].starts_with("!(") && family == Rust)
                || (family == Config && first && after.starts_with([':', '=']))
                || (family == Shell && first)
            {
                Muted
            } else if c.is_uppercase() && word.chars().any(char::is_lowercase) && family != Markup {
                Number
            } else {
                Body
            };
            first = false;
            (n, ink)
        } else {
            let quiet = matches!(c, '{' | '}' | '(' | ')' | '[' | ']' | ';' | ',');
            (c.len_utf8(), if quiet { Quiet } else { Body })
        };
        let (part, tail) = rest.split_at(size);
        match out.last_mut() {
            Some((last, tone)) if *tone == ink => {
                let from = row.len() - rest.len() - last.len();
                *last = &row[from..row.len() - tail.len()];
            }
            _ => out.push((part, ink)),
        }
        rest = tail;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(code: &str, language: &str, part: &str) -> Ink {
        lines(code, language)
            .into_iter()
            .flatten()
            .find(|(text, _)| text.contains(part))
            .unwrap()
            .1
    }

    #[test]
    fn every_language_keeps_its_source() {
        let code = "fn a<'a>(x: &'a str) { /* one\ntwo */ let c = 'x'; } // end\n\"\"\"open\n$HOME --flag `tick\n";
        for language in [
            "rust", "spec", "py", "sh", "sql", "json", "yaml", "html", "diff", "ts", "",
        ] {
            let joined: Vec<String> = lines(code, language)
                .iter()
                .map(|row| row.iter().map(|(text, _)| *text).collect())
                .collect();
            assert_eq!(joined.join("\n"), code, "{language}");
        }
    }

    #[test]
    fn an_outline_tells_its_line_numbers_from_its_items() {
        let text = "1 to 4   0  4  pub fn a(\n10 to 9";
        let rows = outline("outline  src/a.rs  ✓  2 items  4ms", text).unwrap();
        assert!(rows[0][0] == ("1 to 4   0  4 ", Quiet));
        assert!(rows[0].contains(&("fn", Keyword)) || rows[0].contains(&("pub", Keyword)));
        assert!(rows[1] == [("10 to 9", Muted)]);
        assert!(outline("outline  src/a.rs  failed  4ms", text).is_none());
        assert!(outline("read_file  src/a.rs  ✓  4ms", text).is_none());
    }

    #[test]
    fn comments_strings_and_keys_follow_the_language() {
        assert!(ink("let s: &'a str = f(1);", "rust", "'a") == Keyword);
        assert!(ink("/* one\ntwo */ let x", "rust", "two") == Quiet);
        assert!(ink("#include <a>", "c", "include") == Body);
        assert!(ink("# note", "yaml", "note") == Quiet);
        assert!(ink("name: agents", "yaml", "name") == Muted);
        assert!(ink("{\"name\": \"x\"}", "json", "name") == Muted);
        assert!(ink("select a from b", "sql", "select") == Keyword);
        assert!(ink("cargo build --release", "sh", "--release") == Number);
        assert!(ink("Don't use this for the README", "", "for") == Body);
    }
}
