//! Confidentialité et sécurité des mails HTML : images distantes (pixels
//! espions), liens trompeurs et List-Unsubscribe. Port de `packages/core/src/html-privacy.ts`.

use once_cell::sync::Lazy;
use regex::{Captures, Regex};

use crate::js::{self, ws};

// `(<img\b[^>]*?)\ssrc\s*=\s*(["'])(https?:[^"']*)\2` de JS, sans référence arrière :
// `[^"']*` exclut les deux guillemets, le guillemet fermant est donc le suivant.
static REMOTE_IMG: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"(<(?i-u:img)(?-u:\b)[^>]*?)",
        ws!(),
        "(?i-u:src)",
        ws!(),
        "*=",
        ws!(),
        r#"*(?:"((?i-u:https?):[^"']*)"|'((?i-u:https?):[^"']*)')"#
    ))
    .expect("regex image distante")
});
static HOST: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(?i-u:https?)://([^/?#:]+)").expect("regex hôte"));
static SHOWN_DOMAIN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?:(?i-u:https?)://)?(?:(?i-u:www)\.)?([a-zA-Z0-9-]+(?:\.[a-zA-Z0-9-]+)+)").expect("regex domaine")
});
static TLD: Lazy<Regex> = Lazy::new(|| Regex::new(r"\.[a-z]{2,}$").expect("regex tld"));
static ANGLE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<([^>]+)>").expect("regex chevrons"));
static HTTPS: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(?i-u:https)://").expect("regex https"));
static MAILTO: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(?i-u:mailto):").expect("regex mailto"));

/// HTML aux images distantes neutralisées, et leur nombre.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BlockedImages {
    pub html: String,
    pub blocked: u32,
}

/// Neutralise les images distantes : leur URL passe dans `data-mailyo-src`, rien
/// n'est chargé (aucun accusé de lecture ne fuit) tant que l'utilisateur ne demande pas les images.
#[uniffi::export]
pub fn block_remote_images(html: String) -> BlockedImages {
    let mut blocked = 0;
    let result = REMOTE_IMG.replace_all(&html, |c: &Captures| {
        blocked += 1;
        let (quote, url) = match c.get(2) {
            Some(url) => ('"', url.as_str()),
            None => ('\'', &c[3]),
        };
        format!("{} data-mailyo-src={quote}{url}{quote}", &c[1])
    });
    BlockedImages { html: result.into_owned(), blocked }
}

/// Hôte d'une URL http(s) sans « www. », ou `None`.
#[uniffi::export]
pub fn host_of(url: String) -> Option<String> {
    let host = HOST.captures(js::trim(&url))?[1].to_lowercase();
    Some(host.strip_prefix("www.").map(str::to_owned).unwrap_or(host))
}

/// Quand le texte visible d'un lien ressemble à une adresse sur un autre domaine
/// que la vraie cible (« paypal.com » → evil.example), renvoie ce domaine affiché.
#[uniffi::export]
pub fn deceptive_link_domain(text: String, href: String) -> Option<String> {
    // `if (!target)` en TS : un hôte vide (« https://www./ ») compte aussi comme absent.
    let target = host_of(href).filter(|host| !host.is_empty())?;
    let displayed = SHOWN_DOMAIN.captures(js::trim(&text))?[1].to_lowercase();
    if !TLD.is_match(&displayed) {
        return None;
    }
    let same_site = target == displayed
        || target.ends_with(&format!(".{displayed}"))
        || displayed.ends_with(&format!(".{target}"));
    (!same_site).then_some(displayed)
}

/// Cibles de désinscription d'un en-tête List-Unsubscribe.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct UnsubscribeTargets {
    pub url: Option<String>,
    pub mailto: Option<String>,
}

/// Lit `List-Unsubscribe: <mailto:x@y?subject=…>, <https://…>`.
#[uniffi::export]
pub fn parse_list_unsubscribe(header: Option<String>) -> UnsubscribeTargets {
    let mut targets = UnsubscribeTargets::default();
    let Some(header) = header else { return targets };
    for m in ANGLE.captures_iter(&header) {
        let value = js::trim(&m[1]);
        if HTTPS.is_match(value) && targets.url.is_none() {
            targets.url = Some(value.to_owned());
        } else if MAILTO.is_match(value) && targets.mailto.is_none() {
            targets.mailto = Some(value.to_owned());
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mêmes cas que html-privacy.test.ts
    #[test]
    fn blocks_remote_images_but_keeps_inline_ones() {
        let result = block_remote_images(
            r#"<p><img alt="x" src="https://track.example/p.gif"><img src="data:image/png;base64,AA"></p>"#.into(),
        );
        assert_eq!(result.blocked, 1);
        assert!(result.html.contains(r#"data-mailyo-src="https://track.example/p.gif""#));
        assert!(result.html.contains(r#"src="data:image/png;base64,AA""#));
    }

    #[test]
    fn extracts_hosts() {
        assert_eq!(host_of("https://www.Example.com/a?b".into()).as_deref(), Some("example.com"));
        assert_eq!(host_of("mailto:a@b.c".into()), None);
    }

    #[test]
    fn flags_links_whose_text_shows_another_domain() {
        let check = |text: &str, href: &str| deceptive_link_domain(text.into(), href.into());
        assert_eq!(check("www.paypal.com", "https://evil.example/login").as_deref(), Some("paypal.com"));
        assert_eq!(check("paypal.com", "https://www.paypal.com/x"), None);
        assert_eq!(check("Mon compte", "https://evil.example"), None);
        assert_eq!(check("aide.paypal.com", "https://paypal.com"), None);
    }

    #[test]
    fn parses_list_unsubscribe() {
        assert_eq!(
            parse_list_unsubscribe(Some("<mailto:unsub@news.example?subject=stop>, <https://news.example/u/1>".into())),
            UnsubscribeTargets {
                url: Some("https://news.example/u/1".into()),
                mailto: Some("mailto:unsub@news.example?subject=stop".into()),
            }
        );
        assert_eq!(parse_list_unsubscribe(None), UnsubscribeTargets::default());
    }

    // Cas limites, comportement vérifié contre html-privacy.ts
    #[test]
    fn ignores_links_whose_target_host_is_empty() {
        assert_eq!(host_of("HTTP://www.?".into()).as_deref(), Some(""));
        assert_eq!(deceptive_link_domain("paypal.com".into(), "HTTP://www.?".into()), None);
    }

    #[test]
    fn keeps_the_quote_style_of_each_image() {
        let result = block_remote_images("<IMG SRC='http://a.example/x.png'>".into());
        assert_eq!(result.html, "<IMG data-mailyo-src='http://a.example/x.png'>");
    }
}
