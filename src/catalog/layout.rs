//! Wallpaper Engine 2.9 "Layout" settings entries.
//!
//! A wallpaper's `project.json` (`general.properties`) can hold entries that
//! are only there to structure the settings list: titles, text boxes
//! (`type: "text"`, optionally with an `alerttype` colour), dividers, images
//! and collapsible groups (`group` / `groupend`). They carry no value, so
//! they must be drawn by the UI and must never be sent to a renderer as a
//! user property.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutKind {
    Title,
    Text,
    Divider,
    Image,
    Group,
    GroupEnd,
}

impl LayoutKind {
    pub fn from_type(ty: &str) -> Option<Self> {
        match ty.to_ascii_lowercase().as_str() {
            "title" => Some(Self::Title),
            // `text` has always been a label-only description.
            "text" => Some(Self::Text),
            "divider" => Some(Self::Divider),
            "image" => Some(Self::Image),
            "group" => Some(Self::Group),
            "groupend" => Some(Self::GroupEnd),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Text => "text",
            Self::Divider => "divider",
            Self::Image => "image",
            Self::Group => "group",
            Self::GroupEnd => "groupend",
        }
    }
}

pub fn is_layout_type(ty: &str) -> bool {
    LayoutKind::from_type(ty).is_some()
}

fn schema_object(schema: &str) -> Option<serde_json::Map<String, serde_json::Value>> {
    let schema = schema.trim();
    if schema.is_empty() {
        return None;
    }
    match serde_json::from_str::<serde_json::Value>(schema).ok()? {
        serde_json::Value::Object(map) => Some(map),
        _ => None,
    }
}

fn prop_kind(prop: &serde_json::Value) -> Option<LayoutKind> {
    LayoutKind::from_type(prop.get("type")?.as_str()?)
}

/// Keys of the schema's layout entries.
pub fn layout_property_keys(schema: &str) -> HashSet<String> {
    schema_object(schema)
        .map(|map| {
            map.into_iter()
                .filter(|(_, prop)| prop_kind(prop).is_some())
                .map(|(key, _)| key)
                .collect()
        })
        .unwrap_or_default()
}

/// Drops layout entries from a key to value map bound for a renderer.
pub fn strip_layout_properties(
    mut map: HashMap<String, String>,
    schema: &str,
) -> HashMap<String, String> {
    if map.is_empty() {
        return map;
    }
    for key in layout_property_keys(schema) {
        map.remove(&key);
    }
    map
}

const STYLE_CLOSE: &str = "</style>";

/// Removes the HTML prefix the Wallpaper Engine plugin puts in front of every
/// property title.
pub fn strip_style_prefix(text: &str) -> &str {
    let trimmed = text.trim_start();
    if trimmed.starts_with("<style>") {
        if let Some(end) = trimmed.find(STYLE_CLOSE) {
            return trimmed[end + STYLE_CLOSE.len()..].trim_start_matches('\n');
        }
    }
    text
}

fn push_escaped(out: &mut String, c: char) {
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        _ => out.push(c),
    }
}

fn safe_link(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    let scheme_ok = ["http://", "https://", "mailto:", "steam://"]
        .iter()
        .any(|scheme| lower.starts_with(scheme));
    if scheme_ok {
        Some(url.to_string())
    } else if lower.starts_with("www.") {
        Some(format!("https://{url}"))
    } else {
        None
    }
}

fn find_seq(chars: &[char], from: usize, pat: &[char]) -> Option<usize> {
    (from..chars.len().saturating_sub(pat.len() - 1)).find(|&i| chars[i..].starts_with(pat))
}

/// Closing single `*` of an italic span: not part of a `**` pair.
fn find_italic_end(chars: &[char], from: usize) -> Option<usize> {
    let mut i = from;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            '*' if chars.get(i + 1) == Some(&'*') => {
                // A bold span inside the italic one: skip it whole.
                match find_seq(chars, i + 2, &['*', '*']) {
                    Some(end) => i = end + 2,
                    None => return None,
                }
            }
            '*' => return (i > from).then_some(i),
            _ => i += 1,
        }
    }
    None
}

/// Closing `**` of a bold span; in a run of three or more stars the last two
/// close it, so `**bold *both***` nests correctly.
fn find_bold_end(chars: &[char], from: usize) -> Option<usize> {
    let mut end = find_seq(chars, from, &['*', '*'])?;
    while chars.get(end + 2) == Some(&'*') {
        end += 1;
    }
    Some(end)
}

