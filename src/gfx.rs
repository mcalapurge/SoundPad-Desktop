//! Drawing on a 1280 x 960 area, whatever the real screen is. On wide screens the area is stretched sideways:
//! places and boxes spread out, while letters, knobs and other round things keep their shape.
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, epaint::PathShape, pos2};

pub const W: f32 = 1280.0;
pub const H: f32 = 960.0;

pub const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
#[allow(non_upper_case_globals)]
pub mod ink {
    use super::{Color32, rgb};
    pub const BG: Color32 = rgb(0x1B1B1B);
    pub const PANEL: Color32 = rgb(0x2A2A2A);
    pub const RAISED: Color32 = rgb(0x3A3A3A);
    pub const WELL: Color32 = rgb(0x151515);
    pub const LINE: Color32 = rgb(0x444444);
    pub const TEXT: Color32 = rgb(0xDADADA);
    pub const DIM: Color32 = rgb(0x969696);
    pub const FAINT: Color32 = rgb(0x5C5C5C);
    pub const DARK: Color32 = rgb(0x161616);
    pub const WHITE: Color32 = Color32::WHITE;
    pub const ORANGE: Color32 = rgb(0xFFAD56);
    pub const BLUE: Color32 = rgb(0x4FC3E0);
    pub const GREEN: Color32 = rgb(0x8BD17C);
    pub const RED: Color32 = rgb(0xF2605A);
    pub const YELLOW: Color32 = rgb(0xF0D458);
    pub const TRACK: [Color32; 16] = [
        rgb(0xFF9A5C),
        rgb(0xE8C547),
        rgb(0xA5D65A),
        rgb(0x4FC3E0),
        rgb(0x7D9CF5),
        rgb(0xC78BEA),
        rgb(0xF283B0),
        rgb(0x5FD3A8),
        rgb(0xD9735B),
        rgb(0xC4AE6A),
        rgb(0x7FB069),
        rgb(0x5B9BB0),
        rgb(0x8888C8),
        rgb(0xA878A8),
        rgb(0xB8B8B8),
        rgb(0x808080),
    ];
}
pub fn fade(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// How the 1280 x 960 area lies on the window.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub sc: f32,
    /// Extra sideways stretch.
    pub kx: f32,
    pub o: Pos2,
}
impl View {
    pub fn fit(r: Rect) -> View {
        let sc = (r.width() / W).min(r.height() / H).max(0.05);
        let kx = (r.width() / (W * sc)).clamp(1.0, 1.85);
        View { sc, kx, o: pos2(r.center().x - W * sc * kx / 2.0, r.center().y - H * sc / 2.0) }
    }
    pub fn from_screen(&self, p: Pos2) -> (f32, f32) {
        ((p.x - self.o.x) / (self.sc * self.kx), (p.y - self.o.y) / self.sc)
    }
}

#[derive(Clone)]
pub struct Gfx {
    pub p: Painter,
    pub v: View,
}
pub fn regular() -> FontFamily {
    FontFamily::Proportional
}
pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}
pub fn fonts() -> egui::FontDefinitions {
    let mut f = egui::FontDefinitions::empty();
    for (n, d, fam) in [("regular", &include_bytes!("../assets/Roboto-Regular.ttf")[..], regular()), ("medium", &include_bytes!("../assets/Roboto-Medium.ttf")[..], medium())] {
        f.font_data.insert(n.into(), std::sync::Arc::new(egui::FontData::from_static(d)));
        f.families.insert(fam, vec![n.into()]);
    }
    f.families.insert(FontFamily::Monospace, vec!["regular".into()]);
    f
}

