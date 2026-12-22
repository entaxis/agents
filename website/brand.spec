/// The Entaxis brand for the pages of this project: mark, palette, type, header and footer.
package agents-brand;
use entaxis-ui, entaxis-ui-kit, entaxis-ui-styles, html;

/// The dark palette of the main site. The kit checks its contrast.
fn brand_theme() -> entaxis-ui-kit::KitTheme {
    {
        background: [16, 28, 25],
        surface: [23, 39, 33],
        ink: [230, 238, 230],
        accent: [153, 217, 189],
        on_accent: [24, 45, 37],
        space: 16,
        radius: 10,
    }
}

/// The favicon has its own ground, so it shows on a light and a dark tab bar.
fn brand_icon() -> String {
    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\"><rect width=\"64\" \
        height=\"64\" rx=\"14\" fill=\"#101c19\"/><path d=\"M23 12H14V52H23M41 12H50V52H41\" \
        fill=\"none\" stroke=\"#e6eee6\" stroke-width=\"6\" stroke-linecap=\"round\" \
        stroke-linejoin=\"round\"/><circle cx=\"32\" cy=\"32\" r=\"7.5\" \
        fill=\"#99d9bd\"/></svg>\n"
}

/// Tokens the kit theme has no field for, with the values of the main site.
fn brand_rules() -> List<String> {
    [
        css_rule(
            "@font-face",
            [
                ["font-family", "Inter"],
                ["src", "url(\"inter.woff2\") format(\"woff2\")"],
                ["font-weight", "100 900"],
                ["font-display", "swap"],
            ],
        ),
        css_rule(
            ":root",
            [
                ["color-scheme", "dark"],
                ["--muted", "#afc2b6"],
                ["--line", "#394e44"],
                ["--tint", "#1d3229"],
                ["--focus", "#a5e5ce"],
                ["--stop", "#f3a08f"],
                ["--panel-radius", "12px"],
                ["--button-radius", "var(--kit-radius)"],
                ["--sans", "Inter,system-ui,sans-serif"],
                ["--mono", "ui-monospace,SFMono-Regular,Consolas,monospace"],
            ],
        ),
        css_rule(
            "body",
            [
                ["margin", "0"],
                ["font", "1rem/1.55 var(--sans)"],
                ["-webkit-font-smoothing", "antialiased"],
            ],
        ),
        css_rule(
            "h1,h2,h3,.kit-heading,.kit-subheading",
            [["letter-spacing", "-.03em"], ["font-weight", "620"]],
        ),
        css_rule(
            ":focus-visible",
            [["outline", "2px solid var(--focus)"], ["outline-offset", "4px"]],
        ),
        css_rule(
            "body>header,body>footer",
            [["max-width", "none"], ["padding", "0"], ["border-bottom", "1px solid var(--line)"]],
        ),
        css_rule("body>footer", [["border-top", "1px solid var(--line)"]]),
        css_rule(
            ".bar",
            [
                ["display", "flex"],
                ["flex-wrap", "wrap"],
                ["align-items", "center"],
                ["justify-content", "space-between"],
                ["gap", "0 1.25rem"],
                ["box-sizing", "border-box"],
                ["min-height", "72px"],
                ["width", "min(calc(100% - 2rem),76rem)"],
                ["margin-inline", "auto"],
            ],
        ),
        css_rule(
            "@media (max-width:45.99rem)",
            css_rule("header .bar", [["min-height", "48px"]])
                + css_rule("header .brand", [["font-size", "1.2rem"]])
                + css_rule("header .mark", [["width", "26px"], ["height", "26px"]]),
        ),
        css_rule("footer .bar", [["color", "var(--muted)"], ["font-size", ".825rem"]]),
        css_rule(
            ".brand",
            [
                ["display", "inline-flex"],
                ["align-items", "center"],
                ["gap", ".55rem"],
                ["min-height", "44px"],
                ["font", "680 1.5rem/1 var(--sans)"],
                ["letter-spacing", "-.052em"],
                ["color", "var(--kit-ink)"],
                ["text-decoration", "none"],
            ],
        ),
        css_rule("footer .brand", [["font-size", "1.25rem"]]),
        css_rule(".brand .project", [["font-weight", "480"], ["color", "var(--kit-accent)"]]),
        css_rule(".mark", [["width", "32px"], ["height", "32px"]]),
        css_rule(
            ".mark path",
            [
                ["fill", "none"],
                ["stroke", "currentColor"],
                ["stroke-width", "6"],
                ["stroke-linecap", "round"],
                ["stroke-linejoin", "round"],
            ],
        ),
        css_rule(".mark circle", [["fill", "var(--kit-accent)"]]),
        css_rule(".Column.kit-card,.code-panel", [["border-radius", "var(--panel-radius)"]]),
        css_rule(".code-panel", [["background", "#142b25"], ["border-color", "var(--line)"]]),
        css_rule(
            ".code-panel .code-heading",
            [["background", "var(--tint)"], ["border-color", "var(--line)"]],
        ),
    ]
}

/// The two brackets and the dot, in the colors of the page.
component BrandMark() {
    <svg class="mark" viewBox="8 8 48 48" aria-hidden="true">
      <path d="M23 12H14V52H23M41 12H50V52H41" />
      <circle cx="32" cy="32" r="7.5" />
    </svg>
}

/// The name of the organization and of this project.
component BrandName(href: String) {
    <a class="brand" href={href}>
      <BrandMark />
      <span>entaxis</span>
      <span class="project">agents</span>
    </a>
}

/// The last line of a page, as on the main site.
component BrandFooter(href: String) {
    <div class="bar">
      <BrandName href={href} />
      <span>Generated from entaxis specifications</span>
    </div>
}
