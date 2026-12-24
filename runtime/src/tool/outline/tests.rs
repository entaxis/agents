use super::*;
use std::path::Path;

const MARKDOWN: &str = "---
title: x
# no heading
---
# Guide

Text
## Install `agents`

```sh
# a comment
~~~
```

Words
---
~~~~
```
# still code
~~~~
<!--
# hidden
-->
#tag
### Deep ###
a

Title of the end
===
    # indented code
";
const MARKDOWN_ROWS: &[&str] = &[
    "4-25 # Guide",
    "7-12   ## Install `agents`",
    "14-25   Words",
    "24-25     ### Deep ###",
    "27-29 Title of the end",
];

const SPEC: &str = r#"systems 2

package live;

use agents;

/// system Commented {
enum Target { path(String), outside }

type Name = String;

fn label(n: Int) -> String {
    if n == 1 { "fn one {" } else { "many" }
}

#[operations([observed])]
extend system Client {
    state {
        turn: Int = 0;
    }
    port incoming: offers Lookup;
    invariant state.turn >= 0 && if state.turn == 0 { true } else { false };
    event Asked { turn: Int; }
    link api: broker.orders -> orders.incoming {
        deliver broker.Order => orders.status;
    };

    scenario one-turn {
        step ask(1) expect { turn == 1; };
    }
}
instance first { system: Client; } instance second { system: Client; }
"#;
const SPEC_ROWS: &[&str] = &[
    "7-7 enum Target",
    "9-9 type Name = String",
    "11-13 fn label(n: Int) -> String",
    "16-30 extend system Client",
    "17-19   state",
    "20-20   port incoming: offers Lookup",
    "21-21   invariant state.turn >= 0 && if state.turn == 0",
    "22-22   event Asked",
    "23-25   link api: broker.orders -> orders.incoming",
    "27-29   scenario one-turn",
    "31-31 instance first",
    "31-31 instance second",
];

const PAGE: &str = r#"spec 0.1

# brand : Overlay {
package screen

use ui::{
    Argument,
}

brand : Overlay {
    name = "a # b"
}
type Order { state }
connect a.out -> b.in
"#;
const PAGE_ROWS: &[&str] = &[
    "9-11 brand : Overlay",
    "12-12 type Order",
    "13-13 connect a.out -> b.in",
];

const RUST: &str = r###"//! fn in_a_comment() {}
use std::fmt;

/* struct Gone; /* nested */ fn gone() {} */
#[derive(Debug)]
pub(crate) struct Point<T = u8> {
    x: T,
}

const RAW: &str = r#"fn raw() { " }"#;
static QUOTE: char = '"';
pub const fn one<'a>(name: &'a str) -> &'a str {
    "fn text() {"
}

mod outer {
    pub mod inner {
        impl<T: Clone> super::Shape for Point<T>
        where
            T: Send,
        {
            type Out = [u8; 4];
            async fn area(
                &self, // the { point
                scale: [u8; 2],
            ) -> Result<u8, fmt::Error> {
                fn helper() {}
                Ok(1)
            }
        }
    }
    macro_rules! shout {
        ($x:expr) => { fn hidden() {} };
    }
}

extern "C" {
    fn puts(text: *const u8) -> i32;
}

#[cfg(test)]
mod tests;
pub trait Shape { fn area(&self); }
"###;
const RUST_ROWS: &[&str] = &[
    "5-7 pub(crate) struct Point<T = u8>",
    "9-9 const RAW: &str = r#\"fn raw() { \" }\"#",
    "10-10 static QUOTE: char = '\"'",
    "11-13 pub const fn one<'a>(name: &'a str) -> &'a str",
    "15-34 mod outer",
    "16-30   pub mod inner",
    "17-29     impl<T: Clone> super::Shape for Point<T> where T: Send,",
    "21-21       type Out = [u8; 4]",
    "22-28       async fn area(&self, scale: [u8; 2]) -> Result<u8, fmt::Error>",
    "31-33   macro_rules! shout",
    "36-38 extern \"C\"",
    "37-37   fn puts(text: *const u8) -> i32",
    "41-41 mod tests",
    "42-42 pub trait Shape",
    "42-42   fn area(&self)",
];

const GO: &str = "package main

import (
\t\"fmt\"
)

// func gone() {}
type (
\tKind int
\tPoint struct {
\t\tX, Y int
\t}
)

const (
\tFirst Kind = iota // one
\tSecond
)

var raw = `
func hidden() {
`

type Store interface {
\tfmt.Stringer
\tGet(key string) (any, error)
}

func (s *Server[T]) Handle(w Writer, r *Request) (err error) {
\tfunc() { _ = '{' }()
\treturn nil
}

func loose(x interface{}) map[string]interface{} {
\treturn nil
}
";
const GO_ROWS: &[&str] = &[
    "7-12 type (",
    "8-8   type Kind int",
    "9-11   type Point struct",
    "14-17 const (",
    "15-15   const First Kind = iota",
    "16-16   const Second",
    "19-21 var raw = `",
    "23-26 type Store interface",
    "25-25   func Get(key string) (any, error)",
    "28-31 func (s *Server[T]) Handle(w Writer, r *Request) (err error)",
    "33-35 func loose(x interface{}) map[string]interface{}",
];

