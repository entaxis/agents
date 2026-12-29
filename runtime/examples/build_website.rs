use pulldown_cmark::{Event, Options, Parser, Tag, html};
use std::fs;
use std::path::Path;

const PAGES: &[(&str, &str, &str)] = &[
    ("docs/README.md", "docs/index.html", "Documentation"),
    (
        "docs/install.md",
        "docs/install.html",
        "Install & Quickstart",
    ),
    (
        "docs/clients.md",
        "docs/clients.html",
        "Terminal & GPU Clients",
    ),
    ("docs/batch.md", "docs/batch.html", "Batch & Watch"),
    (
        "docs/confinement-mcp.md",
        "docs/confinement-mcp.html",
        "Confinement & MCP",
    ),
    ("docs/bus-and-sdk.md", "docs/bus-and-sdk.html", "Bus & SDK"),
    (
        "docs/developing.md",
        "docs/developing.html",
        "Developing from Source",
    ),
];

fn rewrite_md_link(dest: &str) -> String {
    if !dest.ends_with(".md") {
        return dest.to_string();
    }
    let base = dest.strip_prefix("docs/").unwrap_or(dest);
    if base == "README.md" {
        "index.html".to_string()
    } else {
        format!("{}.html", &base[..base.len() - 3])
    }
}

fn render_md(md: &str) -> String {
    let mut opts = Options::empty();
    opts.insert(
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_HEADING_ATTRIBUTES,
    );
    let parser = Parser::new_ext(md, opts).map(|event| match event {
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => {
            let dest_url = rewrite_md_link(&dest_url);
            Event::Start(Tag::Link {
                link_type,
                dest_url: dest_url.into(),
                title,
                id,
            })
        }
        other => other,
    });
    let mut out = String::new();
    html::push_html(&mut out, parser);
    out.replace("<table>", "<div class=\"table-wrap\"><table>")
        .replace("</table>", "</table></div>")
        .replace("<pre>", "<div class=\"code-wrap\"><pre>")
        .replace("</pre>", "</pre></div>")
}

fn shell(title: &str, root: &str, active: &str, body: &str) -> String {
    let nav = [
        ("Home", "index.html", "home"),
        ("Install", "docs/install.html", "install"),
        ("Docs", "docs/index.html", "docs"),
        (
            "Releases",
            "https://github.com/entaxis/agents/releases",
            "releases",
        ),
    ];
    let mut links = String::new();
    for (label, href, key) in nav {
        let class = if key == active {
            " class=\"active\""
        } else {
            ""
        };
        if href.starts_with("https://") {
            links.push_str(&format!(
                "<a href=\"{href}\" rel=\"noopener\"{class}>{label}</a>"
            ));
        } else {
            links.push_str(&format!("<a href=\"{root}{href}\"{class}>{label}</a>"));
        }
    }
    let title_tag = if title == "Entaxis Agents" {
        format!("<title>{title}</title>")
    } else {
        format!("<title>{title} · Entaxis Agents</title>")
    };
    format!(
        "<!DOCTYPE html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
{title_tag}
<link rel=\"icon\" href=\"{root}favicon.svg\">
<link rel=\"stylesheet\" href=\"{root}styles.css\">
</head>
<body>
<header class=\"site-header\">
<div class=\"bar\">
<a class=\"brand\" href=\"{root}index.html\"><img class=\"mark\" src=\"{root}favicon.svg\" alt=\"\">Entaxis <span class=\"project\">Agents</span></a>
<nav class=\"site-nav\">{links}</nav>
</div>
</header>
<main>
{body}
</main>
<footer class=\"site-footer\">
<div class=\"bar\">
<p>Entaxis Agents · <a href=\"{root}docs/index.html\">Documentation</a> · <a href=\"{root}releases.html\">Releases</a></p>
</div>
</footer>
</body>
</html>
"
    )
}

