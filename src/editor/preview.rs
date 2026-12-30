//! Prévia de um layout XML: desenha a tela num "celular" sem Android, sem Java e sem emulador. Cobre os
//! componentes e atributos mais comuns; é uma aproximação para acompanhar o que se escreve, e a conferência
//! de verdade continua sendo no aparelho.

use crate::ui::theme::{self, ERROR, MUTED};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Tamanho da tela imitada, em dp.
const SCREEN: Vec2 = vec2(360.0, 640.0);
const ACCENT: Color32 = Color32::from_rgb(0x62, 0x00, 0xee);
const INK: Color32 = Color32::from_rgb(0x21, 0x21, 0x21);
const HINT: Color32 = Color32::from_rgb(0x8a, 0x8a, 0x8a);
/// Altura "sem limite", dentro de um `ScrollView`.
const UNBOUNDED: f32 = 100_000.0;

/// O arquivo é um layout (`res/layout*/x.xml`)?
pub fn is_layout(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "xml")
        && path.parent().and_then(Path::file_name).is_some_and(|d| d.to_string_lossy().starts_with("layout"))
}

#[derive(Debug, Default)]
pub struct Node {
    tag: String,
    attrs: HashMap<String, String>,
    children: Vec<Node>,
}

pub fn parse(xml: &str) -> Result<Node, String> {
    fn node(e: roxmltree::Node) -> Node {
        Node {
            tag: e.tag_name().name().rsplit('.').next().unwrap_or_default().to_owned(),
            attrs: e.attributes().map(|a| (a.name().to_owned(), a.value().to_owned())).collect(),
            children: e.children().filter(roxmltree::Node::is_element).map(node).collect(),
        }
    }
    roxmltree::Document::parse(xml).map(|d| node(d.root_element())).map_err(|e| e.to_string())
}

/// Os `string`, `color` e `dimen` de `res/values`.
#[derive(Default)]
pub struct Resources(HashMap<String, String>);

impl Resources {
    pub fn load(res: &Path) -> Self {
        let mut out = HashMap::new();
        for file in std::fs::read_dir(res.join("values")).into_iter().flatten().flatten() {
            let Ok(text) = std::fs::read_to_string(file.path()) else { continue };
            let Ok(doc) = roxmltree::Document::parse(&text) else { continue };
            for e in doc.root_element().children().filter(roxmltree::Node::is_element) {
                if let (Some(name), Some(value)) = (e.attribute("name"), e.text()) {
                    out.insert(format!("@{}/{name}", e.tag_name().name()), value.trim().trim_matches('"').to_owned());
                }
            }
        }
        Self(out)
    }

    /// Segue as referências (`@string/x` pode apontar para outra).
    fn resolve<'a>(&'a self, mut value: &'a str) -> &'a str {
        for _ in 0..4 {
            match self.0.get(value) {
                Some(next) => value = next,
                None => break,
            }
        }
        value
    }

    fn color(&self, value: &str) -> Option<Color32> {
        let value = self.resolve(value);
        match value {
            "@android:color/white" => return Some(Color32::WHITE),
            "@android:color/black" => return Some(Color32::BLACK),
            "@android:color/transparent" => return Some(Color32::TRANSPARENT),
            _ => {}
        }
        let hex = value.strip_prefix('#')?;
        let n = u32::from_str_radix(hex, 16).ok()?;
        let wide = |shift: u32| ((n >> shift) & 0xf) as u8 * 17;
        let byte = |shift: u32| (n >> shift) as u8;
        let (a, r, g, b) = match hex.len() {
            3 => (255, wide(8), wide(4), wide(0)),
            4 => (wide(12), wide(8), wide(4), wide(0)),
            6 => (255, byte(16), byte(8), byte(0)),
            8 => (byte(24), byte(16), byte(8), byte(0)),
            _ => return None,
        };
        Some(Color32::from_rgba_unmultiplied(r, g, b, a))
    }

    fn length(&self, value: &str) -> Option<f32> {
        let value = self.resolve(value);
        let end = value.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))?;
        value[..end].parse().ok()
    }
}

/// Uma coisa a desenhar, em dp.
#[derive(Debug)]
pub struct Shape {
    pub tag: String,
    pub rect: Rect,
    pub text: String,
    text_size: f32,
    color: Color32,
    background: Option<Color32>,
    /// Onde o texto fica dentro do retângulo.
    align: Align2,
    padding: [f32; 4],
}