const SCRIPT: &str = r##"import { a } from "a";

/** function gone() {} */
export interface Props { name: string }
export type Id = string | number
const PATTERN = /["'{]/g;
export const App = ({ name }: Props) => {
  const inner = `${name} { ${[1].map(() => `}`)}`;
  return (
    <p className="x">Don't {name}</p>
  );
};

export default class Store<T> extends Base {
  static limit = 3;
  #secret(key: string) {}
  onClick = async () => {
    function local() {}
  };

  constructor(private name: string) {
    super();
  }
  @log("{")
  get size(): number { return 1 }
}
async function load<T>(
  id: Id,
): Promise<{ data: T }> {
}
namespace Shapes {
  export enum Kind { A, B }
}
const { b, c } = load();
module.exports = { App };
"##;
const SCRIPT_ROWS: &[&str] = &[
    "3-3 export interface Props",
    "4-4 export type Id = string | number",
    "5-5 const PATTERN = /[\"'{]/g",
    "6-11 export const App = ({ name }: Props) =>",
    "13-25 export default class Store<T> extends Base",
    "15-15   #secret(key: string)",
    "16-18   onClick = async () =>",
    "20-22   constructor(private name: string)",
    "24-24   get size(): number",
    "26-29 async function load<T>(id: Id): Promise<{ data: T }>",
    "30-32 namespace Shapes",
    "31-31   export enum Kind",
    "34-34 module.exports",
];

const PYTHON: &str = r#""""Module.
def gone(): pass
"""
import os

LIMIT: int = 3
names = [
    "a",
]

@cache
def one(
    a: int,
    b="def x():",
) -> dict[str, int]:
    """Doc
