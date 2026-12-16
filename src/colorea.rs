//! Colores de JSON y XML (cuerpo, respuesta, textos): claves, cadenas, números,
//! literales y signos; etiquetas, atributos, valores y comentarios; y las
//! `{{variables}}` resaltadas. Sin estado entre líneas salvo lo necesario; el
//! resultado se guarda en una caché de egui (no se recalcula en cada fotograma).

use eframe::egui::cache::{ComputerMut, FrameCache};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    Json,
    Xml,
    Plain,
}

/// Lenguaje por el primer carácter útil (`{`/`[` = JSON, `<` = XML).
pub fn detect(text: &str) -> Lang {
    match text.trim_start().chars().next() {
        Some('{' | '[') => Lang::Json,
        Some('<') => Lang::Xml,
        _ => Lang::Plain,
    }
}

#[derive(Clone, Copy)]
enum K {
    Plain,
    Key,
    Str,
    Num,
    Lit,
    Punct,
    Tag,
    Attr,
    Comment,
    Var,
}

fn color(k: K, dark: bool, plain: Color32) -> Color32 {
    let c = |l: u32, d: u32| {
        let v = if dark { d } else { l };
        Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    };
    match k {
        K::Plain => plain,
        K::Key => c(0x1d4ed8, 0x93c5fd),     // azul
        K::Str => c(0x15803d, 0x86efac),     // verde
        K::Num => c(0xc2410c, 0xfdba74),     // naranja
        K::Lit => c(0x7e22ce, 0xd8b4fe),     // morado
        K::Punct => c(0x71717a, 0xa1a1aa),   // gris
        K::Tag => c(0x1d4ed8, 0x93c5fd),     // azul
        K::Attr => c(0xb45309, 0xfcd34d),    // ámbar
        K::Comment => c(0x71717a, 0x8b8b94), // gris
        K::Var => c(0xdb2777, 0xf472b6),     // rosa
    }
}

/// Partes (rango de bytes, tipo) de `text`.
fn tokens(text: &str, lang: Lang) -> Vec<(usize, usize, K)> {
    let mut out: Vec<(usize, usize, K)> = Vec::new();
    // Un trozo con las {{variables}} aparte.
    fn push(out: &mut Vec<(usize, usize, K)>, text: &str, a: usize, b: usize, k: K) {
        let mut i = a;
        while i < b {
            match text[i..b].find("{{") {
                Some(p) => {
                    let s = i + p;
                    let e = text[s..b].find("}}").map_or(b, |q| s + q + 2);
                    if s > i {
                        out.push((i, s, k));
                    }
                    out.push((s, e, K::Var));
                    i = e;
                }
                None => {
                    out.push((i, b, k));
                    break;
                }
            }
        }
    }
    let bytes = text.as_bytes();
    let n = bytes.len();
    let mut i = 0;
    match lang {
        Lang::Plain => push(&mut out, text, 0, n, K::Plain),
        Lang::Json => {
            while i < n {
                let c = bytes[i];
                if c == b'"' {
                    let mut j = i + 1;
                    while j < n && bytes[j] != b'"' {
                        j += if bytes[j] == b'\\' { 2 } else { 1 };
                    }
                    let mut e = (j + 1).min(n);
                    // Un escape mal formado no puede dejar el corte en medio de un carácter.
                    while e < n && !text.is_char_boundary(e) {
                        e += 1;
                    }
                    // ¿Clave? (lo siguiente que no es espacio es «:»)
                    let key = text[e..].trim_start().starts_with(':');
                    push(&mut out, text, i, e, if key { K::Key } else { K::Str });
                    i = e;
                } else if c == b'-' || c.is_ascii_digit() {
                    let mut j = i + 1;
                    while j < n && (bytes[j].is_ascii_digit() || matches!(bytes[j], b'.' | b'e' | b'E' | b'+' | b'-')) {
                        j += 1;
                    }
                    out.push((i, j, K::Num));
                    i = j;
                } else if c.is_ascii_alphabetic() {
                    let mut j = i + 1;
                    while j < n && bytes[j].is_ascii_alphanumeric() {
                        j += 1;
                    }
                    out.push((i, j, K::Lit));
                    i = j;
                } else if c == b'{' && bytes.get(i + 1) == Some(&b'{') {
                    // {{variable}} suelta (sin comillas).
                    let e = text[i..].find("}}").map_or(n, |q| i + q + 2);
                    out.push((i, e, K::Var));
                    i = e;
                } else {
                    let mut j = i + 1;
                    while j < n && !text.is_char_boundary(j) {
                        j += 1;
                    }
                    out.push((i, j, if c.is_ascii_whitespace() { K::Plain } else { K::Punct }));
                    i = j;
                }
            }
        }
        Lang::Xml => {
            while i < n {
                if text[i..].starts_with("<!--") {
                    let e = text[i..].find("-->").map_or(n, |q| i + q + 3);
                    out.push((i, e, K::Comment));
                    i = e;
                } else if bytes[i] == b'<' {
                    // Etiqueta: nombre, atributos y valores.
                    let end = text[i..].find('>').map_or(n, |q| i + q + 1);
                    let mut j = i + 1;
                    while j < end && matches!(bytes[j], b'/' | b'?' | b'!') {
                        j += 1;
                    }
                    let mut k = j;
                    while k < end && !bytes[k].is_ascii_whitespace() && !matches!(bytes[k], b'>' | b'/') {
                        k += 1;
                    }
                    out.push((i, k, K::Tag));
                    let mut p = k;
                    while p < end {
                        let c = bytes[p];
                        if c == b'"' || c == b'\'' {
                            let q = text[p + 1..end].find(c as char).map_or(end, |x| p + 1 + x + 1);
                            push(&mut out, text, p, q, K::Str);
                            p = q;
                        } else if c.is_ascii_whitespace() {
                            let mut q = p + 1;
                            while q < end && bytes[q].is_ascii_whitespace() {
                                q += 1;
                            }
                            out.push((p, q, K::Plain));
                            p = q;
                        } else if matches!(c, b'=' | b'/' | b'>' | b'?') {
                            out.push((p, p + 1, if c == b'=' { K::Punct } else { K::Tag }));
                            p += 1;
                        } else {
                            let mut q = p + 1;
                            while q < end && !bytes[q].is_ascii_whitespace() && !matches!(bytes[q], b'=' | b'>' | b'/') {
                                q += 1;
                            }
                            out.push((p, q, K::Attr));
                            p = q;
                        }
                    }
                    i = end;
                } else {
                    let e = text[i..].find('<').map_or(n, |q| i + q);
                    push(&mut out, text, i, e, K::Plain);
                    i = e;
                }
            }
        }
    }
    out
}

