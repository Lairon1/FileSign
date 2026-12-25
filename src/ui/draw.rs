//! Device-independent dialog primitives. Direct2D draws to a software DC.
//! The very same commands paint the HWND and the in-memory test surface.
use anyhow::Result;
use windows::{
    Win32::{
        Foundation::{BOOL, HWND, RECT},
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::{GetDC, HDC, ReleaseDC},
        },
    },
    core::w,
};

pub type Color = u32;
#[derive(Clone, Copy, Default, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn inset(self, d: f32) -> Self {
        rect(self.x + d, self.y + d, self.w - 2. * d, self.h - 2. * d)
    }
    fn native(self, dy: f32) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y + dy,
            right: self.x + self.w,
            bottom: self.y + dy + self.h,
        }
    }
}
fn point(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}
fn rgb(color: Color) -> D2D1_COLOR_F {
    let [_, r, g, b] = color.to_be_bytes();
    D2D1_COLOR_F {
        r: r as f32 / 255.,
        g: g as f32 / 255.,
        b: b as f32 / 255.,
        a: 1.,
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Font {
    Heading,
    Strong,
    Body,
    Label,
    Note,
    Small,
    Tiny,
    Medium,
    Caption,
}
use Font::*;
impl Font {
    fn specs(self) -> (f32, bool, f32, f32) {
        // em size, semibold, line height, baseline. Values are in logical px.
        match self {
            Heading => (21., true, 27., 22.),
            Strong => (14., true, 20., 15.),
            Body => (14., false, 20., 15.),
            Label => (13., true, 18., 14.),
            Note => (13., false, 18., 14.),
            Small => (12.5, false, 17.5, 13.),
            Tiny => (12., false, 17., 13.),
            Medium => (14., false, 20., 15.),
            Caption => (13., false, 18., 14.),
        }
    }
}

pub struct Text {
    layout: IDWriteTextLayout,
    pub w: f32,
    pub h: f32,
}
impl Text {
    pub fn caret(&self, utf16_index: u32) -> f32 {
        let (mut x, mut y, mut m) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
        unsafe {
            let _ = self
                .layout
                .HitTestTextPosition(utf16_index, false, &mut x, &mut y, &mut m);
        }
        x
    }
    pub fn index(&self, x: f32) -> u32 {
        let (mut trailing, mut inside, mut m) = (
            BOOL::default(),
            BOOL::default(),
            DWRITE_HIT_TEST_METRICS::default(),
        );
        unsafe {
            let _ = self
                .layout
                .HitTestPoint(x, 8., &mut trailing, &mut inside, &mut m);
        }
        m.textPosition + if trailing.as_bool() { m.length } else { 0 }
    }
}
pub struct Fonts {
    factory: IDWriteFactory,
    formats: Vec<IDWriteTextFormat>,
    pub scale: f32,
}
impl Fonts {
    pub fn new(scale: f32) -> Result<Self> {
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut formats = Vec::new();
            for font in [
                Heading, Strong, Body, Label, Note, Small, Tiny, Medium, Caption,
            ] {
                let (size, bold, line, baseline) = font.specs();
                let format = factory.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    if matches!(font, Medium | Caption) {
                        DWRITE_FONT_WEIGHT_MEDIUM
                    } else if bold {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_NORMAL
                    },
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("ru-RU"),
                )?;
                format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, baseline)?;
                formats.push(format);
            }
            Ok(Self {
                factory,
                formats,
                scale,
            })
        }
    }
    fn make(&self, s: &str, font: Font, width: Option<f32>) -> Text {
        let utf16 = s.encode_utf16().collect::<Vec<_>>();
        let format = &self.formats[font as usize];
        let w = width.unwrap_or(100000.).max(1.);
        unsafe {
            let layout = self
                .factory
                .CreateTextLayout(&utf16, format, w, 100000.)
                .expect("DirectWrite text layout");
            let _ = layout.SetWordWrapping(if width.is_some() {
                DWRITE_WORD_WRAPPING_EMERGENCY_BREAK
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = layout.GetMetrics(&mut m);
            Text {
                layout,
                w: m.widthIncludingTrailingWhitespace,
                h: m.lineCount.max(1) as f32 * font.specs().2,
            }
        }
    }
    pub fn line(&self, label: &str, font: Font) -> Text {
        self.make(label, font, None)
    }
    pub fn wrap(&self, label: &str, font: Font, w: f32) -> Text {
        self.make(label, font, Some(w))
    }
    pub fn width(&self, label: &str, font: Font) -> f32 {
        self.line(label, font).w
    }
    // Keep the extension and the identifying tail of long MChD names.
    pub fn fit(&self, label: &str, font: Font, w: f32, tail: usize) -> Text {
        let text = self.line(label, font);
        if text.w <= w {
            return text;
        }
        let chars: Vec<_> = label.chars().collect();
        let mut end = tail.min(chars.len());
        while end > 0
            && self.width(&chars[chars.len() - end..].iter().collect::<String>(), font) > w - 16.
        {
            end -= 1;
        }
        let suffix = chars[chars.len() - end..].iter().collect::<String>();
        let mut lo = 0;
        let mut hi = chars.len() - end;
        let candidate = |n| {
            self.line(
                &format!("{}…{suffix}", chars[..n].iter().collect::<String>()),
                font,
            )
        };
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if candidate(mid).w <= w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        candidate(lo)
    }
}

enum Op {
    Box(Rect, f32, Color, Option<Color>),
    Border(Rect, f32, Color),
    Line(f32, f32, f32, f32, f32, Color),
    Text(f32, f32, Text, Color),
    Push(Rect),
    Pop,
}
#[derive(Default)]
pub struct Layer(Vec<Op>);
impl Layer {
    pub fn append(&mut self, mut other: Layer) {
        self.0.append(&mut other.0);
    }
    pub fn panel(&mut self, r: Rect, radius: f32, fill: Color, edge: Option<Color>) {
        self.0.push(Op::Box(r, radius, fill, edge));
    }
    pub fn border(&mut self, r: Rect, radius: f32, c: Color) {
        self.0.push(Op::Border(r, radius, c));
    }
    pub fn fill(&mut self, r: Rect, c: Color) {
        self.panel(r, 0., c, None);
    }
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
        self.0.push(Op::Line(a.0, a.1, b.0, b.1, width, c));
    }
    pub fn path(&mut self, points: &[(f32, f32)], width: f32, c: Color) {
        for p in points.windows(2) {
            self.line(p[0], p[1], width, c);
        }
    }
    pub fn text(&mut self, x: f32, y: f32, t: Text, c: Color) {
        self.0.push(Op::Text(x, y, t, c));
    }
    pub fn clip(&mut self, r: Rect) {
        self.0.push(Op::Push(r));
    }
    pub fn unclip(&mut self) {
        self.0.push(Op::Pop);
    }
}