fn main() {
    let out = Path::new("build/website");
    fs::create_dir_all(out.join("docs")).unwrap();

    fs::copy("website/styles.css", out.join("styles.css")).unwrap();
    fs::copy("website/fonts/inter.woff2", out.join("inter.woff2")).unwrap();
    fs::copy("website/fonts/OFL.txt", out.join("OFL.txt")).unwrap();
    fs::write(
        out.join("favicon.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="#101c19"/><path d="M23 12H14V52H23M41 12H50V52H41" fill="none" stroke="#e6eee6" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/><circle cx="32" cy="32" r="7.5" fill="#99d9bd"/></svg>
"##,
    )
    .unwrap();

    let home = r#"<section class="hero">
<span class="badge">v0.2.0</span>
<h1>Confined Linux &amp; macOS coding agents, verified by Spec</h1>
<p class="lead">Entaxis Agents gives you zero-flag Linux coding clients — the <code>entaxis-chat</code> terminal and the <code>entaxis-window</code> GPU window — plus parallel <code>--batch</code> orchestration, Bubblewrap confinement, a local host and a native session bus.</p>
<div class="actions">
<a class="btn btn-primary" href="docs/install.html">Download Binaries</a>
<a class="btn" href="docs/index.html">Read the Docs</a>
</div>
</section>
<section>
<h2>Quickstart</h2>
<div class="code-wrap"><pre>curl -fsSL https://raw.githubusercontent.com/entaxis/agents/main/scripts/install.sh | sh
export OPENROUTER_API_KEY=...
entaxis-chat .
entaxis-window .</pre></div>
</section>
<ul class="cards">
<li class="card"><h3><a href="docs/clients.html">Terminal &amp; GPU Clients</a></h3><p>Chat basics, reviewed edits, <code>@path</code> completion, search, themes, sub-agents and offline/demo mode.</p></li>
<li class="card"><h3><a href="docs/batch.html">Parallel Batch</a></h3><p>Run <code>--batch &lt;manifest.json&gt;</code> orchestrations in parallel with the live <code>--watch</code> dashboard, ETA, spend and trace reports. Also <code>--from-work</code> for <code>entaxis-work</code> gap/item batching with structured telemetry receipts.</p></li>
<li class="card"><h3><a href="docs/confinement-mcp.html">Confinement &amp; MCP</a></h3><p>Bubblewrap workspace confinement, the <code>agentsd</code> local host, <code>/sh</code> secret masking and the env-isolated MCP stdio client.</p></li>
<li class="card"><h3><a href="docs/bus-and-sdk.html">Session Bus &amp; SDK</a></h3><p>The native Unix-socket session bus and the generated Go and Rust session SDK.</p></li>
</ul>
"#;
    fs::write(
        out.join("index.html"),
        shell("Entaxis Agents", "", "home", home),
    )
    .unwrap();

    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };

    for (i, (src, out_html, title)) in PAGES.iter().enumerate() {
        let mut links = String::new();
        for (j, (_, other_out, other_title)) in PAGES.iter().enumerate() {
            let file = other_out.strip_prefix("docs/").unwrap_or(other_out);
            let current = if i == j { " aria-current=\"page\"" } else { "" };
            links.push_str(&format!(
                "<a href=\"{file}\"{current}>{}</a>",
                esc(other_title)
            ));
        }

        let mut pager = String::from("<nav class=\"pager\">");
        if i > 0 {
            let (_, prev_out, prev_title) = PAGES[i - 1];
            let file = prev_out.strip_prefix("docs/").unwrap_or(prev_out);
            pager.push_str(&format!(
                "<a class=\"prev\" href=\"{file}\"><span>Previous</span>{}</a>",
                esc(prev_title)
            ));
        }
        if i + 1 < PAGES.len() {
            let (_, next_out, next_title) = PAGES[i + 1];
            let file = next_out.strip_prefix("docs/").unwrap_or(next_out);
            pager.push_str(&format!(
                "<a class=\"next\" href=\"{file}\"><span>Next</span>{}</a>",
                esc(next_title)
            ));
        }
        pager.push_str("</nav>");

        let markdown = fs::read_to_string(src).unwrap();
        let body = format!(
            r#"<div class="docs-layout">
<aside class="docs-sidebar">
<h2>Documentation</h2>
<nav>{links}</nav>
</aside>
<details class="mobile-nav">
<summary>Documentation Menu</summary>
<nav>{links}</nav>
</details>
<article class="docs-content prose">
{}
{pager}
</article>
</div>
"#,
            render_md(&markdown)
        );
        fs::write(out.join(out_html), shell(title, "../", out_html, &body)).unwrap();
    }
}