impl Gfx {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        pos2(self.v.o.x + x * self.v.sc * self.v.kx, self.v.o.y + y * self.v.sc)
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_max(self.at(x, y), self.at(x + w.max(0.0), y + h.max(0.0)))
    }
    fn pen(&self, col: Color32, t: f32) -> Stroke {
        Stroke::new(t * self.v.sc, col)
    }
    /// A distance that must not be stretched, in layout units.
    pub fn dx(&self, d: f32) -> f32 {
        d / self.v.kx
    }
    pub fn clip(&self, x: f32, y: f32, w: f32, h: f32) -> Gfx {
        Gfx { p: self.p.with_clip_rect(self.rect(x, y, w, h)), v: self.v }
    }
    pub fn box_r(&self, x: f32, y: f32, w: f32, h: f32, col: Color32, rad: f32) {
        self.p.rect_filled(self.rect(x, y, w, h), CornerRadius::same((rad * self.v.sc).round() as u8), col);
    }
    pub fn rbox(&self, x: f32, y: f32, w: f32, h: f32, col: Color32) {
        self.box_r(x, y, w, h, col, 4.0);
    }
    pub fn flat(&self, x: f32, y: f32, w: f32, h: f32, col: Color32) {
        self.box_r(x, y, w, h, col, 0.0);
    }
    /// A box of true size around a middle.
    pub fn block(&self, cx: f32, cy: f32, w: f32, h: f32, col: Color32, rad: f32) {
        self.box_r(cx - self.dx(w / 2.0), cy - h / 2.0, self.dx(w), h, col, rad);
    }
    pub fn frame(&self, x: f32, y: f32, w: f32, h: f32, col: Color32, t: f32, rad: f32) {
        self.p.rect_stroke(self.rect(x, y, w, h), CornerRadius::same((rad * self.v.sc).round() as u8), self.pen(col, t), StrokeKind::Inside);
    }
    pub fn line(&self, x: f32, y: f32, x2: f32, y2: f32, col: Color32, t: f32) {
        self.p.line_segment([self.at(x, y), self.at(x2, y2)], self.pen(col, t));
    }
    /// From one distance from the middle to another, at an angle in degrees.
    pub fn spoke(&self, x: f32, y: f32, deg: f32, from: f32, to: f32, col: Color32, t: f32) {
        let (s, c) = deg.to_radians().sin_cos();
        self.line(x + self.dx(c * from), y + s * from, x + self.dx(c * to), y + s * to, col, t);
    }
    /// Angles in degrees, clockwise from the right.
    pub fn arc(&self, x: f32, y: f32, rad: f32, a: f32, sweep: f32, col: Color32, t: f32) {
        let n = (sweep.abs() / 6.0).ceil().max(2.0) as usize;
        let m = self.at(x, y);
        let p = (0..=n)
            .map(|i| {
                let (s, c) = (a + sweep * i as f32 / n as f32).to_radians().sin_cos();
                pos2(m.x + c * rad * self.v.sc, m.y + s * rad * self.v.sc)
            })
            .collect();
        self.p.add(Shape::line(p, self.pen(col, t)));
    }
    pub fn dot(&self, x: f32, y: f32, rad: f32, col: Color32) {
        self.p.circle_filled(self.at(x, y), rad * self.v.sc, col);
    }
    pub fn path(&self, pts: &[(f32, f32)], col: Color32, t: f32) {
        self.p.add(Shape::line(pts.iter().map(|p| self.at(p.0, p.1)).collect(), self.pen(col, t)));
    }
    /// Fills between a line and a level.
    pub fn area(&self, pts: &[(f32, f32)], base: f32, col: Color32) {
        let mut m = egui::Mesh::default();
        for (i, p) in pts.iter().enumerate() {
            m.colored_vertex(self.at(p.0, p.1), col);
            m.colored_vertex(self.at(p.0, base), col);
            let k = i as u32 * 2;
            if i > 0 {
                m.add_triangle(k - 2, k - 1, k);
                m.add_triangle(k - 1, k, k + 1);
            }
        }
        self.p.add(Shape::mesh(m));
    }
    fn galley(&self, s: &str, size: f32, bold: bool, col: Color32) -> std::sync::Arc<egui::Galley> {
        self.p.layout_no_wrap(s.to_string(), FontId::new(size * self.v.sc, if bold { medium() } else { regular() }), col)
    }
    /// Width of a text in layout units.
    pub fn width(&self, s: &str, size: f32, bold: bool) -> f32 {
        self.galley(s, size, bold, ink::TEXT).size().x / (self.v.sc * self.v.kx)
    }
    pub fn text(&self, s: impl AsRef<str>, x: f32, y: f32, size: f32, col: Color32) -> Text<'_> {
        Text { g: self, s: s.as_ref().to_string(), x, y, size, col, al: -1, bold: false, max: 0.0 }
    }
    pub fn panel(&self, x: f32, y: f32, w: f32, h: f32, title: &str, col: Color32) {
        self.box_r(x, y, w, h, ink::PANEL, 6.0);
        if !title.is_empty() {
            self.dot(x + 18.0, y + 24.0, 6.0, col);
            self.text(title, x + 34.0, y + 24.0, 22.0, ink::TEXT).bold();
        }
    }
    /// A dark field with a thin edge, for pictures.
    pub fn well(&self, x: f32, y: f32, w: f32, h: f32) {
        self.rbox(x, y, w, h, ink::WELL);
        self.frame(x, y, w, h, ink::LINE, 1.5, 4.0);
    }
    /// Direction 0 points right, 1 down.
    pub fn tri(&self, x: f32, y: f32, r: f32, dir: u8, col: Color32) {
        let d = if dir == 0 { [(r, 0.0), (-r * 0.7, r), (-r * 0.7, -r)] } else { [(0.0, r * 0.8), (-r, -r * 0.6), (r, -r * 0.6)] };
        let m = self.at(x, y);
        self.p.add(PathShape::convex_polygon(d.iter().map(|d| pos2(m.x + d.0 * self.v.sc, m.y + d.1 * self.v.sc)).collect(), col, Stroke::NONE));
    }
}

/// A line of text; it is drawn when this goes out of scope. `y` is the middle of the line.
pub struct Text<'a> {
    g: &'a Gfx,
    s: String,
    x: f32,
    y: f32,
    size: f32,
    col: Color32,
    al: i8,
    bold: bool,
    max: f32,
}
impl Text<'_> {
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    pub fn mid(mut self) -> Self {
        self.al = 0;
        self
    }
    pub fn right(mut self) -> Self {
        self.al = 1;
        self
    }
    /// Longer text is shortened to this width.
    pub fn max(mut self, w: f32) -> Self {
        self.max = w;
        self
    }
}
impl Drop for Text<'_> {
    fn drop(&mut self) {
        let g = self.g;
        let lay = |s: &str| g.galley(s, self.size, self.bold, self.col);
        let mut t = lay(&self.s);
        let max = self.max * g.v.sc * g.v.kx;
        if max > 0.0 && t.size().x > max {
            let mut c: Vec<char> = self.s.chars().collect();
            // a good first guess saves laying out every length
            c.truncate(((c.len() as f32 * max / t.size().x) as usize + 1).min(c.len()));
            loop {
                let s: String = c.iter().collect();
                t = lay(&format!("{}…", s.trim_end()));
                if c.len() <= 1 || t.size().x <= max {
                    break;
                }
                c.pop();
            }
        }
        let p = g.at(self.x, self.y);
        let x = p.x - t.size().x * (self.al + 1) as f32 / 2.0;
        g.p.galley(pos2(x, p.y - t.size().y / 2.0), t, self.col);
    }
}