/// Matching `)` for a link target, allowing balanced parentheses inside.
fn find_close_paren(chars: &[char], from: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, &c) in chars.iter().enumerate().skip(from) {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(i),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

fn render_inline(chars: &[char], out: &mut String) {
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' if matches!(chars.get(i + 1), Some('*' | '~' | '[' | ']' | '\\')) => {
                push_escaped(out, chars[i + 1]);
                i += 2;
            }
            '\n' => {
                out.push_str("<br/>");
                i += 1;
            }
            '[' => {
                if let Some(close) = find_seq(chars, i + 1, &[']', '(']) {
                    if let Some(end) = find_close_paren(chars, close + 2) {
                        let label = &chars[i + 1..close];
                        let url: String = chars[close + 2..end].iter().collect();
                        match safe_link(&url) {
                            Some(url) => {
                                out.push_str("<a href=\"");
                                url.chars().for_each(|c| push_escaped(out, c));
                                out.push_str("\">");
                                render_inline(label, out);
                                out.push_str("</a>");
                            }
                            None => render_inline(label, out),
                        }
                        i = end + 1;
                        continue;
                    }
                }
                out.push('[');
                i += 1;
            }
            '*' if chars.get(i + 1) == Some(&'*') => {
                match find_bold_end(chars, i + 2).filter(|&end| end > i + 2) {
                    Some(end) => {
                        out.push_str("<b>");
                        render_inline(&chars[i + 2..end], out);
                        out.push_str("</b>");
                        i = end + 2;
                    }
                    None => {
                        out.push_str("**");
                        i += 2;
                    }
                }
            }
            '~' if chars.get(i + 1) == Some(&'~') => {
                match find_seq(chars, i + 2, &['~', '~']).filter(|&end| end > i + 2) {
                    Some(end) => {
                        out.push_str("<s>");
                        render_inline(&chars[i + 2..end], out);
                        out.push_str("</s>");
                        i = end + 2;
                    }
                    None => {
                        out.push_str("~~");
                        i += 2;
                    }
                }
            }
            '*' => match find_italic_end(chars, i + 1) {
                Some(end) => {
                    out.push_str("<i>");
                    render_inline(&chars[i + 1..end], out);
                    out.push_str("</i>");
                    i = end + 1;
                }
                None => {
                    out.push('*');
                    i += 1;
                }
            },
            _ => {
                push_escaped(out, c);
                i += 1;
            }
        }
    }
}

/// Converts the Markdown subset Wallpaper Engine supports (`**bold**`,
/// `*italic*`, `~~strikethrough~~`, `[label](url)`) to Qt rich text.
pub fn markdown_to_html(src: &str) -> String {
    let chars: Vec<char> = src.replace("\r\n", "\n").chars().collect();
    let mut out = String::with_capacity(src.len() + 16);
    render_inline(&chars, &mut out);
    out
}

fn parse_color(value: &serde_json::Value) -> Option<String> {
    let parts: Vec<f64> = match value {
        serde_json::Value::String(s) => {
            let s = s.trim();
            if let Some(hex) = s.strip_prefix('#') {
                if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Some(format!("#{}", hex.to_ascii_lowercase()));
                }
                return None;
            }
            s.split_whitespace()
                .map(|p| p.parse::<f64>().ok())
                .collect::<Option<_>>()?
        }
        serde_json::Value::Array(a) => a.iter().map(|v| v.as_f64()).collect::<Option<_>>()?,
        _ => return None,
    };
    if parts.len() < 3 || parts.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(format!(
        "#{:02x}{:02x}{:02x}",
        byte(parts[0]),
        byte(parts[1]),
        byte(parts[2])
    ))
}

const IMAGE_EXTENSIONS: &[&str] = &["png", "apng", "jpg", "jpeg", "gif", "webp", "avif"];
const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;

fn resolve_image(rel: &str, base_dir: Option<&Path>) -> Option<String> {
    let base = base_dir?.canonicalize().ok()?;
    let rel = Path::new(rel.trim());
    if rel.as_os_str().is_empty() || rel.is_absolute() {
        return None;
    }
    let full = base.join(rel).canonicalize().ok()?;
    if !full.starts_with(&base) {
        return None;
    }
    let ext = full.extension()?.to_str()?.to_ascii_lowercase();
    if !IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        return None;
    }
    let meta = std::fs::metadata(&full).ok()?;
    if !meta.is_file() || meta.len() > MAX_IMAGE_BYTES {
        return None;
    }
    Some(full.to_string_lossy().into_owned())
}