/// Mede um texto: conteúdo, tamanho em sp e largura máxima, em dp.
type Measure<'a> = dyn Fn(&str, f32, f32) -> Vec2 + 'a;

struct Layout<'a> {
    res: &'a Resources,
    measure: &'a Measure<'a>,
    out: Vec<Shape>,
}

#[derive(Clone, Copy)]
enum Spec {
    Match,
    Wrap,
    Exact(f32),
}

fn is_container(tag: &str) -> bool {
    tag.ends_with("Layout") || matches!(tag, "ScrollView" | "HorizontalScrollView" | "RadioGroup" | "CardView" | "merge")
}

impl Layout<'_> {
    fn attr<'a>(&self, n: &'a Node, name: &str) -> &'a str {
        n.attrs.get(name).map_or("", String::as_str)
    }

    fn length(&self, n: &Node, name: &str) -> Option<f32> {
        self.res.length(n.attrs.get(name)?)
    }

    /// `[esquerda, cima, direita, baixo]` de `padding` ou `layout_margin`.
    fn edges(&self, n: &Node, base: &str) -> [f32; 4] {
        let all = self.length(n, base).unwrap_or(0.0);
        let h = self.length(n, &format!("{base}Horizontal")).unwrap_or(all);
        let v = self.length(n, &format!("{base}Vertical")).unwrap_or(all);
        let side = |names: [&str; 2], default: f32| names.iter().find_map(|s| self.length(n, &format!("{base}{s}"))).unwrap_or(default);
        [side(["Left", "Start"], h), side(["Top", "Top"], v), side(["Right", "End"], h), side(["Bottom", "Bottom"], v)]
    }

    fn spec(&self, n: &Node, name: &str) -> Spec {
        match self.attr(n, name) {
            "match_parent" | "fill_parent" => Spec::Match,
            "wrap_content" | "" => Spec::Wrap,
            value => self.res.length(value).map_or(Spec::Wrap, Spec::Exact),
        }
    }

    fn horizontal(&self, n: &Node) -> bool {
        match n.tag.as_str() {
            "LinearLayout" | "RadioGroup" => {
                let o = self.attr(n, "orientation");
                o == "horizontal" || (o.is_empty() && n.tag == "LinearLayout")
            }
            _ => false,
        }
    }

    fn text(&self, n: &Node) -> (String, bool) {
        let text = self.res.resolve(self.attr(n, "text"));
        if text.is_empty() && !self.attr(n, "hint").is_empty() {
            (self.res.resolve(self.attr(n, "hint")).to_owned(), true)
        } else {
            (text.replace("\\n", "\n"), false)
        }
    }

    fn text_size(&self, n: &Node) -> f32 {
        self.length(n, "textSize").unwrap_or(if n.tag == "EditText" { 18.0 } else { 14.0 })
    }

    /// Largura e altura que o conteúdo pede, com o padding.
    fn content(&self, n: &Node, max: Vec2) -> Vec2 {
        let [l, t, r, b] = self.edges(n, "padding");
        let inner = vec2((max.x - l - r).max(0.0), (max.y - t - b).max(0.0));
        let size = if is_container(&n.tag) {
            let horizontal = self.horizontal(n);
            let stacked = matches!(n.tag.as_str(), "LinearLayout" | "RadioGroup");
            n.children.iter().filter(|c| self.attr(c, "visibility") != "gone").fold(Vec2::ZERO, |acc, c| {
                let [cl, ct, cr, cb] = self.edges(c, "layout_margin");
                let s = self.size(c, vec2((inner.x - cl - cr).max(0.0), inner.y)) + vec2(cl + cr, ct + cb);
                match (stacked, horizontal) {
                    (true, true) => vec2(acc.x + s.x, acc.y.max(s.y)),
                    (true, false) => vec2(acc.x.max(s.x), acc.y + s.y),
                    _ => acc.max(s),
                }
            })
        } else {
            let (text, _) = self.text(n);
            let t = if text.is_empty() { vec2(0.0, self.text_size(n) * 1.35) } else { (self.measure)(&text, self.text_size(n), inner.x) };
            match n.tag.as_str() {
                "TextView" => t,
                "Button" => vec2((t.x + 32.0).max(88.0), (t.y + 16.0).max(48.0)),
                "EditText" => vec2((t.x + 8.0).max(160.0), (t.y + 20.0).max(45.0)),
                "CheckBox" | "RadioButton" => vec2(t.x + 34.0, t.y.max(32.0)),
                "Switch" | "SwitchCompat" => vec2(t.x + 52.0, t.y.max(32.0)),
                "ImageView" | "ImageButton" | "ProgressBar" => vec2(48.0, 48.0),
                "SeekBar" => vec2(160.0, 32.0),
                "View" | "Space" => Vec2::ZERO,
                _ => vec2((n.tag.len() as f32 * 8.0).max(80.0), 40.0),
            }
        };
        size + vec2(l + r, t + b)
    }

    fn size(&self, n: &Node, max: Vec2) -> Vec2 {
        let content = self.content(n, max);
        let one = |spec, content: f32, max: f32| match spec {
            Spec::Exact(v) => v,
            Spec::Match if max < UNBOUNDED => max,
            _ => content.min(max),
        };
        vec2(one(self.spec(n, "layout_width"), content.x, max.x), one(self.spec(n, "layout_height"), content.y, max.y))
    }

    /// Posição (0 = começo, 0.5 = meio, 1 = fim) pedida por `gravity`, em cada eixo.
    fn gravity(value: &str) -> (Option<f32>, Option<f32>) {
        let (mut x, mut y) = (None, None);
        for part in value.split('|') {
            match part.trim() {
                "center" => (x, y) = (Some(0.5), Some(0.5)),
                "center_horizontal" => x = Some(0.5),
                "center_vertical" => y = Some(0.5),
                "start" | "left" => x = Some(0.0),
                "end" | "right" => x = Some(1.0),
                "top" => y = Some(0.0),
                "bottom" => y = Some(1.0),
                _ => {}
            }
        }
        (x, y)
    }

    fn place(&mut self, n: &Node, rect: Rect) {
        if self.attr(n, "visibility") == "invisible" {
            return;
        }
        let padding = self.edges(n, "padding");
        let (text, hint) = if is_container(&n.tag) { (String::new(), false) } else { self.text(n) };
        let text_color = if hint { HINT } else { self.res.color(self.attr(n, "textColor")).unwrap_or(if n.tag == "Button" { Color32::WHITE } else { INK }) };
        let (gx, gy) = Self::gravity(self.attr(n, "gravity"));
        let centered = n.tag == "Button";
        let step = |v: Option<f32>, default: f32| match v.unwrap_or(default) {
            v if v < 0.25 => egui::Align::Min,
            v if v > 0.75 => egui::Align::Max,
            _ => egui::Align::Center,
        };
        let align = Align2([step(gx, if centered { 0.5 } else { 0.0 }), step(gy, if centered || n.tag == "EditText" { 0.5 } else { 0.0 })]);
        self.out.push(Shape {
            tag: n.tag.clone(),
            rect,
            text,
            text_size: self.text_size(n),
            color: text_color,
            background: self.res.color(self.attr(n, "background")),
            align,
            padding,
        });
        if !is_container(&n.tag) {
            return;
        }
        let [l, t, r, b] = padding;
        let inner = Rect::from_min_max(rect.min + vec2(l, t), (rect.max - vec2(r, b)).max(rect.min + vec2(l, t)));
        let children: Vec<&Node> = n.children.iter().filter(|c| self.attr(c, "visibility") != "gone").collect();
        match n.tag.as_str() {
            "LinearLayout" | "RadioGroup" => self.place_linear(n, &children, inner),
            _ => self.place_free(n, &children, inner),
        }
    }

    fn place_linear(&mut self, n: &Node, children: &[&Node], inner: Rect) {
        let horizontal = self.horizontal(n);
        let main = |v: Vec2| if horizontal { v.x } else { v.y };
        let items: Vec<_> = children
            .iter()
            .map(|c| {
                let margin = self.edges(c, "layout_margin");
                let max = vec2((inner.width() - margin[0] - margin[2]).max(0.0), (inner.height() - margin[1] - margin[3]).max(0.0));
                let weight = self.attr(c, "layout_weight").parse::<f32>().unwrap_or(0.0);
                let mut size = self.size(c, max);
                // Com peso, `match_parent` no eixo principal não toma tudo antes dos irmãos.
                let along = if horizontal { "layout_width" } else { "layout_height" };
                if weight > 0.0 && matches!(self.spec(c, along), Spec::Match) {
                    if horizontal { size.x = 0.0 } else { size.y = 0.0 }
                }
                (margin, size, weight)
            })
            .collect();
        let used: f32 = items.iter().map(|(m, s, _)| main(*s) + if horizontal { m[0] + m[2] } else { m[1] + m[3] }).sum();
        let weights: f32 = items.iter().map(|i| i.2).sum();
        let left = (main(inner.size()) - used).max(0.0);
        let (px, py) = Self::gravity(self.attr(n, "gravity"));
        let start = if weights > 0.0 { 0.0 } else { left * if horizontal { px } else { py }.unwrap_or(0.0) };
        let mut at = start;
        for (c, (margin, mut size, weight)) in children.iter().zip(items) {
            if weight > 0.0 {
                let extra = left * weight / weights;
                if horizontal { size.x += extra } else { size.y += extra }
            }
            let (gx, gy) = Self::gravity(self.attr(c, "layout_gravity"));
            let pos = if horizontal {
                let free = inner.height() - size.y - margin[1] - margin[3];
                pos2(inner.left() + at + margin[0], inner.top() + margin[1] + free * gy.or(py).unwrap_or(0.0))
            } else {
                let free = inner.width() - size.x - margin[0] - margin[2];
                pos2(inner.left() + margin[0] + free * gx.or(px).unwrap_or(0.0), inner.top() + at + margin[1])
            };
            at += main(size) + if horizontal { margin[0] + margin[2] } else { margin[1] + margin[3] };
            self.place(c, Rect::from_min_size(pos, size));
        }
    }

    /// Frame, Relative, Constraint e `ScrollView`: cada filho na sua posição, com o que dá para entender dos
    /// atributos.
    fn place_free(&mut self, n: &Node, children: &[&Node], inner: Rect) {
        let scroll = n.tag == "ScrollView";
        let (px, py) = Self::gravity(self.attr(n, "gravity"));
        let mut placed: HashMap<String, Rect> = HashMap::new();
        let id = |value: &str| value.rsplit('/').next().unwrap_or_default().to_owned();
        for c in children {
            let m = self.edges(c, "layout_margin");
            let area = Rect::from_min_max(inner.min + vec2(m[0], m[1]), (inner.max - vec2(m[2], m[3])).max(inner.min + vec2(m[0], m[1])));
            let mut size = self.size(c, vec2(area.width(), if scroll { UNBOUNDED } else { area.height() }));
            let has = |name: &str| !self.attr(c, name).is_empty();
            let yes = |name: &str| self.attr(c, name) == "true";
            let (start, end) = (
                has("layout_constraintStart_toStartOf") || has("layout_constraintLeft_toLeftOf"),
                has("layout_constraintEnd_toEndOf") || has("layout_constraintRight_toRightOf"),
            );
            let (top, bottom) = (has("layout_constraintTop_toTopOf"), has("layout_constraintBottom_toBottomOf"));
            let (mut gx, mut gy) = Self::gravity(self.attr(c, "layout_gravity"));
            gx = gx.or(px);
            gy = gy.or(py);
            if yes("layout_centerInParent") || yes("layout_centerHorizontal") || (start && end) {
                gx = Some(0.5);
            } else if yes("layout_alignParentEnd") || yes("layout_alignParentRight") || end {
                gx = Some(1.0);
            }
            if yes("layout_centerInParent") || yes("layout_centerVertical") || (top && bottom) {
                gy = Some(0.5);
            } else if yes("layout_alignParentBottom") || bottom {
                gy = Some(1.0);
            }
            // `0dp` entre duas âncoras: estica de uma à outra.
            if start && end && matches!(self.spec(c, "layout_width"), Spec::Exact(v) if v == 0.0) {
                size.x = area.width();
            }
            let mut pos = pos2(area.left() + (area.width() - size.x) * gx.unwrap_or(0.0), area.top() + (area.height() - size.y) * gy.unwrap_or(0.0));
            let other = |names: [&str; 2]| names.iter().find_map(|a| placed.get(&id(self.attr(c, a))).filter(|_| has(a)));
            if let Some(above) = other(["layout_below", "layout_constraintTop_toBottomOf"]) {
                pos.y = above.bottom() + m[1];
            }
            if let Some(left) = other(["layout_toEndOf", "layout_constraintStart_toEndOf"]) {
                pos.x = left.right() + m[0];
            }
            let rect = Rect::from_min_size(pos, size);
            if has("id") {
                placed.insert(id(self.attr(c, "id")), rect);
            }
            self.place(c, rect);
        }
    }
}

