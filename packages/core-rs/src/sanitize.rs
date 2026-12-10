//! Nettoyage du HTML des mails entrants. Port de `packages/core/src/sanitize.ts`.
//!
//! Les corps de mail ne sont pas fiables : scripts, gestionnaires d'événements
//! et liens `javascript:` s'exécuteraient dans la WebView. Liste blanche stricte,
//! sans dépendance : tout ce qui n'est pas explicitement permis disparaît.
//! Fonctions pures, qui n'échouent jamais.

use std::collections::HashMap;
use std::fmt::Write;

use once_cell::sync::Lazy;
use regex::Regex;

use crate::js::{self, ws};

/// Balises supprimées avec tout leur contenu.
const DROP_CONTENT: &[&str] =
    &["script", "style", "iframe", "object", "svg", "math", "form", "noscript", "template", "title", "head"];

/// Balises vides ou enveloppes supprimées (leur contenu, inexistant, est gardé).
const DROP_TAGS: &[&str] = &["input", "meta", "link", "base", "embed", "source", "track", "frame"];

/// Balises conservées.
const ALLOWED: &[&str] = &[
    "p", "br", "div", "span", "a", "b", "strong", "i", "em", "u", "ul", "ol", "li", "blockquote", "pre", "code",
    "h1", "h2", "h3", "h4", "h5", "h6", "table", "thead", "tbody", "tfoot", "tr", "td", "th", "img", "hr", "small",
    "sub", "sup",
    // Balises de mise en page courantes dans les mails.
    "font", "center", "s", "strike", "del", "ins", "mark", "big", "tt", "caption", "colgroup", "col", "section",
    "article", "header", "footer", "main", "figure", "figcaption", "address", "cite", "q", "abbr", "dl", "dt", "dd",
    "picture",
];

/// Éléments sans balise fermante.
const VOID: &[&str] =
    &["br", "hr", "img", "input", "meta", "link", "base", "embed", "source", "track", "area", "col", "wbr"];

/// Attributs permis par balise, en plus de [`GLOBAL_ATTRS`].
fn tag_attrs(name: &str) -> &'static [&'static str] {
    match name {
        "a" => &["href", "title"],
        "img" => &["src", "alt", "width", "height", "border"],
        "table" => &["width", "height", "border", "cellpadding", "cellspacing", "bgcolor"],
        "td" | "th" => &["colspan", "rowspan", "width", "height", "bgcolor", "nowrap"],
        "tr" => &["bgcolor", "height"],
        "col" | "colgroup" => &["width", "span"],
        "font" => &["color", "face", "size"],
        "blockquote" => &["type", "cite"],
        "ol" => &["start", "type"],
        _ => &[],
    }
}

/// Attributs de présentation gardés sur toute balise permise. La mise en page
/// des mails dépend des styles en ligne ; `class`/`id` permettent de repérer
/// l'historique cité (`gmail_quote`, `divRplyFwdMsg` d'Outlook) pour le replier.
const GLOBAL_ATTRS: &[&str] = &["style", "class", "id", "align", "valign", "dir", "lang"];

/// Propriétés CSS jamais gardées (superpositions, anciens points d'accroche de scripts).
const BLOCKED_CSS_PROPERTIES: &[&str] = &["behavior", "-moz-binding", "position", "z-index"];

/// Attributs dont la valeur est une URL dont il faut vérifier le schéma.
const URL_ATTRS: &[&str] = &["href", "src", "action"];