class Hidden:
"""
    def nested():
        pass
    return {}

class Shape(Base):
    # def comment
    size = 1

    async def area(self): return 1

    class Inner:
        def deep(self):
            pass

if True:
    def late(): ...
"#;
const PYTHON_ROWS: &[&str] = &[
    "5-5 LIMIT: int = 3",
    "6-8 names = [",
    "11-20 def one(a: int, b=\"def x():\") -> dict[str, int]",
    "22-30 class Shape(Base)",
    "26-26   async def area(self)",
    "28-30   class Inner",
    "29-30     def deep(self)",
    "33-33 def late()",
];

const TOML: &str = r#"# [gone]
name = "a"

[package]
version = "1.0" # [no]
text = """
[inside]
key = 1
"""
keywords = [
  "a",
  "b=c",
]

[[bin]]
path = 'x'
[dependencies."a.b"]
serde = { version = "1", features = ["derive"] }
"#;
const TOML_ROWS: &[&str] = &[
    "1-1 name = \"a\"",
    "3-12 [package]",
    "4-4   version = \"1.0\"",
    "5-8   text = \"\"\"",
    "9-12   keywords = [",
    "14-15 [[bin]]",
    "15-15   path = 'x'",
    "16-17 [dependencies.\"a.b\"]",
    "17-17   serde = { version = \"1\", features = [\"derive\"] }",
];

const YAML: &str = r#"# Tasks
version: "3"

vars:
  TREE: "{{.ROOT_DIR}}"
  NOTE: >-
    not: a key

    also: none
tasks:
  check:
    desc: Check everything
    cmds:
      - task: lint
        vars: {A: 1}
  test:gpu:
    desc: "Run: all"
  # fix: later
  list:
  - name: one
    run: two
"quoted key": don't
---
other: [a, b]
"#;
const YAML_ROWS: &[&str] = &[
    "1-1 version: \"3\"",
    "3-8 vars:",
    "4-4   TREE: \"{{.ROOT_DIR}}\"",
    "5-8   NOTE: >-",
    "9-20 tasks:",
    "10-14   check:",
    "15-16   test:gpu:",
    "18-20   list:",
    "21-21 \"quoted key\": don't",
    "23-23 other: [a, b]",
];

const JSON: &str = r#"{
  "name": "a, \"b\": {",
  "scripts": {
    "build": "x",
    "deep": { "not": 1 }
  },
  "list": [
    { "id": 1 }
  ],
  "empty": {}
}
"#;
const JSON_ROWS: &[&str] = &[
    "1-1 \"name\": \"a, \\\"b\\\": {\"",
    "2-5 \"scripts\"",
    "3-3   \"build\": \"x\"",
    "4-4   \"deep\": { \"not\": 1 }",
    "6-8 \"list\": [",
    "9-9 \"empty\": {}",
];

const FIXTURES: &[(&str, &str, &[&str])] = &[
    ("a.md", MARKDOWN, MARKDOWN_ROWS),
    ("dir/a.spec", SPEC, SPEC_ROWS),
    ("page.spec", PAGE, PAGE_ROWS),
    ("a.rs", RUST, RUST_ROWS),
    ("a.go", GO, GO_ROWS),
    ("a.tsx", SCRIPT, SCRIPT_ROWS),
    ("a.py", PYTHON, PYTHON_ROWS),
    ("a.toml", TOML, TOML_ROWS),
    ("Taskfile.yml", YAML, YAML_ROWS),
    ("a.json", JSON, JSON_ROWS),
];

/// The rows of a file, each as `first-last`, a space, the nesting and the text.
fn rows(name: &str, text: &str) -> Vec<String> {
    items(format(name, text).unwrap(), text)
        .into_iter()
        .map(|item| {
            let gap = "  ".repeat(item.depth);
            format!("{}-{} {gap}{}", item.first, item.last, item.text)
        })
        .collect()
}

/// Reads the range of each item like `read_file` and compares its first line.
fn starts(name: &str, text: &str) -> (usize, Vec<String>) {
    let mut wrong = Vec::new();
    let lines: Vec<_> = text.lines().collect();
    let items = items(format(name, text).unwrap(), text);
    let mut before = usize::MAX;
    for item in &items {
        let Item {
            first, last, text, ..
        } = item;
        if first > last || *last >= lines.len() {
            wrong.push(format!("{name} {first}-{last} of {}", lines.len()));
            continue;
        }
        let read: Vec<_> = lines.iter().skip(*first).take(last - first + 1).collect();
        let line = read[0].trim_start_matches('\u{feff}').split_whitespace();
        let line = line.collect::<Vec<_>>().join(" ");
        // An object on one line holds its keys on that line.
        let line = match line.strip_prefix('{') {
            Some(keys) if text.starts_with('"') => keys.trim_start(),
            _ => &line,
        };
        // A row of a Go group repeats the keyword of the group.
        let (kind, rest) = text.split_once(' ').unwrap_or(("", text));
        let group = matches!(kind, "type" | "const" | "var" | "func") && !line.starts_with(kind);
        let text = if group { rest } else { text };
        if before == *first {
            continue;
        }
        before = *first;
        let same = line.bytes().zip(text.bytes()).take_while(|(a, b)| a == b);
        let same = same.count();
        let whole = same >= text.len() || same >= line.trim_end_matches(['{', ' ', '\\']).len();
        let comment = line.as_bytes()[same..].trim_ascii_start();
        let comment = [b"//".as_slice(), b"/*", b"#"]
            .iter()
            .any(|c| comment.starts_with(c));
        if same == 0 || !(whole || comment) {
            wrong.push(format!("{name}:{first} {line:?} {text:?}"));
        }
    }
    (items.len(), wrong)
}

#[test]
fn each_format_shows_its_items_and_no_trap() {
    for (name, text, expected) in FIXTURES {
        assert_eq!(rows(name, text), *expected, "{name}");
        assert_eq!(starts(name, text), (expected.len(), vec![]), "{name}");
        for (kind, other) in [
            ("CRLF", text.replace('\n', "\r\n")),
            ("no last line end", text.trim_end().to_owned()),
            ("byte order mark", format!("\u{feff}{text}")),
        ] {
            assert_eq!(rows(name, &other), *expected, "{name}, {kind}");
            assert_eq!(starts(name, &other).1, [""; 0], "{name}, {kind}");
        }
    }
    assert_eq!(
        rows("a.json", "[{\"a\": 1},\n {\"b\": 2}]"),
        ["0-0 {\"a\": 1}", "1-1 {\"b\": 2}"]
    );
}

#[test]
fn a_half_written_file_keeps_its_outline() {
    let broken = "fn first() {
    if true {
        call(;
}

struct Open {
    a: u8,

impl Open {
    fn inside(&self) {
        let x = \"unclosed;
    }
    pub fn after(&self) {}
}

fn last(a: u8,";
    let expected = [
        "0-3 fn first()",
        "5-6 struct Open",
        "8-13 impl Open",
        "9-11   fn inside(&self)",
        "12-12   pub fn after(&self)",
        "15-15 fn last(a: u8,",
    ];
    assert_eq!(rows("a.rs", broken), expected);
    let script = "class A {\n  one() {\n    if (x) {\n  }\n  two() {}\n}\nfunction b() {\n}\n";
    let expected = [
        "0-5 class A",
        "1-3   one()",
        "4-4   two()",
        "6-7 function b()",
    ];
    assert_eq!(rows("a.js", script), expected);
    let python = "def a(x:\n    pass\n\nclass B:\n    y = [1,\n    def c(self):\n        pass\n";
    let expected = ["0-1 def a(x", "3-6 class B", "5-6   def c(self)"];
    assert_eq!(rows("a.py", python), expected);
    let json = "{\n  \"a\": {\n    \"b\": 1\n  \"c\": [\n";
    assert_eq!(
        rows("a.json", json),
        ["1-2 \"a\"", "2-2   \"b\": 1", "3-3 \"c\": ["]
    );
    // Any beginning of a file has an outline of lines that it holds.
    for (name, text, _) in FIXTURES {
        for (at, _) in text.char_indices() {
            for item in items(format(name, text).unwrap(), &text[..at]) {
                assert!(item.first <= item.last && item.last < text[..at].lines().count());
            }
        }
    }
}

#[test]
fn real_files_have_an_outline_that_names_their_lines() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut open: Vec<_> = [
        "cases", "design", "evals", "examples", "runtime", "sdk", "tui", "website",
    ]
    .map(|dir| root.join(dir))
    .into();
    let mut files = vec![root.join("Taskfile.yml"), root.join("AGENTS.md")];
    while let Some(dir) = open.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            if name.starts_with(['.', '_']) || matches!(name.as_str(), "target" | "node_modules") {
                continue;
            }
            if entry.file_type().unwrap().is_dir() {
                open.push(entry.path());
            } else {
                files.push(entry.path());
            }
        }
    }
    let (mut seen, mut wrong) = (0, Vec::new());
    for path in files {
        let name = path.to_str().unwrap();
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if text.len() > crate::MAX_FILE || format(name, &text).is_none() {
            continue;
        }
        let (found, bad) = starts(name, &text);
        wrong.extend(bad);
        assert!(outline(name, &text).unwrap().len() <= MAX_OUTPUT, "{name}");
        seen += usize::from(found > 0);
        // One bracket goes missing, and the rows before and after it stay.
        if name.ends_with("engine.rs") {
            let all = rows(name, &text);
            let at = text.find("\n}\n").unwrap();
            let less = rows(name, &[&text[..at], &text[at + 2..]].concat());
            assert!(
                less.len() * 10 >= all.len() * 9,
                "{} {}",
                less.len(),
                all.len()
            );
            assert_eq!(
                less.last().unwrap().split(' ').nth(1),
                all.last().unwrap().split(' ').nth(1)
            );
        }
    }
    assert!(
        wrong.is_empty(),
        "{} {}",
        wrong.len(),
        wrong[..wrong.len().min(40)].join("\n")
    );
    assert!(seen > 200, "{seen}");
}

#[test]
fn the_first_line_tells_the_size_and_how_to_go_on() {
    let output = outline("a.rs", RUST).unwrap();
    let (line, _) = output.split_once('\n').unwrap();
    assert_eq!(
        line,
        "[43 lines, 852 B, 15 items. Each row: lines, offset, limit, item. Give offset and limit to read_file as they are]"
    );
    assert_eq!(
        outline("Makefile", "all:\n\ttrue\n").unwrap(),
        "[2 lines, 11 B. There is no outline for this type of file. Read it with read_file]"
    );
    for (name, ..) in FIXTURES {
        let output = outline(name, "").unwrap();
        assert_eq!(
            output, "[0 lines, 0 B, 0 items. Read the file with read_file]",
            "{name}"
        );
    }
}

/// The offset and limit of a row go into a read as they are, and the read names
/// the same lines as the row.
#[test]
fn a_row_reads_its_item() {
    let long = format!(
        "mod a {{\n{}}}\nfn after() {{}}\n",
        "    // x\n".repeat(1200)
    );
    let files = FIXTURES.iter().map(|(name, text, _)| (*name, *text));
    for (name, text) in files.chain([("long.rs", long.as_str())]) {
        let items = items(format(name, text).unwrap(), text);
        let output = outline(name, text).unwrap();
        assert_eq!(output.lines().count(), items.len() + 1, "{name}");
        for (row, item) in output.lines().skip(1).zip(&items) {
            let numbers: Vec<_> = row.split_whitespace().take(5).collect();
            let [first, "to", last, offset, limit] = numbers[..] else {
                panic!("{name}: {row}")
            };
            let read = crate::passage(text, offset.parse().unwrap(), limit.parse().unwrap());
            let read = read.unwrap();
            let (head, body) = read.split_once('\n').unwrap();
            // One read takes 1000 lines and names the offset of the rest.
            let whole = item.last - item.first < 1000;
            let last = if whole { last } else { "1000" };
            assert!(
                head.starts_with(&format!("[lines {first} to {last} of ")),
                "{row} {head}"
            );
            assert_eq!(body.lines().next(), text.lines().nth(item.first), "{name}");
        }
    }
}

#[test]
fn an_outline_stays_inside_the_output_limit() {
    let function =
        |n: usize| format!("    pub fn a_function_with_a_long_name_{n:04}(first: usize) {{}}\n");
    let functions = |from: usize| (from..from + 200).map(function).collect::<String>();
    let nested: String = (0..10)
        .map(|n| format!("mod part_{n} {{\n{}}}\n", functions(200 * n)))
        .collect();
    let output = outline("a.rs", &nested).unwrap();
    assert!(
        output.contains(", 10 items. Left out: 2000 deeper items. "),
        "{output}"
    );
    assert_eq!(output.lines().count(), 11);

    let flat: String = (0..2000).map(function).collect();
    let output = outline("a.rs", &flat).unwrap();
    assert!(output.len() <= MAX_OUTPUT);
    let (rows, last) = output.rsplit_once('\n').unwrap();
    let shown = rows.lines().count() - 1;
    let next = format!(
        "[the output is full: {} more items, the next one at line {}]",
        2000 - shown,
        shown + 1
    );
    assert_eq!(last, next);
    assert!(rows.ends_with(')'), "{rows}");

    // Signatures get shorter before a level goes.
    let long = |n: usize| format!("fn f{n:03}(a: [u8; {}]) {{}}\n", "1 + ".repeat(60));
    let output = outline("a.rs", &(0..150).map(long).collect::<String>()).unwrap();
    assert!(output.contains(", 150 items. Each row"), "{output}");
    assert!(output.lines().skip(1).all(|row| row.ends_with('…')));
}

/// Such texts must not make the scanner slow or let it overflow the stack.
#[test]
fn long_lines_and_endless_nesting_end() {
    let parts = [
        "/*",
        "`${",
        "{",
        "(",
        "mod a{",
        "r#\"",
        "'",
        "\"",
        "\n",
        "\\",
        "fn a() {}",
        "/a",
        "[a]\n",
        "class a {",
        "a: {",
        "\"a\": {",
        "```\n",
        "#",
        "- a: \"\n",
        "def a(\n",
        "\u{1}",
        "é",
    ];
    for part in parts {
        let text = part.repeat(64 * 1024 / part.len());
        for (name, ..) in FIXTURES {
            assert!(outline(name, &text).unwrap().len() <= MAX_OUTPUT);
        }
    }
}
