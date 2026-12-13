//! A post, a user, and a picture or a video, as the tool states them,
//! read from what X answered.
//!
//! X answers a post with its media beside it, in `includes`, where
//! they were asked for, each named by a key the post holds. Here they
//! are put back together. A post's author is not asked for, and is
//! stated by its id: see [`calls`](super::calls).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A picture or a video of a post.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Media {
    /// What it is: `photo`, `video` or `animated_gif`.
    pub r#type: String,
    /// Where it is. Of a video, its smallest version.
    pub url: String,
    /// Where a still picture of a video is, where it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

/// A post.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Post {
    /// Its id.
    pub id: String,
    /// Its author's id, which the users of ids are read by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_id: Option<String>,
    /// Its author's handle, without the `@`: only where a psyop's
    /// gather read its author, for a stage that shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Its author's name: only where its handle is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_name: Option<String>,
    /// Its text, whole where it is longer than 280 characters.
    pub text: String,
    /// When it was made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
    /// How many liked it.
    #[serde(default)]
    pub likes: u64,
    /// How many reposted it.
    #[serde(default)]
    pub reposts: u64,
    /// How many replied to it.
    #[serde(default)]
    pub replies: u64,
    /// How many quoted it.
    #[serde(default)]
    pub quotes: u64,
    /// How many times it was seen.
    #[serde(default)]
    pub views: u64,
    /// How many pictures and videos it has.
    #[serde(default, skip_serializing_if = "nothing")]
    pub media_count: u64,
    /// Its pictures and videos, where they were asked for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media: Vec<Media>,
    /// The post it replies to, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_reply_to: Option<String>,
    /// The post it quotes, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted: Option<String>,
    /// The post it reposts, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reposted: Option<String>,
}

/// Whether a count is of nothing, and is not said.
#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde gives a reference")]
fn nothing(count: &u64) -> bool {
    *count == 0
}

/// A user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    /// Its id.
    pub id: String,
    /// Its handle, without the `@`.
    pub handle: String,
    /// Its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What it says of itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    /// Where its picture is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// How many it follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub following: Option<u64>,
    /// How many follow it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub followers: Option<u64>,
    /// Whether only its followers see its posts.
    #[serde(default)]
    pub protected: bool,
}

/// A member of `of` that is text.
fn text(of: &Value, name: &str) -> Option<String> {
    of.get(name).and_then(Value::as_str).map(str::to_string)
}

/// The items of what X answered as `data`, one or many, or of a list
/// beside it.
fn items(of: Option<&Value>) -> Vec<&Value> {
    match of {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(item @ Value::Object(_)) => vec![item],
        _ => Vec::new(),
    }
}