/// Texto con colores, listo para maquetar.
pub fn job(text: &str, lang: Lang, font: FontId, dark: bool, plain: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (a, b, k) in tokens(text, lang) {
        if a >= b || !text.is_char_boundary(a) || !text.is_char_boundary(b.min(text.len())) {
            continue;
        }
        let mut f = TextFormat { font_id: font.clone(), color: color(k, dark, plain), ..Default::default() };
        if matches!(k, K::Comment) {
            f.italics = true;
        }
        job.append(&text[a..b.min(text.len())], 0.0, f);
    }
    job
}

#[derive(Default)]
struct Colorea;

impl ComputerMut<(&str, Lang, bool, Color32, u32), LayoutJob> for Colorea {
    fn compute(&mut self, (text, lang, dark, plain, size): (&str, Lang, bool, Color32, u32)) -> LayoutJob {
        job(text, lang, FontId::monospace(size as f32 / 10.0), dark, plain)
    }
}

/// `layouter` para un `TextEdit`: colores según `lang` (cacheados mientras no cambie el texto).
pub fn layout(ui: &Ui, text: &str, lang: Lang, wrap: f32) -> std::sync::Arc<eframe::egui::Galley> {
    let font = eframe::egui::TextStyle::Monospace.resolve(ui.style());
    let dark = ui.visuals().dark_mode;
    let plain = ui.visuals().text_color();
    let size = (font.size * 10.0) as u32;
    let mut job = ui.ctx().memory_mut(|m| m.caches.cache::<FrameCache<LayoutJob, Colorea>>().get((text, lang, dark, plain, size)).clone());
    job.wrap.max_width = wrap;
    ui.fonts_mut(|f| f.layout_job(job))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str, lang: Lang) -> Vec<(String, &'static str)> {
        tokens(text, lang)
            .into_iter()
            .filter(|(a, b, _)| a < b)
            .map(|(a, b, k)| {
                let n = match k {
                    K::Plain => "plano",
                    K::Key => "clave",
                    K::Str => "cadena",
                    K::Num => "número",
                    K::Lit => "literal",
                    K::Punct => "signo",
                    K::Tag => "etiqueta",
                    K::Attr => "atributo",
                    K::Comment => "comentario",
                    K::Var => "variable",
                };
                (text[a..b].to_string(), n)
            })
            .filter(|(t, _)| !t.trim().is_empty())
            .collect()
    }

    #[test]
    fn json() {
        let k = kinds(r#"{"id": 42, "ok": true, "doc": "{{$base64(xml)}}", "n": -1.5e3}"#, Lang::Json);
        assert!(k.contains(&("\"id\"".into(), "clave")));
        assert!(k.contains(&("42".into(), "número")));
        assert!(k.contains(&("true".into(), "literal")));
        assert!(k.contains(&("{{$base64(xml)}}".into(), "variable")));
        assert!(k.contains(&("-1.5e3".into(), "número")));
        assert_eq!(detect("  [1]"), Lang::Json);
    }

    #[test]
    fn xml() {
        let k = kinds(r#"<!-- c --><a id="{{folio}}" x='1'>ñ<b/></a>"#, Lang::Xml);
        assert!(k.contains(&("<!-- c -->".into(), "comentario")));
        assert!(k.contains(&("<a".into(), "etiqueta")));
        assert!(k.contains(&("id".into(), "atributo")));
        assert!(k.contains(&("{{folio}}".into(), "variable")));
        assert!(k.contains(&("'1'".into(), "cadena")));
        assert!(k.contains(&("ñ".into(), "plano")));
        // Todo el texto queda cubierto, sin cortar caracteres de varios bytes.
        let t = r#"<a b="ñ">é{{v}}</a>"#;
        let joined: String = tokens(t, Lang::Xml).iter().map(|(a, b, _)| &t[*a..*b]).collect();
        assert_eq!(joined, t);
    }
}