pub struct Canvas {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
}
impl Canvas {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                ..Default::default()
            })?;
            let brush = target.CreateSolidColorBrush(&rgb(0), None)?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Self { target, brush })
        }
    }
    fn color(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe {
            self.brush.SetColor(&rgb(c));
        }
        &self.brush
    }
    fn paint_layer(&self, layer: &Layer, dy: f32) {
        let target = &self.target;
        let rounded = |r: Rect, radius: f32| D2D1_ROUNDED_RECT {
            rect: r.native(dy),
            radiusX: radius,
            radiusY: radius,
        };
        let outline = |r: Rect, radius: f32, c| unsafe {
            target.DrawRoundedRectangle(
                &rounded(r.inset(0.5), (radius - 0.5).max(0.)),
                self.color(c),
                1.,
                None,
            );
        };
        // Every layout is owned by the display list until EndDraw.
        unsafe {
            for op in &layer.0 {
                match *op {
                    Op::Box(r, rad, fill, edge) => {
                        if rad == 0. {
                            target.FillRectangle(&r.native(dy), self.color(fill));
                        } else {
                            target.FillRoundedRectangle(&rounded(r, rad), self.color(fill));
                        }
                        if let Some(c) = edge {
                            outline(r, rad, c);
                        }
                    }
                    Op::Border(r, rad, c) => outline(r, rad, c),
                    Op::Line(x, y, x1, y1, w, c) => target.DrawLine(
                        point(x, y + dy),
                        point(x1, y1 + dy),
                        self.color(c),
                        w,
                        None,
                    ),
                    Op::Text(x, y, ref t, c) => target.DrawTextLayout(
                        point(x, y + dy),
                        &t.layout,
                        self.color(c),
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    ),
                    Op::Push(r) => {
                        target.PushAxisAlignedClip(&r.native(dy), D2D1_ANTIALIAS_MODE_ALIASED)
                    }
                    Op::Pop => target.PopAxisAlignedClip(),
                }
            }
        }
    }
    pub fn render(
        &self,
        dc: HDC,
        size: (u32, u32),
        scale: f32,
        page: &super::layout::Page,
    ) -> Result<()> {
        let t = &self.target;
        unsafe {
            t.BindDC(
                dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: size.0 as i32,
                    bottom: size.1 as i32,
                },
            )?;
            t.SetDpi(96. * scale, 96. * scale);
            t.BeginDraw();
            t.Clear(Some(&rgb(page.background)));
            self.paint_layer(&page.fixed, 0.);
            t.PushAxisAlignedClip(&page.clip.native(0.), D2D1_ANTIALIAS_MODE_ALIASED);
            self.paint_layer(&page.content, -page.scroll);
            t.PopAxisAlignedClip();
            self.paint_layer(&page.overlay, 0.);
            t.EndDraw(None, None)?;
        }
        Ok(())
    }
    pub fn present(
        &self,
        hwnd: HWND,
        size: (u32, u32),
        scale: f32,
        page: &super::layout::Page,
    ) -> Result<()> {
        let dc = unsafe { GetDC(hwnd) };
        anyhow::ensure!(!dc.is_invalid(), "Не удалось открыть контекст окна");
        let result = self.render(dc, size, scale, page);
        unsafe {
            ReleaseDC(hwnd, dc);
        }
        result
    }
}
