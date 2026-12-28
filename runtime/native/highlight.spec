systems 2

package live;

/// Syntax-highlighting rules: language families, keywords, comments, block
/// delimiters and unified diff rows.
extend system ModelClient {
    /// The syntax-highlighting family of a lowercase language tag.
    query languageFamily(lower: String) -> String {
        if contains(["rust", "rs"], lower) {
            "rust"
        } else if contains(["spec"], lower) {
            "spec"
        } else if contains(["go", "golang"], lower) {
            "go"
        } else if contains(["js", "javascript", "jsx", "ts", "typescript", "tsx", "vue"], lower) {
            "script"
        } else if contains(["py", "python", "rb", "ruby"], lower) {
            "python"
        } else if contains(
            ["sh", "bash", "zsh", "fish", "shell", "console", "dockerfile"],
            lower,
        ) {
            "shell"
        } else if contains(["sql", "lua"], lower) {
            "sql"
        } else if contains(["json", "jsonc", "json5"], lower) {
            "data"
        } else if contains(["yaml", "yml", "toml", "ini", "hcl", "terraform"], lower) {
            "config"
        } else if contains(["html", "xml", "svg"], lower) {
            "markup"
        } else {
            "other"
        }
    }

    /// Whether an identifier word is a keyword of its syntax family. SQL
    /// words match without regard to case, as the highlighter lowers them.
    query languageKeyword(family: String, word: String) -> Bool {
        let common: List<String> = [
            "break", "const", "continue", "else", "enum", "for", "if", "import",
            "in", "return", "struct", "type", "while",
        ];
        if family == "rust" {
            contains(common, word) || contains([
                "as", "async", "await", "crate", "dyn", "fn", "impl", "let",
                "loop", "match", "mod", "move", "mut", "pub", "ref", "self",
                "Self", "static", "super", "trait", "unsafe", "use", "where",
            ], word)
        } else if family == "spec" {
            contains(common, word) || contains([
                "else", "expect", "extend", "fn", "invariant", "let", "operation",
                "package", "query", "refused", "require", "scenario", "state",
                "step", "system", "systems", "update", "use",
            ], word)
        } else if family == "go" {
            contains(common, word) || contains([
                "case", "chan", "default", "defer", "func", "go", "interface",
                "map", "package", "range", "select", "switch", "var",
            ], word)
        } else if family == "python" {
            contains(common, word) || contains([
                "and", "as", "async", "await", "class", "def", "del", "elif",
                "end", "except", "finally", "from", "is", "lambda", "not", "or",
                "pass", "raise", "self", "try", "with", "yield",
            ], word)
        } else if family == "shell" {
            contains([
                "case", "do", "done", "elif", "else", "esac", "export", "fi",
                "for", "function", "if", "in", "local", "return", "then",
                "until", "while",
            ], word)
        } else if family == "sql" {
            contains([
                "and", "as", "asc", "by", "create", "delete", "desc", "distinct",
                "end", "from", "function", "group", "having", "if", "in", "index",
                "inner", "insert", "into", "is", "join", "left", "limit", "local",
                "not", "on", "or", "order", "return", "select", "set", "table",
                "then", "update", "values", "where", "with",
            ], lower(word))
        } else if family == "data" || family == "config" || family == "markup" {
            false
        } else {
            contains(common, word) || contains([
                "as", "async", "await", "case", "catch", "class", "def",
                "default", "export", "extends", "finally", "fn", "from", "func",
                "function", "impl", "interface", "let", "match", "mut", "new",
                "package", "private", "pub", "public", "static", "switch", "this",
                "throw", "try", "typeof", "use", "var", "void",
            ], word)
        }
    }

    /// How a language tag is highlighted: unified diff rows, plain prose, or code.
    query languageMode(language: String) -> String {
        if language == "diff" || language == "patch" {
            "diff"
        } else if contains(
            ["", "text", "txt", "plain", "plaintext", "output", "log", "md", "markdown"],
            language,
        ) {
            "plain"
        } else {
            "code"
        }
    }

    /// The start of a comment that runs to the end of a line.
    query languageLineComment(family: String, rest: String) -> Bool {
        if family == "python" || family == "shell" || family == "config" {
            startswith(rest, "#")
        } else if family == "sql" {
            startswith(rest, "--")
        } else if family == "markup" {
            false
        } else if family == "other" {
            startswith(rest, "//") || startswith(rest, "# ")
        } else {
            startswith(rest, "//")
        }
    }

    /// A delimiter that can stay open across lines, by its kind.
    query languageBlockOpen(family: String, rest: String) -> String? {
        if family == "python" {
            if startswith(rest, "\"\"\"") {
                "triple_double"
            } else if startswith(rest, "'''") {
                "triple_single"
            } else {
                null
            }
        } else if family == "markup" {
            if startswith(rest, "<!--") { "html_comment" } else { null }
        } else if family == "script" {
            if startswith(rest, "/*") {
                "block_comment"
            } else if startswith(rest, "`") {
                "backtick"
            } else {
                null
            }
        } else if family == "shell" || family == "config" || family == "data" {
            null
        } else {
            if startswith(rest, "/*") { "block_comment" } else { null }
        }
    }

    /// How a row of a unified diff is colored.
    query diffLineKind(row: String) -> String {
        if startswith(row, "+") {
            "add"
        } else if startswith(row, "-") {
            "del"
        } else if startswith(row, "@") {
            "hunk"
        } else {
            "body"
        }
    }

    scenario language-families-follow-the-highlighter {
        step languageFamily("rust") expect { result == "rust"; };
        step languageFamily("rs") expect { result == "rust"; };
        step languageFamily("spec") expect { result == "spec"; };
        step languageFamily("golang") expect { result == "go"; };
        step languageFamily("tsx") expect { result == "script"; };
        step languageFamily("ruby") expect { result == "python"; };
        step languageFamily("dockerfile") expect { result == "shell"; };
        step languageFamily("lua") expect { result == "sql"; };
        step languageFamily("json5") expect { result == "data"; };
        step languageFamily("terraform") expect { result == "config"; };
        step languageFamily("svg") expect { result == "markup"; };
        step languageFamily("text") expect { result == "other"; };
        step languageFamily("") expect { result == "other"; };
    }

    scenario language-keywords-follow-their-family {
        step languageKeyword("rust", "fn") expect { result; };
        step languageKeyword("rust", "Self") expect { result; };
        step languageKeyword("rust", "self") expect { result; };
        step languageKeyword("rust", "select") expect { !result; };
        step languageKeyword("spec", "scenario") expect { result; };
        step languageKeyword("spec", "while") expect { result; };
        step languageKeyword("spec", "fn") expect { result; };
        step languageKeyword("spec", "expect") expect { result; };
        step languageKeyword("spec", "chan") expect { !result; };
        step languageKeyword("go", "defer") expect { result; };
        step languageKeyword("go", "select") expect { result; };
        step languageKeyword("go", "fn") expect { !result; };
        step languageKeyword("python", "lambda") expect { result; };
        step languageKeyword("python", "struct") expect { result; };
        step languageKeyword("python", "defer") expect { !result; };
        step languageKeyword("shell", "esac") expect { result; };
        step languageKeyword("shell", "if") expect { result; };
        step languageKeyword("shell", "break") expect { !result; };
        step languageKeyword("sql", "select") expect { result; };
        step languageKeyword("sql", "SELECT") expect { result; };
        step languageKeyword("sql", "while") expect { !result; };
        step languageKeyword("data", "true") expect { !result; };
        step languageKeyword("config", "select") expect { !result; };
        step languageKeyword("markup", "if") expect { !result; };
        step languageKeyword("script", "typeof") expect { result; };
        step languageKeyword("other", "return") expect { result; };
        step languageKeyword("other", "esac") expect { !result; };
    }

    scenario highlight-mode-comments-and-diff-lines-follow-rules {
        step languageMode("diff") expect { result == "diff"; };
        step languageMode("patch") expect { result == "diff"; };
        step languageMode("") expect { result == "plain"; };
        step languageMode("markdown") expect { result == "plain"; };
        step languageMode("log") expect { result == "plain"; };
        step languageMode("rust") expect { result == "code"; };
        step languageLineComment("python", "# x") expect { result; };
        step languageLineComment("sql", "-- x") expect { result; };
        step languageLineComment("sql", "# x") expect { !result; };
        step languageLineComment("markup", "// x") expect { !result; };
        step languageLineComment("other", "# x") expect { result; };
        step languageLineComment("other", "// x") expect { result; };
        step languageLineComment("rust", "# x") expect { !result; };
        step languageBlockOpen("python", "\"\"\"x") expect { result == "triple_double"; };
        step languageBlockOpen("python", "'''x") expect { result == "triple_single"; };
        step languageBlockOpen("python", "x") expect { result == null; };
        step languageBlockOpen("markup", "<!--x") expect { result == "html_comment"; };
        step languageBlockOpen("script", "/*x") expect { result == "block_comment"; };
        step languageBlockOpen("script", "`x") expect { result == "backtick"; };
        step languageBlockOpen("data", "/*x") expect { result == null; };
        step languageBlockOpen("rust", "/*x") expect { result == "block_comment"; };
        step diffLineKind("+x") expect { result == "add"; };
        step diffLineKind("-x") expect { result == "del"; };
        step diffLineKind("@@ -1 +1 @@") expect { result == "hunk"; };
        step diffLineKind(" x") expect { result == "body"; };
    }
}
