spec 0.3

package agents_site;

use ui;

Resource interFont { path: "fonts/inter.woff2"; media: "font/woff2"; }
Resource entaxisMark { path: "mark.svg"; media: "image/svg+xml"; }
Resource entaxisIcon { path: "icon.svg"; media: "image/svg+xml"; }

FontFile brandFont {
    family: "Inter";
    source: interFont;
    weight: 100;
    heaviest: 900;
}

Overlay brand {
    brand: "Entaxis Agents";
    logo: entaxisMark;
    icon: entaxisIcon;
    fonts: [brandFont];
    mode: ThemeMode.System;
    tokens: [
        brandFace, bodySize, smallSize, controlSize, badgeSize,
        titleSize, sectionSize, cardSize, detailSize, bodyLeading, headingLeading,
        headingWeight, strongWeight, controlWeight,
        spaceSm, spaceMd, spaceLg, spaceXl, pageWidth, cardWidth, narrowWidth
    ];
    light: [
        dayBackground, daySurface, dayLine, dayInk, dayMuted, dayAccent, dayOnAccent,
        dayAccentHover, dayControl, dayControlLine, dayControlHover, dayLink, dayFocus,
        dayCodeSurface, dayCodeInk
    ];
    dark: [
        nightBackground, nightSurface, nightLine, nightInk, nightMuted, nightAccent, nightOnAccent,
        nightAccentHover, nightControl, nightControlLine, nightControlHover, nightLink, nightFocus,
        nightCodeSurface, nightCodeInk
    ];
}

// The display heading and guide titles share a scale. Keep two cards per row
// at the full page measure and stack them on narrow screens.
Token brandFace { name: "font-body"; kind: TokenKind.Typography; face: "Inter, system-ui, sans-serif"; }
Token bodySize { name: "text-body"; kind: TokenKind.Typography; units: 16; }
Token smallSize { name: "text-small"; kind: TokenKind.Typography; units: 14; }
Token controlSize { name: "text-control"; kind: TokenKind.Typography; units: 14; }
Token badgeSize { name: "text-badge"; kind: TokenKind.Typography; units: 13; }
Token titleSize { name: "text-h1"; kind: TokenKind.Typography; units: 36; }
Token sectionSize { name: "text-h2"; kind: TokenKind.Typography; units: 21; }
Token cardSize { name: "text-h3"; kind: TokenKind.Typography; units: 19; }
Token detailSize { name: "text-h4"; kind: TokenKind.Typography; units: 17; }
Token bodyLeading { name: "leading-body"; kind: TokenKind.Typography; leading: 1.65; }
Token headingLeading { name: "leading-heading"; kind: TokenKind.Typography; leading: 1.18; }
Token headingWeight { name: "weight-heading"; kind: TokenKind.Typography; weight: 690; }
Token strongWeight { name: "weight-strong"; kind: TokenKind.Typography; weight: 620; }
Token controlWeight { name: "weight-control"; kind: TokenKind.Typography; weight: 540; }
Token spaceSm { name: "space-sm"; kind: TokenKind.Spacing; units: 10; }
Token spaceMd { name: "space-md"; kind: TokenKind.Spacing; units: 16; }
Token spaceLg { name: "space-lg"; kind: TokenKind.Spacing; units: 18; }
Token spaceXl { name: "space-xl"; kind: TokenKind.Spacing; units: 24; }
Token pageWidth { name: "measure-page"; kind: TokenKind.Measure; units: 960; }
Token cardWidth { name: "measure-card"; kind: TokenKind.Measure; units: 380; }
Token narrowWidth { name: "measure-narrow"; kind: TokenKind.Measure; units: 850; }