static CSS_PROPERTY: Lazy<Regex> = Lazy::new(|| Regex::new(r"^-?[a-z][a-z-]*$").expect("regex propriété"));
static CSS_DANGER: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"expression\(|javascript:|vbscript:|@import|-moz-binding").expect("regex danger"));
static CSS_URL: Lazy<Regex> = Lazy::new(|| Regex::new(r"url\(([^)]*)\)").expect("regex url"));
static CSS_SAFE_URL: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"^url\(['"]?(https?:|data:image/)"#).expect("regex url sûre"));
static SPACES: Lazy<Regex> = Lazy::new(|| Regex::new(concat!(ws!(), "+")).expect("regex espaces"));
// `[^\w\s-]` de JS : `\w` y est ASCII.
static NOT_IDENTIFIER: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"[[^0-9A-Za-z_\-\s\x{FEFF}]\x{85}]").expect("regex identifiant"));
// `[^\s"'=<>`]` de JS.
static ATTR_PATTERN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r#"([[^\s\x{FEFF}"'=<>`]\x{85}]+)(?:"#,
        ws!(),
        "*=",
        ws!(),
        r#"*(?:"([^"]*)"|'([^']*)'|([[^\s\x{FEFF}"'=<>`]\x{85}]+)))?"#
    ))
    .expect("regex attributs")
});
static SELF_CLOSING: Lazy<Regex> = Lazy::new(|| Regex::new(concat!("/", ws!(), "*$")).expect("regex auto-fermante"));

/// Ne garde que les déclarations en ligne inoffensives : pas de valeurs de type
/// script, pas d'imports, `url()` limité à http(s) et aux images en ligne, pas
/// de positionnement qui pourrait recouvrir l'app (hameçonnage). `""` si rien ne reste.
#[uniffi::export]
pub fn sanitize_css(style: String) -> String {
    let mut kept = Vec::new();
    for declaration in style.split(';') {
        let Some(colon) = declaration.find(':') else { continue };
        if colon == 0 {
            continue;
        }
        let property = js::trim(&declaration[..colon]).to_lowercase();
        let value = js::trim(&declaration[colon + 1..]);
        if !CSS_PROPERTY.is_match(&property) || value.is_empty() {
            continue;
        }
        if BLOCKED_CSS_PROPERTIES.contains(&property.as_str()) {
            continue;
        }
        let compact = SPACES.replace_all(&value.replace('\\', ""), "").to_lowercase();
        if CSS_DANGER.is_match(&compact) {
            continue;
        }
        if CSS_URL.find_iter(&compact).any(|url| !CSS_SAFE_URL.is_match(url.as_str())) {
            continue;
        }
        kept.push(format!("{property}: {value}"));
    }
    kept.join("; ")
}

/// Noms de classe / id réduits aux caractères d'identifiant sûrs.
fn sanitize_identifiers(value: &str) -> String {
    js::trim(&NOT_IDENTIFIER.replace_all(value, "")).to_owned()
}

struct TagToken<'a> {
    name: String,
    closing: bool,
    self_closing: bool,
    attrs: &'a str,
    /// Index juste après le `>` fermant.
    end: usize,
}

/// Lit une balise commençant à `start` (qui doit être un `<`). `None` quand le
/// texte ne forme pas une balise : l'appelant traite alors `<` comme du texte.
/// Les délimiteurs sont ASCII : les index d'octets restent sur des frontières de caractères.
fn parse_tag(source: &str, start: usize) -> Option<TagToken<'_>> {
    let bytes = source.as_bytes();
    let mut i = start + 1;
    let mut closing = false;
    if bytes.get(i) == Some(&b'/') {
        closing = true;
        i += 1;
    }

    let name_start = i;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b':' | b'_' | b'-')) {
        i += 1;
    }
    if i == name_start {
        return None;
    }
    let name = source[name_start..i].to_ascii_lowercase();

    let attr_start = i;
    let mut quote = None;
    while i < bytes.len() {
        let c = bytes[i];
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == b'"' || c == b'\'' => quote = Some(c),
            None if c == b'>' => break,
            None => {}
        }
        i += 1;
    }
    if i >= bytes.len() {
        return None;
    }

    let attrs = &source[attr_start..i];
    Some(TagToken { name, closing, self_closing: SELF_CLOSING.is_match(attrs), attrs, end: i + 1 })
}

