//! The addresses of X's API the tool asks: each a path, with its
//! query.
//!
//! Every call of one endpoint asks the same fields, whoever makes it,
//! so that what X answered one is in the cache for all: see
//! [`cache`](crate::cache).

use super::client::encoded;

/// What is asked of every post: its author, its counts, what it
/// answers or quotes, and its pictures and videos.
const POSTS: &str = "tweet.fields=attachments,author_id,conversation_id,created_at,note_tweet,public_metrics,referenced_tweets&expansions=author_id,attachments.media_keys&user.fields=name,protected,username&media.fields=preview_image_url,type,url,variants";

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

/// One post.
pub fn post(id: &str) -> String {
    format!("/tweets/{}?{POSTS}", encoded(id))
}

/// Several posts, by their ids: 100 at most.
pub fn posts(ids: &[&str]) -> String {
    format!("/tweets?ids={}&{POSTS}", ids.iter().map(|id| encoded(id)).collect::<Vec<_>>().join(","))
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
pub fn search(query: &str, count: u64, after: Option<&str>) -> String {
    format!("/tweets/search/recent?query={}&{}&{POSTS}", encoded(query), page(count, after, "next_token"))
}

/// The posts that mention the user `id`.
pub fn mentions(id: &str, count: u64, after: Option<&str>) -> String {
    format!("/users/{}/mentions?{}&{POSTS}", encoded(id), page(count, after, "pagination_token"))
}

/// The home timeline of the user `id`.
pub fn timeline(id: &str, count: u64, after: Option<&str>) -> String {
    format!("/users/{}/timelines/reverse_chronological?{}&{POSTS}", encoded(id), page(count, after, "pagination_token"))
}

/// The bookmarks of the user `id`.
pub fn bookmarks(id: &str, count: u64, after: Option<&str>) -> String {
    format!("/users/{}/bookmarks?{}&{POSTS}", encoded(id), page(count, after, "pagination_token"))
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
        assert_eq!(post("123"), format!("/tweets/123?{POSTS}"));
        assert_eq!(me(), format!("/users/me?{USERS}"));
        assert_eq!(posts(&["1", "22", "333"]), format!("/tweets?ids=1,22,333&{POSTS}"));
        assert_eq!(user("Bob_1"), format!("/users/by/username/bob_1?{USERS}"));
        // A search pages by another name than the rest.
        assert_eq!(search("from:bob #eth", 10, None), format!("/tweets/search/recent?query=from%3Abob%20%23eth&max_results=10&{POSTS}"));
        assert_eq!(search("a", 100, Some("b/c")), format!("/tweets/search/recent?query=a&max_results=100&next_token=b%2Fc&{POSTS}"));
        assert_eq!(mentions("100", 5, Some("t")), format!("/users/100/mentions?max_results=5&pagination_token=t&{POSTS}"));
        assert_eq!(timeline("100", 20, None), format!("/users/100/timelines/reverse_chronological?max_results=20&{POSTS}"));
        assert_eq!(bookmarks("100", 20, None), format!("/users/100/bookmarks?max_results=20&{POSTS}"));
        assert_eq!(following("7", 20, None), format!("/users/7/following?max_results=20&{USERS}"));
        assert_eq!(followers("7", 20, Some("t")), format!("/users/7/followers?max_results=20&pagination_token=t&{USERS}"));
    }
}
