//! The addresses of X's API the tool asks: each a path, with its
//! query.
//!
//! Every call of one endpoint asks the same fields, whoever makes it,
//! so that what X answered one is in the cache for all: see
//! [`cache`](crate::cache).
//!
//! A post is asked without its author, whom X would give beside it and
//! charge for as a user: a post states its author's id, and
//! [`users`] reads the users of ids. Its pictures and videos are asked
//! only where they are wanted, since X gives each beside the post too.

use super::client::encoded;

/// What is asked of every post: its author's id, its counts, what it
/// answers or quotes, and which pictures and videos it has.
const POSTS: &str = "tweet.fields=attachments,author_id,conversation_id,created_at,note_tweet,public_metrics,referenced_tweets";

/// What is asked beside a post where its pictures and videos are
/// wanted.
const MEDIA: &str = "expansions=attachments.media_keys&media.fields=preview_image_url,type,url,variants";

/// What is asked of a post, with its `media` or without.
fn fields(media: bool) -> String {
    if media { format!("{POSTS}&{MEDIA}") } else { POSTS.to_string() }
}

/// What is asked of every user.
const USERS: &str = "user.fields=description,name,profile_image_url,protected,public_metrics,username";

/// The account that asks.
pub fn me() -> String {
    format!("/users/me?{USERS}")
}

/// The user of a handle. A handle is one whatever its case, so it is
/// asked in lower case, and is one entry of the cache.
pub fn user(handle: &str) -> String {
    format!("/users/by/username/{}?{USERS}", encoded(&handle.to_lowercase()))
}

/// The users of ids: 100 at most.
pub fn users(ids: &[&str]) -> String {
    format!("/users?ids={}&{USERS}", ids.iter().map(|id| encoded(id)).collect::<Vec<_>>().join(","))
}

/// One post.
pub fn post(id: &str, media: bool) -> String {
    format!("/tweets/{}?{}", encoded(id), fields(media))
}

/// Several posts, by their ids: 100 at most.
pub fn posts(ids: &[&str], media: bool) -> String {
    format!("/tweets?ids={}&{}", ids.iter().map(|id| encoded(id)).collect::<Vec<_>>().join(","), fields(media))
}

/// A page of `count`, after the page that gave `after`, named as the
/// endpoint names it.
fn page(count: u64, after: Option<&str>, token: &str) -> String {
    match after {
        Some(after) => format!("max_results={count}&{token}={}", encoded(after)),
        None => format!("max_results={count}"),
    }
}

/// X's recent search, for `query`.
pub fn search(query: &str, count: u64, after: Option<&str>, media: bool) -> String {
    format!("/tweets/search/recent?query={}&{}&{}", encoded(query), page(count, after, "next_token"), fields(media))
}

/// The posts that mention the user `id`.
pub fn mentions(id: &str, count: u64, after: Option<&str>, media: bool) -> String {
    format!("/users/{}/mentions?{}&{}", encoded(id), page(count, after, "pagination_token"), fields(media))
}

/// The home timeline of the user `id`.
pub fn timeline(id: &str, count: u64, after: Option<&str>, media: bool) -> String {
    format!("/users/{}/timelines/reverse_chronological?{}&{}", encoded(id), page(count, after, "pagination_token"), fields(media))
}

/// The bookmarks of the user `id`.
pub fn bookmarks(id: &str, count: u64, after: Option<&str>, media: bool) -> String {
    format!("/users/{}/bookmarks?{}&{}", encoded(id), page(count, after, "pagination_token"), fields(media))
}

/// Whom the user `id` follows.
pub fn following(id: &str, count: u64, after: Option<&str>) -> String {
    format!("/users/{}/following?{}&{USERS}", encoded(id), page(count, after, "pagination_token"))
}

/// Who follows the user `id`.
pub fn followers(id: &str, count: u64, after: Option<&str>) -> String {
    format!("/users/{}/followers?{}&{USERS}", encoded(id), page(count, after, "pagination_token"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_endpoint_is_asked_the_same_fields_by_everyone() {
        assert_eq!(post("123", false), format!("/tweets/123?{POSTS}"));
        assert_eq!(me(), format!("/users/me?{USERS}"));
        assert_eq!(posts(&["1", "22", "333"], false), format!("/tweets?ids=1,22,333&{POSTS}"));
        assert_eq!(user("Bob_1"), format!("/users/by/username/bob_1?{USERS}"));
        assert_eq!(users(&["7", "88"]), format!("/users?ids=7,88&{USERS}"));
        // A search pages by another name than the rest.
        assert_eq!(search("from:bob #eth", 10, None, false), format!("/tweets/search/recent?query=from%3Abob%20%23eth&max_results=10&{POSTS}"));
        assert_eq!(search("a", 100, Some("b/c"), false), format!("/tweets/search/recent?query=a&max_results=100&next_token=b%2Fc&{POSTS}"));
        assert_eq!(mentions("100", 5, Some("t"), false), format!("/users/100/mentions?max_results=5&pagination_token=t&{POSTS}"));
        assert_eq!(timeline("100", 20, None, false), format!("/users/100/timelines/reverse_chronological?max_results=20&{POSTS}"));
        assert_eq!(bookmarks("100", 20, None, false), format!("/users/100/bookmarks?max_results=20&{POSTS}"));
        assert_eq!(following("7", 20, None), format!("/users/7/following?max_results=20&{USERS}"));
        assert_eq!(followers("7", 20, Some("t")), format!("/users/7/followers?max_results=20&pagination_token=t&{USERS}"));
    }

    #[test]
    fn a_post_is_asked_no_author_and_its_media_only_where_wanted() {
        // The author would come beside the post, and be charged for as a user.
        for asked in [post("1", false), post("1", true), search("a", 10, None, true), posts(&["1"], true), timeline("100", 20, None, true)] {
            assert!(asked.contains("author_id") && !asked.contains("expansions=author_id") && !asked.contains("user.fields"), "{asked}");
        }
        assert!(!post("1", false).contains("expansions") && !post("1", false).contains("media.fields"));
        for asked in [post("1", true), posts(&["1", "2"], true), search("a", 10, None, true), mentions("100", 5, None, true), bookmarks("100", 20, None, true)] {
            assert!(asked.ends_with(&format!("{POSTS}&expansions=attachments.media_keys&media.fields=preview_image_url,type,url,variants")), "{asked}");
        }
    }
}
