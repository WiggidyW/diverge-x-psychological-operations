//! A page of X, as a person saved it, read into its posts: each one's
//! id, and what the page showed of it.
//!
//! The rules:
//!
//! 1. **A post is an `article[data-testid="tweet"]`**, and its id is
//!    the digits after `/status/` in the first link inside it that has
//!    any. The first is the post's own: later ones are its pictures',
//!    or a post it quotes.
//! 2. **Beside the id, what the page shows of the post is noted**: how
//!    many liked, reposted and replied to it, from each button's
//!    label; how many saw it, from the label of the link to its
//!    analytics; and when it was made, from its `<time>`.
//! 3. **A number is read as X writes it**: `1,234`, or short, as
//!    `12.3K`, `1.4M` or `2B`. One that cannot be read is not noted,
//!    and nothing is guessed: not a short number whose scale is a
//!    word of some other language, as `1,2 mil`. A post with nothing
//!    noted is still a post, by its id.
//! 4. **A post is read once from a page**, the first time it is seen.
//! 5. **Nothing else is read**: no text, no author, no picture. Those
//!    come from X's API, for the posts a psyop takes.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use scraper::{ElementRef, Html, Selector};

use crate::gather::Noted;

/// A post a person saw: rules 1 and 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// Its id.
    pub id: String,
    /// What the page showed of it.
    pub noted: Noted,
}

/// The id in a link to a post: the digits after its last `/status/`.
fn id(href: &str) -> Option<String> {
    let after = href.rfind("/status/")? + "/status/".len();
    let id: String = href[after..].chars().take_while(char::is_ascii_digit).collect();
    (!id.is_empty()).then_some(id)
}

/// The number a label begins to state: rule 3.
pub fn count(label: &str) -> Option<u64> {
    let start = label.find(|c: char| c.is_ascii_digit())?;
    let rest = &label[start..];
    let number: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect();
    let number = number.trim_end_matches(['.', ',']);
    // A letter that scales the number stands alone after it: `12.3K`,
    // `12,3 K`. One that begins a word does not: `12 Me gusta`.
    let mut after = rest[number.len()..].trim_start().chars();
    let scale = match (after.next().map(|c| c.to_ascii_uppercase()), after.next().is_some_and(char::is_alphabetic)) {
        (Some('K'), false) => Some(1e3),
        (Some('M'), false) => Some(1e6),
        (Some('B'), false) => Some(1e9),
        _ => None,
    };
    match scale {
        // Short: a decimal, whose point may be written as a comma.
        Some(scale) => {
            let short: f64 = number.replace(',', ".").parse().ok()?;
            // A count, far below what a float holds exactly.
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a count of at most billions, and never negative")]
            let whole = (short * scale).round() as u64;
            Some(whole)
        }
        // Whole: its commas and points part the thousands, three
        // digits at a time. Anything else is a decimal whose scale is
        // a word this does not know, as `1,2 mil`, and is not read.
        None => {
            if number.split([',', '.']).skip(1).any(|group| group.len() != 3) {
                return None;
            }
            number.replace([',', '.'], "").parse().ok()
        }
    }
}

/// The first thing in a post that `selector` finds, and its label.
fn label<'a>(post: ElementRef<'a>, selector: &Selector) -> Option<&'a str> {
    post.select(selector).next().and_then(|found| found.value().attr("aria-label"))
}