/// As formas da tela, na ordem de desenho.
pub fn layout<'a>(root: &Node, res: &'a Resources, measure: &'a Measure<'a>) -> Vec<Shape> {
    let mut l = Layout { res, measure, out: Vec::new() };
    let size = l.size(root, SCREEN);
    l.place(root, Rect::from_min_size(Pos2::ZERO, size));
    l.out
}

fn draw(painter: &egui::Painter, shape: &Shape, origin: Pos2, scale: f32) {
    let rect = Rect::from_min_size(origin + shape.rect.min.to_vec2() * scale, shape.rect.size() * scale);
    let line = Stroke::new(1.0, HINT);
    let round = |r: f32| CornerRadius::same((r * scale) as u8);
    let fill = |color| painter.rect_filled(rect, round(if shape.tag == "Button" { 4.0 } else { 0.0 }), color);
    match (shape.background, shape.tag.as_str()) {
        (Some(color), _) => _ = fill(color),
        (None, "Button") => _ = fill(ACCENT),
        _ => {}
    }
    let [l, t, r, b] = shape.padding.map(|v| v * scale);
    let mut area = Rect::from_min_max(rect.min + vec2(l, t), rect.max - vec2(r, b));
    let middle = pos2(rect.left() + 12.0 * scale, rect.center().y);
    match shape.tag.as_str() {
        "EditText" => _ = painter.hline(rect.x_range(), rect.bottom() - 8.0 * scale, line),
        "CheckBox" => {
            painter.rect_stroke(Rect::from_center_size(middle, Vec2::splat(18.0 * scale)), round(2.0), line, StrokeKind::Inside);
            area.min.x += 32.0 * scale;
        }
        "RadioButton" => {
            painter.circle_stroke(middle, 9.0 * scale, line);
            area.min.x += 32.0 * scale;
        }
        "Switch" | "SwitchCompat" => {
            let track = Rect::from_center_size(pos2(rect.right() - 20.0 * scale, rect.center().y), vec2(34.0, 14.0) * scale);
            painter.rect_filled(track, round(7.0), HINT);
            painter.circle_filled(track.left_center() + vec2(7.0 * scale, 0.0), 10.0 * scale, Color32::from_gray(0xd8));
        }
        "ImageView" | "ImageButton" => {
            painter.rect_filled(rect, round(2.0), Color32::from_gray(0xdd));
            painter.line_segment([rect.left_bottom(), rect.center_top()], line);
            painter.line_segment([rect.center_top(), rect.right_bottom()], line);
        }
        "ProgressBar" => _ = painter.circle_stroke(rect.center(), rect.size().min_elem() * 0.35, Stroke::new(3.0 * scale, ACCENT)),
        "SeekBar" => {
            painter.hline(rect.x_range(), rect.center().y, line);
            painter.circle_filled(rect.center(), 8.0 * scale, ACCENT);
        }
        "TextView" | "Button" | "View" | "Space" => {}
        tag if !is_container(tag) => {
            painter.rect_stroke(rect, round(2.0), line, StrokeKind::Inside);
            painter.text(rect.center(), Align2::CENTER_CENTER, tag, FontId::proportional(12.0 * scale), HINT);
        }
        _ => {}
    }
    if !shape.text.is_empty() {
        let galley = painter.layout(shape.text.clone(), FontId::proportional(shape.text_size * scale), shape.color, area.width() + 1.0);
        let at = shape.align.align_size_within_rect(galley.size(), area).min;
        painter.galley(at, galley, shape.color);
    }
}