// ui-web checks both palettes: WCAG 2.2 AA text (4.5:1) and controls (3:1).
// Cool paper, white cards and a deep teal action.
Token dayBackground { name: "background"; kind: TokenKind.Color; color: paper; }
Token daySurface { name: "surface"; kind: TokenKind.Color; color: white; }
Token dayLine { name: "line"; kind: TokenKind.Color; color: paperLine; }
Token dayInk { name: "ink"; kind: TokenKind.Color; color: graphite; }
Token dayMuted { name: "muted"; kind: TokenKind.Color; color: slate; }
Token dayAccent { name: "accent"; kind: TokenKind.Color; color: teal; }
Token dayOnAccent { name: "on-accent"; kind: TokenKind.Color; color: white; }
Token dayAccentHover { name: "accent-hover"; kind: TokenKind.Color; color: deepTeal; }
Token dayControl { name: "control"; kind: TokenKind.Color; color: mist; }
Token dayControlLine { name: "control-line"; kind: TokenKind.Color; color: slateLine; }
Token dayControlHover { name: "control-hover"; kind: TokenKind.Color; color: seaGlass; }
Token dayLink { name: "link"; kind: TokenKind.Color; color: deepTeal; }
Token dayFocus { name: "focus"; kind: TokenKind.Color; color: teal; }
Token dayCodeSurface { name: "code-surface"; kind: TokenKind.Color; color: mist; }
Token dayCodeInk { name: "code-ink"; kind: TokenKind.Color; color: pine; }

Color paper { red: 246; green: 249; blue: 248; }
Color white { red: 255; green: 255; blue: 255; }
Color paperLine { red: 208; green: 222; blue: 220; }
Color graphite { red: 17; green: 34; blue: 39; }
Color slate { red: 73; green: 94; blue: 101; }
Color teal { red: 0; green: 105; blue: 92; }
Color deepTeal { red: 0; green: 86; blue: 76; }
Color mist { red: 235; green: 243; blue: 241; }
Color slateLine { red: 107; green: 132; blue: 131; }
Color seaGlass { red: 219; green: 236; blue: 231; }
Color pine { red: 18; green: 64; blue: 60; }

// Ink canvas, lifted surfaces and a mint action with dark lettering.
Token nightBackground { name: "background"; kind: TokenKind.Color; color: canvas; }
Token nightSurface { name: "surface"; kind: TokenKind.Color; color: panel; }
Token nightLine { name: "line"; kind: TokenKind.Color; color: panelLine; }
Token nightInk { name: "ink"; kind: TokenKind.Color; color: frost; }
Token nightMuted { name: "muted"; kind: TokenKind.Color; color: silver; }
Token nightAccent { name: "accent"; kind: TokenKind.Color; color: mint; }
Token nightOnAccent { name: "on-accent"; kind: TokenKind.Color; color: canvas; }
Token nightAccentHover { name: "accent-hover"; kind: TokenKind.Color; color: paleMint; }
Token nightControl { name: "control"; kind: TokenKind.Color; color: charcoal; }
Token nightControlLine { name: "control-line"; kind: TokenKind.Color; color: steel; }
Token nightControlHover { name: "control-hover"; kind: TokenKind.Color; color: panelLine; }
Token nightLink { name: "link"; kind: TokenKind.Color; color: mint; }
Token nightFocus { name: "focus"; kind: TokenKind.Color; color: paleMint; }
Token nightCodeSurface { name: "code-surface"; kind: TokenKind.Color; color: well; }
Token nightCodeInk { name: "code-ink"; kind: TokenKind.Color; color: ice; }

Color canvas { red: 11; green: 20; blue: 23; }
Color panel { red: 18; green: 32; blue: 36; }
Color panelLine { red: 45; green: 64; blue: 67; }
Color frost { red: 237; green: 246; blue: 244; }
Color silver { red: 168; green: 190; blue: 191; }
Color mint { red: 108; green: 230; blue: 190; }
Color paleMint { red: 148; green: 246; blue: 205; }
Color charcoal { red: 27; green: 45; blue: 49; }
Color steel { red: 112; green: 144; blue: 148; }
Color well { red: 7; green: 16; blue: 19; }
Color ice { red: 196; green: 239; blue: 227; }
