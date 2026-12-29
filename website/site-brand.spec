spec 0.3

package agents_site;

use ui;

Resource interFont {
    path: "fonts/inter.woff2";
    media: "font/woff2";
}

Resource entaxisMark {
    path: "mark.svg";
    media: "image/svg+xml";
}

Resource entaxisIcon {
    path: "icon.svg";
    media: "image/svg+xml";
}

Overlay brand {
    brand: "entaxis agents";
    logo: entaxisMark;
    icon: entaxisIcon;
    fonts: [brandFont];
    tokens: [brandFace];
    dark: [
        brandBackground,
        brandSurface,
        brandLine,
        brandInk,
        brandMuted,
        brandAccent,
        brandOnAccent,
        brandAccentHover,
        brandControlLine,
        brandLink,
        brandFocus,
        brandCodeSurface,
        brandCodeInk
    ];
}

FontFile brandFont {
    family: "Inter";
    source: interFont;
    weight: 100;
    heaviest: 900;
}

Token brandFace {
    name: "font-body";
    kind: TokenKind.Typography;
    face: "Inter, system-ui, sans-serif";
}

Token brandBackground { name: "background"; kind: TokenKind.Color; color: cBackground; }
Color cBackground { red: 16; green: 28; blue: 25; }

Token brandSurface { name: "surface"; kind: TokenKind.Color; color: cSurface; }
Color cSurface { red: 23; green: 39; blue: 33; }

Token brandLine { name: "line"; kind: TokenKind.Color; color: cLine; }
Color cLine { red: 45; green: 69; blue: 60; }

Token brandInk { name: "ink"; kind: TokenKind.Color; color: cInk; }
Color cInk { red: 230; green: 238; blue: 230; }

Token brandMuted { name: "muted"; kind: TokenKind.Color; color: cMuted; }
Color cMuted { red: 158; green: 179; blue: 170; }

Token brandAccent { name: "accent"; kind: TokenKind.Color; color: cAccent; }
Color cAccent { red: 153; green: 217; blue: 189; }

Token brandOnAccent { name: "on-accent"; kind: TokenKind.Color; color: cOnAccent; }
Color cOnAccent { red: 24; green: 45; blue: 37; }

Token brandAccentHover { name: "accent-hover"; kind: TokenKind.Color; color: cAccentHover; }
Color cAccentHover { red: 178; green: 230; blue: 206; }

Token brandControlLine { name: "control-line"; kind: TokenKind.Color; color: cControlLine; }
Color cControlLine { red: 112; green: 148; blue: 134; }

Token brandLink { name: "link"; kind: TokenKind.Color; color: cLink; }
Color cLink { red: 153; green: 217; blue: 189; }

Token brandFocus { name: "focus"; kind: TokenKind.Color; color: cFocus; }
Color cFocus { red: 153; green: 217; blue: 189; }

Token brandCodeSurface { name: "code-surface"; kind: TokenKind.Color; color: cCodeSurface; }
Color cCodeSurface { red: 12; green: 22; blue: 19; }

Token brandCodeInk { name: "code-ink"; kind: TokenKind.Color; color: cCodeInk; }
Color cCodeInk { red: 214; green: 232; blue: 222; }