/// A user, as X states one.
fn user(of: &Value) -> Option<User> {
    let count = |name: &str| of.pointer(&format!("/public_metrics/{name}")).and_then(Value::as_u64);
    Some(User {
        id: text(of, "id")?,
        handle: text(of, "username")?,
        name: text(of, "name"),
        bio: text(of, "description"),
        picture: text(of, "profile_image_url"),
        following: count("following_count"),
        followers: count("followers_count"),
        protected: of.get("protected").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// A picture or a video, as X states one. Of a video, the version of
/// the fewest bits a second that is a video file and no playlist.
fn media(of: &Value) -> Option<Media> {
    let kind = text(of, "type")?;
    let preview = text(of, "preview_image_url");
    let url = if kind == "photo" {
        text(of, "url")?
    } else {
        let files = items(of.get("variants")).into_iter().filter(|variant| variant.get("content_type").and_then(Value::as_str).is_some_and(|kind| kind.starts_with("video/")));
        text(files.min_by_key(|variant| variant.get("bit_rate").and_then(Value::as_u64).unwrap_or(u64::MAX))?, "url")?
    };
    Some(Media { r#type: kind, url, preview })
}

/// The users X answered, as `data`.
pub fn users(body: &Value) -> Vec<User> {
    items(body.get("data")).into_iter().filter_map(user).collect()
}

/// The posts X answered, as `data`, each with its media from beside
/// it, where X gave them.
pub fn posts(body: &Value) -> Vec<Post> {
    let beside = items(body.pointer("/includes/media"));
    items(body.get("data"))
        .into_iter()
        .filter_map(|post| {
            let count = |name: &str| post.pointer(&format!("/public_metrics/{name}")).and_then(Value::as_u64).unwrap_or(0);
            let referenced = |how: &str| items(post.get("referenced_tweets")).into_iter().find(|other| other.get("type").and_then(Value::as_str) == Some(how)).and_then(|other| text(other, "id"));
            let keys = items(post.pointer("/attachments/media_keys"));
            Some(Post {
                id: text(post, "id")?,
                author_id: text(post, "author_id"),
                author: None,
                author_name: None,
                // A long post's whole text is beside its first 280 characters.
                text: post.pointer("/note_tweet/text").and_then(Value::as_str).map(str::to_string).or_else(|| text(post, "text")).unwrap_or_default(),
                created_at: text(post, "created_at").and_then(|at| DateTime::parse_from_rfc3339(&at).ok()).map(|at| at.with_timezone(&Utc)),
                likes: count("like_count"),
                reposts: count("retweet_count"),
                replies: count("reply_count"),
                quotes: count("quote_count"),
                views: count("impression_count"),
                media_count: u64::try_from(keys.len()).unwrap_or(u64::MAX),
                media: keys.into_iter().filter_map(|key| beside.iter().find(|media| media.get("media_key") == Some(key))).filter_map(|of| media(of)).collect(),
                in_reply_to: referenced("replied_to"),
                quoted: referenced("quoted"),
                reposted: referenced("retweeted"),
            })
        })
        .collect()
}

/// What asks for the page after this one, where there is one.
pub fn next(body: &Value) -> Option<String> {
    body.pointer("/meta/next_token").and_then(Value::as_str).map(str::to_string)
}

/// What X answers, for a test: posts, each `(id, author id, text,
/// likes)`, and `next` where there is a page after.
#[cfg(test)]
pub fn answered(posts: &[(&str, &str, &str, u64)], next: Option<&str>) -> Value {
    use serde_json::json;
    let data: Vec<Value> = posts.iter().map(|(id, author, text, likes)| json!({ "id": id, "author_id": author, "text": text, "created_at": "2027-01-15T07:00:00.000Z", "public_metrics": { "like_count": likes, "retweet_count": 1, "reply_count": 2, "quote_count": 3, "impression_count": 400 } })).collect();
    let mut body = json!({ "data": data, "meta": { "result_count": posts.len() } });
    if let Some(next) = next {
        body["meta"]["next_token"] = json!(next);
    }
    body
}

/// What X answers, for a test: the users of `ids`, each named
/// `user<id>`.
#[cfg(test)]
pub fn people(ids: &[&str]) -> Value {
    use serde_json::json;
    json!({ "data": ids.iter().map(|id| json!({ "id": id, "username": format!("user{id}"), "name": format!("User {id}") })).collect::<Vec<_>>() })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_post_is_put_together_from_what_x_answers() {
        let body = json!({
            "data": {
                "id": "1", "author_id": "7", "text": "short…", "note_tweet": { "text": "the whole long text" }, "created_at": "2027-01-15T08:00:00.000Z",
                "public_metrics": { "like_count": 5, "retweet_count": 4, "reply_count": 3, "quote_count": 2, "impression_count": 1000, "bookmark_count": 9 },
                "referenced_tweets": [{ "type": "replied_to", "id": "90" }, { "type": "quoted", "id": "91" }],
                "attachments": { "media_keys": ["3_1", "7_2", "16_3", "x"] }
            },
            "includes": {
                "users": [{ "id": "8", "username": "carol" }, { "id": "7", "username": "bob", "name": "Bob", "protected": false }],
                "media": [
                    { "media_key": "7_2", "type": "video", "preview_image_url": "https://pbs.twimg.com/v.jpg", "variants": [
                        { "content_type": "application/x-mpegURL", "url": "https://video.twimg.com/v.m3u8" },
                        { "content_type": "video/mp4", "bit_rate": 2_176_000, "url": "https://video.twimg.com/big.mp4" },
                        { "content_type": "video/mp4", "bit_rate": 632_000, "url": "https://video.twimg.com/small.mp4" }] },
                    { "media_key": "3_1", "type": "photo", "url": "https://pbs.twimg.com/a.jpg" },
                    { "media_key": "16_3", "type": "animated_gif", "variants": [{ "content_type": "video/mp4", "url": "https://video.twimg.com/g.mp4" }] }
                ]
            }
        });
        let posts = posts(&body);
        assert_eq!(posts.len(), 1);
        assert_eq!(
            serde_json::to_value(&posts[0]).expect("JSON"),
            json!({ "id": "1", "author_id": "7", "text": "the whole long text", "created_at": "2027-01-15T08:00:00Z", "likes": 5, "reposts": 4, "replies": 3, "quotes": 2, "views": 1000,
                "media_count": 4, "media": [{ "type": "photo", "url": "https://pbs.twimg.com/a.jpg" }, { "type": "video", "url": "https://video.twimg.com/small.mp4", "preview": "https://pbs.twimg.com/v.jpg" }, { "type": "animated_gif", "url": "https://video.twimg.com/g.mp4" }],
                "in_reply_to": "90", "quoted": "91" })
        );
        // A post is read back as it was written.
        assert_eq!(serde_json::from_value::<Post>(serde_json::to_value(&posts[0]).expect("JSON")).expect("a post"), posts[0]);
    }

    #[test]
    fn posts_and_users_are_read_as_one_or_many() {
        let body = answered(&[("1", "7", "one", 3), ("2", "8", "two", 0), ("3", "7", "three", 9)], Some("page-2"));
        let posts = posts(&body);
        assert_eq!(posts.iter().map(|post| (post.id.as_str(), post.author_id.as_deref(), post.author.as_deref(), post.likes)).collect::<Vec<_>>(), [("1", Some("7"), None, 3), ("2", Some("8"), None, 0), ("3", Some("7"), None, 9)]);
        assert_eq!((next(&body), next(&answered(&[], None))), (Some("page-2".to_string()), None));
        // A post whose author X left out is still a post, and one asked without its media says how many it has.
        assert_eq!(super::posts(&json!({ "data": [{ "id": "4", "text": "alone" }] }))[0].author_id, None);
        let unasked = super::posts(&json!({ "data": [{ "id": "5", "text": "look", "attachments": { "media_keys": ["3_1", "3_2"] } }] }));
        assert_eq!((unasked[0].media_count, unasked[0].media.len()), (2, 0));
        assert_eq!(users(&people(&["7", "8"])).iter().map(|user| user.handle.as_str()).collect::<Vec<_>>(), ["user7", "user8"]);
        assert_eq!(super::posts(&json!({ "meta": { "result_count": 0 } })), Vec::new());
        let user = json!({ "id": "7", "username": "bob", "name": "Bob", "description": "Hi.", "profile_image_url": "https://pbs.twimg.com/p.jpg", "protected": true, "public_metrics": { "followers_count": 10, "following_count": 20 } });
        let one = users(&json!({ "data": user }));
        assert_eq!(serde_json::to_value(&one[0]).expect("JSON"), json!({ "id": "7", "handle": "bob", "name": "Bob", "bio": "Hi.", "picture": "https://pbs.twimg.com/p.jpg", "following": 20, "followers": 10, "protected": true }));
        assert_eq!(users(&json!({ "data": [user, { "id": "8", "username": "carol" }, { "name": "no id" }] })).len(), 2);
    }
}