/// O painel: relê os recursos de vez em quando e desenha o XML que está no editor, salvo ou não.
#[derive(Default)]
pub struct Preview {
    res: Resources,
    loaded: Option<(PathBuf, Instant)>,
}

impl Preview {
    pub fn ui(&mut self, ui: &mut egui::Ui, file: &Path, xml: &str) {
        let res = file.parent().and_then(Path::parent).unwrap_or(file).to_owned();
        if self.loaded.as_ref().is_none_or(|(p, at)| *p != res || at.elapsed() > Duration::from_secs(2)) {
            self.res = Resources::load(&res);
            self.loaded = Some((res, Instant::now()));
        }
        let root = match parse(xml) {
            Ok(root) => root,
            Err(e) => {
                ui.colored_label(ERROR, format!("O XML ainda não está completo: {e}"));
                return;
            }
        };
        ui.label(RichText::new("Aproximação: confira no celular.").small().color(MUTED));
        let free = ui.available_size();
        let scale = (free.x / SCREEN.x).min(free.y / SCREEN.y).max(0.2);
        let (screen, _) = ui.allocate_exact_size(SCREEN * scale, egui::Sense::hover());
        let painter = ui.painter_at(screen);
        painter.rect_filled(screen, CornerRadius::same(12), Color32::from_rgb(0xfa, 0xfa, 0xfa));
        let fonts = painter.clone();
        let measure = move |text: &str, size: f32, width: f32| {
            fonts.layout(text.to_owned(), FontId::proportional(size), INK, width.max(1.0)).size().ceil()
        };
        for shape in layout(&root, &self.res, &measure) {
            draw(&painter, &shape, screen.min, scale);
        }
        painter.rect_stroke(screen, CornerRadius::same(12), Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shapes(xml: &str) -> Vec<Shape> {
        let mut res = Resources::default();
        res.0.insert("@string/ola".into(), "Olá".into());
        let root = parse(xml).expect("xml");
        layout(&root, &res, &|text, size, _| vec2(text.chars().count() as f32 * size / 2.0, size))
    }

    #[test]
    fn linear_layout_stacks_and_shares_the_space_by_weight() {
        let out = shapes(
            r#"<LinearLayout xmlns:android="http://schemas.android.com/apk/res/android" android:orientation="vertical"
                 android:layout_width="match_parent" android:layout_height="match_parent" android:padding="16dp">
                 <TextView android:layout_width="wrap_content" android:layout_height="20dp" android:text="@string/ola"
                     android:layout_gravity="center_horizontal" />
                 <View android:layout_width="match_parent" android:layout_height="0dp" android:layout_weight="1" />
                 <Button android:layout_width="match_parent" android:layout_height="wrap_content" android:text="Ok" />
                 <TextView android:visibility="gone" android:text="sumiu" />
               </LinearLayout>"#,
        );
        let tags: Vec<&str> = out.iter().map(|s| s.tag.as_str()).collect();
        assert_eq!(tags, ["LinearLayout", "TextView", "View", "Button"]);
        assert_eq!(out[1].text, "Olá");
        assert_eq!(out[1].rect.center().x, SCREEN.x / 2.0);
        assert_eq!(out[1].rect.top(), 16.0);
        assert_eq!(out[3].rect.width(), SCREEN.x - 32.0);
        assert_eq!(out[3].rect.bottom(), SCREEN.y - 16.0, "o peso empurra o botão para o fim");
    }

    #[test]
    fn constraint_and_relative_attributes_position_children() {
        let out = shapes(
            r#"<ConstraintLayout xmlns:android="a" xmlns:app="b" android:layout_width="match_parent" android:layout_height="match_parent">
                 <TextView android:id="@+id/t" android:layout_width="100dp" android:layout_height="20dp"
                     app:layout_constraintStart_toStartOf="parent" app:layout_constraintEnd_toEndOf="parent" />
                 <Button android:layout_width="100dp" android:layout_height="50dp" android:layout_marginTop="8dp"
                     app:layout_constraintTop_toBottomOf="@id/t" />
               </ConstraintLayout>"#,
        );
        assert_eq!(out[1].rect.left(), 130.0);
        assert_eq!(out[2].rect.top(), 28.0);
    }

    #[test]
    fn colors_and_layout_files_are_recognized() {
        let res = Resources::default();
        assert_eq!(res.color("#f00"), Some(Color32::RED));
        assert_eq!(res.color("#FF0000FF"), Some(Color32::BLUE));
        assert_eq!(res.color("?attr/x"), None);
        assert!(is_layout(Path::new("app/src/main/res/layout-land/main.xml")));
        assert!(!is_layout(Path::new("app/src/main/res/values/strings.xml")));
    }
}