fn annotate_prop(
    kind: LayoutKind,
    prop: &mut serde_json::Map<String, serde_json::Value>,
    base_dir: Option<&Path>,
) {
    use serde_json::Value;
    let str_field = |prop: &serde_json::Map<String, Value>, name: &str| {
        prop.get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    prop.insert("layout".into(), kind.as_str().into());
    match kind {
        LayoutKind::Title | LayoutKind::Text | LayoutKind::Group => {
            let text = str_field(prop, "text");
            prop.insert(
                "html".into(),
                markdown_to_html(strip_style_prefix(&text)).into(),
            );
            if kind == LayoutKind::Text {
                let alert = str_field(prop, "alerttype").to_ascii_lowercase();
                let alert = if ["success", "info", "warning", "danger"].contains(&alert.as_str()) {
                    alert
                } else {
                    String::new()
                };
                prop.insert("alerttype".into(), alert.into());
            }
        }
        LayoutKind::Divider => {
            let style = str_field(prop, "style").to_ascii_lowercase();
            let style = if style.is_empty() { "fade".into() } else { style };
            prop.insert("style".into(), style.into());
            match prop.get("hue").and_then(Value::as_f64).filter(|h| h.is_finite()) {
                Some(hue) => {
                    prop.insert("hue".into(), hue.clamp(0.0, 1.0).into());
                }
                None => {
                    prop.remove("hue");
                }
            }
            if let Some(color) = prop.get("color").and_then(parse_color) {
                prop.insert("divider_color".into(), color.into());
            }
        }
        LayoutKind::Image => {
            let path = resolve_image(&str_field(prop, "image"), base_dir).unwrap_or_default();
            prop.insert("image_path".into(), path.into());
            let align = if str_field(prop, "alignment")
                .to_ascii_lowercase()
                .contains("fit")
            {
                "fit"
            } else {
                "center"
            };
            prop.insert("alignment".into(), align.into());
            let link = str_field(prop, "url");
            let lower = link.trim().to_ascii_lowercase();
            let link = if ["http://", "https://", "mailto:"]
                .iter()
                .any(|s| lower.starts_with(s))
                && !link.chars().any(|c| c.is_whitespace() || c.is_control())
            {
                link.trim().to_string()
            } else {
                String::new()
            };
            prop.insert("link".into(), link.into());
        }
        LayoutKind::GroupEnd => {}
    }
}

/// Adds the fields the UI draws from to each layout entry of a property
/// schema: `layout`, `html`, `alerttype`, `style`, `hue`, `image_path`, ...
pub fn annotate_layout_schema(schema: &str, base_dir: Option<&Path>) -> String {
    let Some(mut map) = schema_object(schema) else {
        return schema.to_string();
    };
    for prop in map.values_mut() {
        let Some(kind) = prop_kind(prop) else {
            continue;
        };
        if let Some(obj) = prop.as_object_mut() {
            annotate_prop(kind, obj, base_dir);
        }
    }
    serde_json::to_string(&map).unwrap_or_else(|_| schema.to_string())
}

/// Directory holding the wallpaper's files (the resource is either the
/// directory itself or a file inside it).
pub fn wallpaper_base_dir(resource: &str) -> Option<PathBuf> {
    let path = Path::new(resource.strip_prefix("file://").unwrap_or(resource));
    if path.as_os_str().is_empty() {
        return None;
    }
    if path.is_dir() {
        Some(path.to_path_buf())
    } else {
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn annotated(schema: &str) -> Value {
        serde_json::from_str(&annotate_layout_schema(schema, None)).unwrap()
    }

    #[test]
    fn recognises_every_layout_type() {
        for (ty, kind) in [
            ("title", LayoutKind::Title),
            ("text", LayoutKind::Text),
            ("divider", LayoutKind::Divider),
            ("image", LayoutKind::Image),
            ("group", LayoutKind::Group),
            ("groupend", LayoutKind::GroupEnd),
            ("DIVIDER", LayoutKind::Divider),
        ] {
            assert_eq!(LayoutKind::from_type(ty), Some(kind), "{ty}");
            assert!(is_layout_type(ty));
        }
        for ty in ["bool", "slider", "color", "combo", "textinput", "file", ""] {
            assert_eq!(LayoutKind::from_type(ty), None, "{ty}");
        }
        assert_eq!(LayoutKind::GroupEnd.as_str(), "groupend");
        assert_eq!(LayoutKind::Divider.as_str(), "divider");
    }

    #[test]
    fn markdown_supports_bold_italic_strike_and_links() {
        assert_eq!(markdown_to_html("a **b** c"), "a <b>b</b> c");
        assert_eq!(markdown_to_html("a *b* c"), "a <i>b</i> c");
        assert_eq!(markdown_to_html("a ~~b~~ c"), "a <s>b</s> c");
        assert_eq!(
            markdown_to_html("**bold *both***"),
            "<b>bold <i>both</i></b>"
        );
        assert_eq!(
            markdown_to_html("[WE](https://example.com/a?x=1&y=2)"),
            "<a href=\"https://example.com/a?x=1&amp;y=2\">WE</a>"
        );
        assert_eq!(
            markdown_to_html("[WE](www.wallpaperengine.io)"),
            "<a href=\"https://www.wallpaperengine.io\">WE</a>"
        );
        assert_eq!(
            markdown_to_html("[mail](mailto:a@b.c)"),
            "<a href=\"mailto:a@b.c\">mail</a>"
        );
        assert_eq!(markdown_to_html("L U R\nD R L"), "L U R<br/>D R L");
    }

    #[test]
    fn markdown_escapes_html_and_rejects_unsafe_links() {
        assert_eq!(
            markdown_to_html("<script>x</script> & \"q\""),
            "&lt;script&gt;x&lt;/script&gt; &amp; &quot;q&quot;"
        );
        assert_eq!(markdown_to_html("[x](javascript:alert(1))"), "x");
        assert_eq!(markdown_to_html("[x](file:///etc/passwd)"), "x");
    }

    #[test]
    fn markdown_leaves_unmatched_markers_alone() {
        assert_eq!(markdown_to_html("2 * 3 = 6"), "2 * 3 = 6");
        assert_eq!(markdown_to_html("**open"), "**open");
        assert_eq!(markdown_to_html("a ~~b"), "a ~~b");
        assert_eq!(markdown_to_html("[x](nope"), "[x](nope");
        assert_eq!(markdown_to_html(r"\*not italic\*"), "*not italic*");
        assert_eq!(markdown_to_html(""), "");
    }

    #[test]
    fn strips_the_plugin_style_prefix() {
        let titled = "<style>\n  img { max-width: 100%; }\n  </style>\nAudio";
        assert_eq!(strip_style_prefix(titled), "Audio");
        assert_eq!(strip_style_prefix("Audio"), "Audio");
    }

    #[test]
    fn annotates_title_and_group() {
        let v = annotated(
            r#"{
            "clock": {"type":"title","text":"<style>\n x </style>\n**Clock**","order":1},
            "cam": {"type":"group","text":"Camera","order":2},
            "end": {"type":"groupend","order":3}
        }"#,
        );
        assert_eq!(v["clock"]["layout"], "title");
        assert_eq!(v["clock"]["html"], "<b>Clock</b>");
        assert_eq!(v["cam"]["layout"], "group");
        assert_eq!(v["cam"]["html"], "Camera");
        assert_eq!(v["end"]["layout"], "groupend");
    }

    #[test]
    fn annotates_text_boxes_with_their_colour() {
        let v = annotated(
            r#"{
            "warn": {"type":"text","alerttype":"Warning","text":"Careful *now*","order":1},
            "plain": {"type":"text","text":"Just text","order":2},
            "odd": {"type":"text","alerttype":"purple","text":"x","order":3}
        }"#,
        );
        assert_eq!(v["warn"]["layout"], "text");
        assert_eq!(v["warn"]["alerttype"], "warning");
        assert_eq!(v["warn"]["html"], "Careful <i>now</i>");
        assert_eq!(v["plain"]["alerttype"], "");
        assert_eq!(v["odd"]["alerttype"], "");
        for ty in ["success", "info", "danger"] {
            let v = annotated(&format!(
                r#"{{"k":{{"type":"text","alerttype":"{ty}","text":"x"}}}}"#
            ));
            assert_eq!(v["k"]["alerttype"], ty);
        }
    }

    #[test]
    fn annotates_dividers() {
        let v = annotated(
            r##"{
            "a": {"type":"divider","style":"wave","hue":0.55},
            "b": {"type":"divider"},
            "c": {"type":"divider","style":"notch","hue":7.0},
            "d": {"type":"divider","style":"fade","color":"1 0 0"}
        }"##,
        );
        assert_eq!(v["a"]["layout"], "divider");
        assert_eq!(v["a"]["style"], "wave");
        assert_eq!(v["a"]["hue"], 0.55);
        assert_eq!(v["b"]["style"], "fade");
        assert!(v["b"].get("hue").is_none());
        assert_eq!(v["c"]["hue"], 1.0);
        assert_eq!(v["d"]["divider_color"], "#ff0000");
    }

    #[test]
    fn resolves_images_inside_the_wallpaper_folder_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("assets")).unwrap();
        std::fs::write(dir.path().join("assets/logo.png"), b"png").unwrap();
        std::fs::write(dir.path().join("assets/notes.txt"), b"txt").unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.png"), b"png").unwrap();
        let schema = format!(
            r#"{{
            "ok": {{"type":"image","image":"assets/logo.png","alignment":"center","url":"https://example.com"}},
            "fit": {{"type":"image","image":"assets/logo.png","alignment":"fit","url":"javascript:1"}},
            "missing": {{"type":"image","image":"assets/none.png"}},
            "text": {{"type":"image","image":"assets/notes.txt"}},
            "up": {{"type":"image","image":"../{}/secret.png"}},
            "abs": {{"type":"image","image":"{}"}}
        }}"#,
            outside.path().file_name().unwrap().to_string_lossy(),
            outside.path().join("secret.png").display()
        );
        let out: Value =
            serde_json::from_str(&annotate_layout_schema(&schema, Some(dir.path()))).unwrap();
        let base = dir.path().canonicalize().unwrap();
        assert_eq!(out["ok"]["layout"], "image");
        assert_eq!(
            out["ok"]["image_path"],
            base.join("assets/logo.png").to_string_lossy().as_ref()
        );
        assert_eq!(out["ok"]["alignment"], "center");
        assert_eq!(out["ok"]["link"], "https://example.com");
        assert_eq!(out["fit"]["alignment"], "fit");
        assert_eq!(out["fit"]["link"], "");
        for k in ["missing", "text", "up", "abs"] {
            assert_eq!(out[k]["image_path"], "", "{k}");
        }
        // No folder known: nothing resolves.
        assert_eq!(annotated(&schema)["ok"]["image_path"], "");
    }

    #[test]
    fn annotation_leaves_value_properties_and_bad_input_alone() {
        let raw = r#"{"speed":{"type":"slider","value":1,"text":"Speed"}}"#;
        assert_eq!(annotated(raw)["speed"], serde_json::from_str::<Value>(raw).unwrap()["speed"]);
        assert_eq!(annotate_layout_schema("", None), "");
        assert_eq!(annotate_layout_schema("not json", None), "not json");
    }

    #[test]
    fn layout_keys_never_reach_renderers() {
        let schema = r#"{
            "speed": {"type":"slider","value":1},
            "title1": {"type":"title","text":"T"},
            "div": {"type":"divider","style":"fade","value":""},
            "pic": {"type":"image","image":"a.png","value":""},
            "note": {"type":"text","text":"hi","value":""},
            "g": {"type":"group","text":"G","value":""},
            "ge": {"type":"groupend"}
        }"#;
        let keys = layout_property_keys(schema);
        assert_eq!(
            keys,
            ["title1", "div", "pic", "note", "g", "ge"]
                .into_iter()
                .map(String::from)
                .collect()
        );
        let map = HashMap::from([
            ("speed".to_string(), "2".to_string()),
            ("div".to_string(), "".to_string()),
            ("note".to_string(), "".to_string()),
            ("unknown".to_string(), "x".to_string()),
        ]);
        let out = strip_layout_properties(map, schema);
        assert_eq!(out.len(), 2);
        assert_eq!(out["speed"], "2");
        assert_eq!(out["unknown"], "x");
        assert!(layout_property_keys("").is_empty());
        assert!(layout_property_keys("garbage").is_empty());
    }

    #[test]
    fn base_dir_is_the_resource_folder_or_its_parent() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("project.json");
        std::fs::write(&file, b"{}").unwrap();
        assert_eq!(
            wallpaper_base_dir(dir.path().to_str().unwrap()),
            Some(dir.path().to_path_buf())
        );
        assert_eq!(
            wallpaper_base_dir(file.to_str().unwrap()),
            Some(dir.path().to_path_buf())
        );
        assert_eq!(wallpaper_base_dir(""), None);
    }
}