/// The posts on a page: rules 1 to 5.
pub fn read(html: &str) -> Vec<Seen> {
    let select = |selector: &str| Selector::parse(selector).ok();
    let (Some(post), Some(link), Some(likes), Some(reposts), Some(replies), Some(views), Some(time)) =
        (select(r#"article[data-testid="tweet"]"#), select(r#"a[href*="/status/"]"#), select(r#"[data-testid="like"], [data-testid="unlike"]"#), select(r#"[data-testid="retweet"], [data-testid="unretweet"]"#), select(r#"[data-testid="reply"]"#), select(r#"a[href$="/analytics"]"#), select("time[datetime]"))
    else {
        return Vec::new();
    };
    let page = Html::parse_document(html);
    let (mut seen, mut ids) = (Vec::new(), HashSet::new());
    for article in page.select(&post) {
        // Rule 1.
        let Some(id) = article.select(&link).find_map(|link| link.value().attr("href").and_then(id)) else { continue };
        // Rule 4.
        if !ids.insert(id.clone()) {
            continue;
        }
        // Rules 2 and 3.
        let noted = Noted {
            likes: label(article, &likes).and_then(count),
            reposts: label(article, &reposts).and_then(count),
            replies: label(article, &replies).and_then(count),
            views: label(article, &views).and_then(count),
            posted: article.select(&time).next().and_then(|time| time.value().attr("datetime")).and_then(|at| DateTime::parse_from_rfc3339(at).ok()).map(|at| at.with_timezone(&Utc)),
        };
        seen.push(Seen { id, noted });
    }
    seen
}

/// A page of X, written by hand as X writes one, for a test: each post
/// `(id, likes, the label of its views)`.
#[cfg(test)]
pub fn page(posts: &[(&str, &str, Option<&str>)]) -> String {
    let mut html = String::from("<!doctype html><html><body><main><section>");
    for (id, likes, views) in posts {
        let views = views.map(|views| format!(r#"<a href="/bob/status/{id}/analytics" aria-label="{views}. View post analytics">{views}</a>"#)).unwrap_or_default();
        html.push_str(&format!(
            r#"<div data-testid="cellInnerDiv"><article data-testid="tweet" role="article"><a href="/bob">Bob</a><a href="/bob/status/{id}"><time datetime="2027-01-15T07:50:00.000Z">10m</time></a><div data-testid="tweetText">hello</div><a href="/bob/status/{id}/photo/1"><img alt=""></a><div role="group"><button data-testid="reply" aria-label="3 Replies. Reply">3</button><button data-testid="retweet" aria-label="1,204 reposts. Repost">1.2K</button><button data-testid="like" aria-label="{likes} Likes. Like">{likes}</button>{views}</div></article></div>"#
        ));
    }
    html.push_str("</section></main></body></html>");
    html
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::at;

    #[test]
    fn a_number_is_read_as_x_writes_it() {
        // Rule 3.
        for (label, read) in [
            ("3 Replies. Reply", Some(3)),
            ("0 Likes. Like", Some(0)),
            ("1,204 reposts. Repost", Some(1204)),
            ("1.204 Reposts", Some(1204)),
            ("12.3K Likes. Like", Some(12_300)),
            ("12,3 K Likes", Some(12_300)),
            ("1.4M views. View post analytics", Some(1_400_000)),
            ("2B views", Some(2_000_000_000)),
            ("950 views. View post analytics", Some(950)),
            ("Liked by 7 people", Some(7)),
            ("12 Me gusta. Me gusta", Some(12)),
            ("7 Bookmarks. Bookmark", Some(7)),
            ("1.204.000 Aufrufe", Some(1_204_000)),
            // A scale that is a word in another language is not guessed at.
            ("1,2 mil Me gusta", None),
            ("3,4 Mio. Aufrufe", None),
            ("Like", None),
            ("", None),
        ] {
            assert_eq!(count(label), read, "{label}");
        }
    }

    #[test]
    fn a_link_to_a_post_has_its_id() {
        assert_eq!(id("/bob/status/1894512345678901234"), Some("1894512345678901234".to_string()));
        assert_eq!(id("https://x.com/bob/status/123/photo/1"), Some("123".to_string()));
        assert_eq!((id("/bob/status/"), id("/bob/likes"), id("/i/status/abc")), (None, None, None));
    }

    #[test]
    fn a_page_is_read_into_its_posts() {
        let html = page(&[("101", "12.3K", Some("1.4M views")), ("102", "7", None), ("101", "9", None)]);
        let seen = read(&html);
        // Rules 1, 2 and 4: each once, with what the page showed of it.
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0], Seen { id: "101".to_string(), noted: Noted { likes: Some(12_300), reposts: Some(1204), replies: Some(3), views: Some(1_400_000), posted: Some(at(-600)) } });
        assert_eq!((seen[1].id.as_str(), seen[1].noted.likes, seen[1].noted.views), ("102", Some(7), None));
    }

    #[test]
    fn a_post_is_its_first_link_and_what_cannot_be_read_is_not_noted() {
        // A post that quotes another, one this account liked and reposted, one with
        // nothing but its id, and things that are no posts.
        let html = r#"<html><body>
            <article data-testid="tweet"><a href="/carol/status/201"><time datetime="not a time">now</time></a><div><a href="/dave/status/999">quoted</a></div>
              <div role="group"><button data-testid="reply" aria-label="Reply">.</button><button data-testid="unretweet" aria-label="5 reposts. Reposted">5</button><button data-testid="unlike" aria-label="41 Likes. Liked">41</button></div></article>
            <article data-testid="tweet"><a href="/erin/status/202">a post</a></article>
            <article data-testid="tweet"><a href="/erin">no post</a></article>
            <article><a href="/x/status/203">no tweet</a></article>
            <div data-testid="UserCell"><a href="/frank">Who to follow</a></div>
        </body></html>"#;
        let seen = read(html);
        assert_eq!(seen.iter().map(|seen| seen.id.as_str()).collect::<Vec<_>>(), ["201", "202"]);
        // Rule 3: the reply count and the time could not be read, and are not guessed.
        assert_eq!(seen[0].noted, Noted { likes: Some(41), reposts: Some(5), replies: None, views: None, posted: None });
        assert_eq!(seen[1].noted, Noted::default());
        assert_eq!((read(""), read("<p>nothing</p>")), (Vec::new(), Vec::new()));
    }
}