/// Neutralise les schémas d'URL dangereux. `""` quand la valeur doit disparaître.
fn sanitize_url(value: &str) -> String {
    let raw = js::trim(value);
    // Retire les caractères de contrôle et espaces qui peuvent masquer un schéma.
    let compact = raw.chars().filter(|&c| c > '\u{20}' && c != '\u{a0}').collect::<String>().to_lowercase();
    if compact.starts_with("javascript:") || compact.starts_with("vbscript:") {
        return String::new();
    }
    if compact.starts_with("data:") && !compact.starts_with("data:image/") {
        return String::new();
    }
    raw.to_owned()
}

/// Reconstruit les attributs d'une balise permise, sans rien de dangereux.
fn render_attributes(name: &str, attrs: &str) -> String {
    let allowed = tag_attrs(name);
    let mut result = String::new();
    for m in ATTR_PATTERN.captures_iter(attrs) {
        let attr = m[1].to_lowercase();
        if attr.starts_with("on") {
            continue; // gestionnaire d'événement
        }
        if !GLOBAL_ATTRS.contains(&attr.as_str()) && !allowed.contains(&attr.as_str()) {
            continue;
        }
        let raw = m.get(2).or(m.get(3)).or(m.get(4)).map_or("", |v| v.as_str());
        let value = if URL_ATTRS.contains(&attr.as_str()) {
            sanitize_url(raw)
        } else if attr == "style" {
            sanitize_css(raw.to_owned())
        } else if attr == "class" || attr == "id" {
            sanitize_identifiers(raw)
        } else {
            raw.to_owned()
        };
        if value.is_empty() && attr != "nowrap" {
            continue;
        }
        let _ = write!(result, r#" {attr}="{}""#, escape_html(value));
    }
    result
}

/// Rend une balise ouvrante permise.
fn render_tag(tag: &TagToken) -> String {
    let attrs = render_attributes(&tag.name, tag.attrs);
    if tag.name == "a" {
        return format!(r#"<a{attrs} rel="noopener noreferrer" target="_blank">"#);
    }
    format!("<{}{attrs}>", tag.name)
}

/// Réduit du HTML de mail non fiable à une liste blanche sûre.
///
/// Retire le contenu actif (scripts, styles, documents embarqués, contrôles de
/// formulaire), les gestionnaires `on*`, neutralise les URL `javascript:`,
/// `vbscript:` et `data:` non image, supprime les balises inconnues en gardant
/// leur texte, durcit les liens et limite les attributs d'image.
#[uniffi::export]
pub fn sanitize_html(input: String) -> String {
    let input = input.as_str();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut drop_stack: Vec<String> = Vec::new();

    while i < input.len() {
        let Some(offset) = input[i..].find('<') else {
            if drop_stack.is_empty() {
                out.push_str(&input[i..]);
            }
            break;
        };
        let lt = i + offset;
        if lt > i && drop_stack.is_empty() {
            out.push_str(&input[i..lt]);
        }

        // Commentaires, doctypes et instructions de traitement disparaissent entièrement.
        let rest = &input[lt..];
        if rest.starts_with("<!--") {
            i = input[lt + 4..].find("-->").map_or(input.len(), |end| lt + 4 + end + 3);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            i = input[lt + 2..].find('>').map_or(input.len(), |end| lt + 2 + end + 1);
            continue;
        }

        let Some(tag) = parse_tag(input, lt) else {
            // Pas une balise : `<` reste du texte.
            if drop_stack.is_empty() {
                out.push('<');
            }
            i = lt + 1;
            continue;
        };
        i = tag.end;

        // Dans un conteneur supprimé : tout est avalé jusqu'à sa fermeture.
        if let Some(top) = drop_stack.last() {
            if tag.closing && tag.name == *top {
                drop_stack.pop();
            }
            continue;
        }

        let name = tag.name.as_str();
        if tag.closing {
            if ALLOWED.contains(&name) && !VOID.contains(&name) {
                let _ = write!(out, "</{name}>");
            }
            continue;
        }

        if DROP_CONTENT.contains(&name) {
            if !tag.self_closing && !VOID.contains(&name) {
                drop_stack.push(tag.name.clone());
            }
            continue;
        }
        if DROP_TAGS.contains(&name) || !ALLOWED.contains(&name) {
            continue;
        }

        out.push_str(&render_tag(&tag));
    }

    out
}

static ENTITIES: Lazy<Vec<(Regex, &str)>> = Lazy::new(|| {
    [
        ("(?i-u:&nbsp;)", " "),
        ("(?i-u:&lt;)", "<"),
        ("(?i-u:&gt;)", ">"),
        ("(?i-u:&quot;)", "\""),
        ("&#39;", "'"),
        ("(?i-u:&#x27;)", "'"),
        ("(?i-u:&apos;)", "'"),
        // En dernier, pour que `&amp;lt;` devienne le texte littéral `&lt;`.
        ("(?i-u:&amp;)", "&"),
    ]
    .into_iter()
    .map(|(pattern, text)| (Regex::new(pattern).expect("regex entité"), text))
    .collect()
});

/// Décode le petit ensemble d'entités courant dans les corps de mail.
fn decode_entities(input: String) -> String {
    ENTITIES
        .iter()
        .fold(input, |text, (pattern, replacement)| pattern.replace_all(&text, *replacement).into_owned())
}

const RAW_ELEMENTS: &[&str] = &["script", "style", "iframe", "object", "svg", "math", "noscript", "template"];

static COMMENT: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?s)<!--.*?-->").expect("regex commentaire"));
static RAW_OPEN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"<((?i-u:script|style|iframe|object|svg|math|noscript|template))(?-u:\b)[^>]*>")
        .expect("regex élément brut")
});
static RAW_CLOSE: Lazy<HashMap<&str, Regex>> = Lazy::new(|| {
    RAW_ELEMENTS
        .iter()
        .map(|name| {
            let pattern = format!("</(?i-u:{name}){}*>", ws!());
            (*name, Regex::new(&pattern).expect("regex fermeture"))
        })
        .collect()
});
static BR: Lazy<Regex> = Lazy::new(|| Regex::new(concat!("(?i-u:<br)", ws!(), "*/?>")).expect("regex br"));
static BLOCK_END: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        "</(?i-u:p|div|li|tr|h[1-6]|blockquote|ul|ol|table|pre|section|article|header|footer|main)",
        ws!(),
        "*>"
    ))
    .expect("regex fin de bloc")
});
static ANY_TAG: Lazy<Regex> = Lazy::new(|| Regex::new(r"<[^>]*>").expect("regex balise"));
static CRLF: Lazy<Regex> = Lazy::new(|| Regex::new(r"\r\n?").expect("regex crlf"));
static INLINE_SPACES: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"[\s\x{FEFF}--[\x{85}\n]]+").expect("regex espaces en ligne"));
static AROUND_NEWLINE: Lazy<Regex> = Lazy::new(|| Regex::new(r" *\n *").expect("regex saut"));
static NEWLINES: Lazy<Regex> = Lazy::new(|| Regex::new(r"\n{2,}").expect("regex sauts"));

