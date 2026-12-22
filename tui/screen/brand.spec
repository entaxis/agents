spec 0.1

# The Entaxis brand over the kit's night theme: name, mark, page icon, colors,
# font and corners. The values are those of website/brand.spec. Tokens it does
# not name keep the theme's values. 'recording::Brand' writes the mark and the
# icon. The font is the file website/fonts holds.

package screen

use ui::{Color, FontFile, Overlay, Token}

brand : Overlay {
    brand = "entaxis agents"
    logo = entaxisMark
    icon = entaxisIcon
    fonts = [brandFont]
    tokens = [brandFace, brandHeadingWeight, brandName, brandLogo, brandCorner, brandPanelCorner]
    dark = [brandBackground, brandSurface, brandLine, brandInk, brandMuted, brandAccent, brandOnAccent, brandAccentHover, brandControl, brandControlLine, brandControlHover, brandLink, brandFocus, brandCodeSurface, brandCodeInk, brandOk, brandOkSurface, brandInfo, brandInfoSurface, brandError]
}

brandFont : FontFile {
    family = "Inter"
    source = inter::variable
    weight = 100
    heaviest = 900
}

brandFace : Token {
    name = "font-body"
    kind = Typography
    face = "Inter, system-ui, sans-serif"
}

brandHeadingWeight : Token {
    name = "weight-heading"
    kind = Typography
    weight = 620
}

brandName : Token {
    name = "text-h1"
    kind = Typography
    units = 24
}

brandLogo : Token {
    name = "size-logo"
    kind = Spacing
    units = 32
}

brandCorner : Token {
    name = "radius-md"
    kind = Radius
    units = 10
}

brandPanelCorner : Token {
    name = "radius-lg"
    kind = Radius
    units = 12
}

brandBackground : Token {
    name = "background"
    kind = Color
    color = brandBackgroundRgb
}

brandBackgroundRgb : Color {
    red = 16
    green = 28
    blue = 25
}

brandSurface : Token {
    name = "surface"
    kind = Color
    color = brandSurfaceRgb
}

brandSurfaceRgb : Color {
    red = 23
    green = 39
    blue = 33
}

brandLine : Token {
    name = "line"
    kind = Color
    color = brandLineRgb
}

brandLineRgb : Color {
    red = 57
    green = 78
    blue = 68
}

brandInk : Token {
    name = "ink"
    kind = Color
    color = brandInkRgb
}

brandInkRgb : Color {
    red = 230
    green = 238
    blue = 230
}

brandMuted : Token {
    name = "muted"
    kind = Color
    color = brandMutedRgb
}

brandMutedRgb : Color {
    red = 175
    green = 194
    blue = 182
}

brandAccent : Token {
    name = "accent"
    kind = Color
    color = brandAccentRgb
}

brandAccentRgb : Color {
    red = 153
    green = 217
    blue = 189
}

brandOnAccent : Token {
    name = "on-accent"
    kind = Color
    color = brandOnAccentRgb
}

brandOnAccentRgb : Color {
    red = 24
    green = 45
    blue = 37
}

brandAccentHover : Token {
    name = "accent-hover"
    kind = Color
    color = brandAccentHoverRgb
}

brandAccentHoverRgb : Color {
    red = 165
    green = 229
    blue = 206
}

brandControl : Token {
    name = "control"
    kind = Color
    color = brandControlRgb
}

brandControlRgb : Color {
    red = 29
    green = 50
    blue = 41
}

brandControlLine : Token {
    name = "control-line"
    kind = Color
    color = brandControlLineRgb
}

brandControlLineRgb : Color {
    red = 175
    green = 194
    blue = 182
}

brandControlHover : Token {
    name = "control-hover"
    kind = Color
    color = brandControlHoverRgb
}

brandControlHoverRgb : Color {
    red = 57
    green = 78
    blue = 68
}

brandLink : Token {
    name = "link"
    kind = Color
    color = brandLinkRgb
}

brandLinkRgb : Color {
    red = 153
    green = 217
    blue = 189
}

brandFocus : Token {
    name = "focus"
    kind = Color
    color = brandFocusRgb
}

brandFocusRgb : Color {
    red = 165
    green = 229
    blue = 206
}

brandCodeSurface : Token {
    name = "code-surface"
    kind = Color
    color = brandCodeSurfaceRgb
}

brandCodeSurfaceRgb : Color {
    red = 20
    green = 43
    blue = 37
}

brandCodeInk : Token {
    name = "code-ink"
    kind = Color
    color = brandCodeInkRgb
}

brandCodeInkRgb : Color {
    red = 230
    green = 238
    blue = 230
}

brandOk : Token {
    name = "ok"
    kind = Color
    color = brandOkRgb
}

brandOkRgb : Color {
    red = 153
    green = 217
    blue = 189
}

brandOkSurface : Token {
    name = "ok-surface"
    kind = Color
    color = brandOkSurfaceRgb
}

brandOkSurfaceRgb : Color {
    red = 57
    green = 78
    blue = 68
}

brandInfo : Token {
    name = "info"
    kind = Color
    color = brandInfoRgb
}

brandInfoRgb : Color {
    red = 230
    green = 238
    blue = 230
}

brandInfoSurface : Token {
    name = "info-surface"
    kind = Color
    color = brandInfoSurfaceRgb
}

brandInfoSurfaceRgb : Color {
    red = 57
    green = 78
    blue = 68
}

brandError : Token {
    name = "error"
    kind = Color
    color = brandErrorRgb
}

brandErrorRgb : Color {
    red = 243
    green = 160
    blue = 143
}