/// Retire les éléments bruts/embarqués et leur contenu, pour qu'il ne fuie pas en texte.
/// Équivaut à `/<(script|…)\b[^>]*>[\s\S]*?<\/\1\s*>/gi` (pas de référence arrière en Rust).
fn drop_raw_elements(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut from = 0;
    while let Some(open) = RAW_OPEN.captures_at(text, from) {
        let whole = open.get(0).expect("groupe 0");
        let name = open[1].to_ascii_lowercase();
        match RAW_CLOSE[name.as_str()].find_at(text, whole.end()) {
            Some(close) => {
                out.push_str(&text[copied..whole.start()]);
                out.push(' ');
                copied = close.end();
                from = close.end();
            }
            // Sans fermeture, on réessaie juste après ce `<` (ASCII).
            None => from = whole.start() + 1,
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// Convertit le HTML d'un mail en texte brut : balises retirées, fins de bloc
/// et de ligne changées en sauts de ligne, entités courantes décodées, espaces compactés.
#[uniffi::export]
pub fn html_to_text(input: String) -> String {
    if input.is_empty() {
        return String::new();
    }

    let text = COMMENT.replace_all(&input, " ");
    let text = drop_raw_elements(&text);
    let text = BR.replace_all(&text, "\n");
    let text = BLOCK_END.replace_all(&text, "\n");
    let text = ANY_TAG.replace_all(&text, " ");
    let text = decode_entities(text.into_owned());

    let text = CRLF.replace_all(&text, "\n");
    let text = INLINE_SPACES.replace_all(&text, " ");
    let text = AROUND_NEWLINE.replace_all(&text, "\n");
    let text = NEWLINES.replace_all(&text, "\n");
    js::trim(&text).to_owned()
}

/// Court aperçu texte d'un corps de mail : la première ligne non vide, tronquée
/// à `max_length` (en unités UTF-16, comme en JS) avec des points de suspension.
#[uniffi::export(default(max_length = 120))]
pub fn build_preview(body: String, max_length: i32) -> String {
    let text = html_to_text(body);
    let first_line = js::trim(text.split('\n').next().unwrap_or_default());
    if first_line.is_empty() {
        return String::new();
    }
    let limit = max_length.max(0) as usize;
    if js::len(first_line) <= limit {
        return first_line.to_owned();
    }
    // Coupe sur une frontière de caractère : JS laisserait une demi-paire de substitution.
    let mut units = 0;
    let mut end = 0;
    for (index, c) in first_line.char_indices() {
        units += c.len_utf16();
        if units > limit {
            break;
        }
        end = index + c.len_utf8();
    }
    format!("{}…", &first_line[..end])
}

/// Échappe les cinq caractères significatifs en HTML pour afficher du texte sans risque.
#[uniffi::export]
pub fn escape_html(input: String) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(input: &str) -> String {
        sanitize_html(input.into())
    }

    fn text(input: &str) -> String {
        html_to_text(input.into())
    }

    // Mêmes cas que sanitize.test.ts
    #[test]
    fn removes_script_elements_and_their_content() {
        assert_eq!(html("<p>a</p><script>alert(1)</script><p>b</p>"), "<p>a</p><p>b</p>");
        assert_eq!(html("<script>alert(1)</script>"), "");
        assert_eq!(html(r#"<SCRIPT type="text/javascript">alert(1)</SCRIPT>"#), "");
    }

    #[test]
    fn removes_style_iframe_object_and_embed_elements() {
        assert_eq!(html("<style>.x{color:red}</style>Hi"), "Hi");
        assert_eq!(html(r#"<iframe src="https://evil.example"></iframe>"#), "");
        assert_eq!(html(r#"<object data="https://evil.example"></object>"#), "");
        assert_eq!(html(r#"<embed src="https://evil.example">"#), "");
        assert_eq!(html(r#"<svg><circle r="1" /></svg>"#), "");
        assert_eq!(html("<math><mi>x</mi></math>"), "");
    }

    #[test]
    fn removes_form_input_meta_and_link_elements() {
        assert_eq!(html(r#"<form action="/submit"><input name="q"></form>"#), "");
        assert_eq!(html(r#"<input type="text" name="q">"#), "");
        assert_eq!(html(r#"<meta charset="utf-8">"#), "");
        assert_eq!(html(r#"<link rel="stylesheet" href="https://evil.example/x.css">"#), "");
        assert_eq!(html(r#"<base href="https://evil.example/">"#), "");
    }

    #[test]
    fn strips_on_event_handler_attributes() {
        assert_eq!(html(r#"<img src="a.png" onerror="alert(1)">"#), r#"<img src="a.png">"#);
        assert_eq!(html(r#"<div onclick="alert(1)">hi</div>"#), "<div>hi</div>");
        assert_eq!(
            html(r#"<a href="https://x.example" onmouseover="x()">l</a>"#),
            r#"<a href="https://x.example" rel="noopener noreferrer" target="_blank">l</a>"#
        );
    }

    #[test]
    fn neutralises_javascript_and_vbscript_urls() {
        let js = html(r#"<a href="javascript:alert(1)">x</a>"#);
        assert!(!js.contains("javascript:"));
        assert!(js.contains(r#"rel="noopener noreferrer""#));
        assert!(js.contains(r#"target="_blank""#));
        assert!(!html("<a href=\"java\tscript:alert(1)\">x</a>").contains("script:"));
        assert!(!html(r#"<a href="vbscript:msgbox(1)">x</a>"#).contains("vbscript:"));
    }

    #[test]
    fn keeps_http_and_other_safe_urls() {
        assert!(html(r#"<a href="https://example.com/a?b=1">x</a>"#).contains(r#"href="https://example.com/a?b=1""#));
        assert!(html(r#"<a href="mailto:a@b.com">x</a>"#).contains(r#"href="mailto:a@b.com""#));
        assert_eq!(html(r#"<img src="cid:image1">"#), r#"<img src="cid:image1">"#);
    }

    #[test]
    fn keeps_data_image_urls_but_drops_other_data_urls() {
        assert_eq!(
            html(r#"<img src="data:image/png;base64,AAAA" alt="logo">"#),
            r#"<img src="data:image/png;base64,AAAA" alt="logo">"#
        );
        assert_eq!(html(r#"<img src="data:text/html;base64,AAAA">"#), "<img>");
        assert!(!html(r#"<a href="data:text/html,<script>1</script>">x</a>"#).contains("data:"));
    }

    #[test]
    fn keeps_allowed_tags() {
        assert_eq!(html("<p>hi</p>"), "<p>hi</p>");
        assert_eq!(html("<ul><li>a</li><li>b</li></ul>"), "<ul><li>a</li><li>b</li></ul>");
        assert_eq!(html("<strong>bold</strong><em>it</em>"), "<strong>bold</strong><em>it</em>");
    }

    #[test]
    fn removes_unknown_tags_but_keeps_their_inner_text() {
        assert_eq!(html("<custom-tag>hello</custom-tag>"), "hello");
        assert_eq!(html("<p>keep <foo>me</foo></p>"), "<p>keep me</p>");
        assert_eq!(html("<div>a<blink>b</blink>c</div>"), "<div>abc</div>");
    }

    #[test]
    fn adds_rel_and_target_to_links() {
        assert_eq!(
            html(r#"<a href="https://example.com">link</a>"#),
            r#"<a href="https://example.com" rel="noopener noreferrer" target="_blank">link</a>"#
        );
    }

    #[test]
    fn keeps_presentational_image_attributes_drops_handlers_and_invalid_styles() {
        assert_eq!(
            html(r#"<img src="x.png" alt="y" width="10" height="20" class="c" style="z" onload="e()">"#),
            r#"<img src="x.png" alt="y" width="10" height="20" class="c">"#
        );
    }

    #[test]
    fn keeps_safe_inline_styles_and_layout_attributes_used_by_email_templates() {
        assert_eq!(
            html(r##"<table width="600" bgcolor="#fff" onclick="x()"><tr><td align="center" style="color: #333; padding: 8px">Hi</td></tr></table>"##),
            r##"<table width="600" bgcolor="#fff"><tr><td align="center" style="color: #333; padding: 8px">Hi</td></tr></table>"##
        );
        assert_eq!(html(r#"<div class="gmail_quote">old</div>"#), r#"<div class="gmail_quote">old</div>"#);
    }

    #[test]
    fn removes_html_comments_and_handles_empty_input() {
        assert_eq!(html("<!-- <script>1</script> -->ok"), "ok");
        assert_eq!(html(""), "");
    }

    #[test]
    fn never_panics_on_malformed_input() {
        html(r#"<a href="<script>broken"#);
        html("<div");
        html("<<<>>>");
    }

    #[test]
    fn converts_paragraph_breaks_to_newlines() {
        assert_eq!(text("<p>Hello</p><p>World</p>"), "Hello\nWorld");
        assert_eq!(text("<div>a</div><div>b</div>"), "a\nb");
        assert_eq!(text("<ul><li>one</li><li>two</li></ul>"), "one\ntwo");
    }

    #[test]
    fn converts_br_to_a_newline() {
        assert_eq!(text("Line1<br>Line2"), "Line1\nLine2");
        assert_eq!(text("Line1<br/>Line2"), "Line1\nLine2");
    }

    #[test]
    fn decodes_common_entities() {
        assert_eq!(text("Tom &amp; Jerry"), "Tom & Jerry");
        assert_eq!(text("&lt;tag&gt; &quot;q&quot; &#39;s&#39;&nbsp;end"), r#"<tag> "q" 's' end"#);
    }

    #[test]
    fn strips_tags_and_collapses_whitespace() {
        assert_eq!(text("<b>hi</b>   <i>there</i>"), "hi there");
        assert_eq!(text("<script>evil()</script>safe"), "safe");
    }

    #[test]
    fn html_to_text_never_panics_on_invalid_html() {
        text(r#"<a href="<">"#);
    }

    #[test]
    fn preview_returns_the_first_line_only() {
        assert_eq!(build_preview("<p>first</p><p>second</p>".into(), 120), "first");
    }

    #[test]
    fn preview_truncates_at_the_default_length_with_an_ellipsis() {
        assert_eq!(build_preview("a".repeat(200), 120), format!("{}…", "a".repeat(120)));
    }

    #[test]
    fn preview_honours_a_custom_max_length() {
        assert_eq!(build_preview("hello world".into(), 5), "hello…");
        assert_eq!(build_preview("hi".into(), 5), "hi");
    }

    #[test]
    fn preview_is_empty_for_empty_or_whitespace_only_input() {
        assert_eq!(build_preview("".into(), 120), "");
        assert_eq!(build_preview("   <p>   </p>".into(), 120), "");
        assert_eq!(build_preview("<br><br>".into(), 120), "");
    }

    #[test]
    fn preview_never_panics_on_invalid_html() {
        build_preview(r#"<a href="<script>"#.into(), 120);
        build_preview("<<<>>>".into(), 120);
    }

    #[test]
    fn escapes_the_five_html_significant_characters() {
        assert_eq!(escape_html(r#"& < > " '"#.into()), "&amp; &lt; &gt; &quot; &#39;");
        assert_eq!(escape_html("Hello, world!".into()), "Hello, world!");
    }

    #[test]
    fn css_drops_script_like_values_foreign_urls_and_overlay_positioning() {
        assert_eq!(sanitize_css("color: red; width: expression(alert(1))".into()), "color: red");
        assert_eq!(sanitize_css("background: url(javascript:alert(1)); margin: 0".into()), "margin: 0");
        assert_eq!(
            sanitize_css("background-image: url('https://cdn.example/a.png')".into()),
            "background-image: url('https://cdn.example/a.png')"
        );
        assert_eq!(sanitize_css("position: fixed; top: 0; z-index: 9999".into()), "top: 0");
        assert_eq!(sanitize_css("behavior: url(x.htc); -moz-binding: url(x)".into()), "");
    }

    // Écarts propres au Rust, vérifiés contre sanitize.ts
    #[test]
    fn preview_never_splits_a_character() {
        // JS couperait l'emoji (2 unités UTF-16) en deux ; on s'arrête avant.
        assert_eq!(build_preview("ab😀cd".into(), 3), "ab…");
        assert_eq!(build_preview("ab😀cd".into(), 4), "ab😀…");
    }

    #[test]
    fn class_names_keep_ascii_word_characters_only() {
        assert_eq!(html(r#"<div class="café x_1-y">a</div>"#), r#"<div class="caf x_1-y">a</div>"#);
    }
}
