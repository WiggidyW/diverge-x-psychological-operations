# X-Psychological-Operations' tools

The MCP tools the tool serves its agent, as [DESIGN.md](DESIGN.md)
proposes them. None is built.

They are in two sections: the tools that [use X itself](#using-x), and
[everything else](#everything-else), which is the tool's own.

An argument is required unless it is marked optional.

## Using X

Each of these is a call to X, as the account the agent is.

- **Each is counted** against the quota, as a read or as a write. An
  answer says what is left of it, and a call over it is refused.
- **Each is an error while X is not set up**, which says what a person
  was asked for.
- **A list** takes `count`, 20 where absent and 100 at most, and
  `after`, the `next` an answer gave. X gives no way back, so there is
  no `before`.
- **The eight that write are served only where the template's `writes`
  is not `"none"`.** Where it is `"approved"`, a write waits for a
  person: the call answers the write's `id` and `state` `waiting`, and
  the agent is told what becomes of it.

### Reading

| Tool | Arguments | Details |
|---|---|---|
| `get_me` | none | The account this agent is: its id, its handle, its name. |
| `get_post` | `post_id` (text) | One post: its id, its author's handle, its text, when it was made, its counts, its pictures and videos by address, and the post it replies to, quotes or reposts. |
| `list_replies` | `post_id` (text); `count`, `after` (optional) | The direct replies to a post, newest first, each as `get_post` states one, without its text. |
| `search_posts` | `query` (text); `count`, `after` (optional) | X's recent search, the last seven days, for `query`, as X writes a query. Newest first. |
| `list_mentions` | `count`, `after` (optional) | Posts that mention this account, newest first. |
| `list_timeline` | `count`, `after` (optional) | This account's home timeline, newest first. |
| `get_user` | `handle` (text) | A user: its id, its handle, its name, its bio, its picture's address, and how many it follows and is followed by. |
| `list_following` | `handle` (text); `count`, `after` (optional) | The accounts a user follows. |
| `list_followers` | `handle` (text); `count`, `after` (optional) | The accounts that follow a user. |
| `list_bookmarks` | `count`, `after` (optional) | This account's bookmarked posts. |
| `open_attachment` | `post_id` (text); `url` (text) | A picture or a video of a post, as content the agent sees. `url` is one `get_post` answered for that post. Of a video, the smallest version. |

### Writing

| Tool | Arguments | Details |
|---|---|---|
| `create_post` | `text` (text, 280 characters at most) | Posts, and answers the post's id. |
| `reply_to_post` | `post_id` (text); `text` (text, 280 at most) | Replies to a post, once. A reply X refuses for the conversation's rules becomes a person's to post, and the answer says so. |
| `quote_post` | `post_id` (text); `text` (text, 280 at most) | Quotes a post, once, and not one this account reposted. |
| `like_post` | `post_id` (text) | Likes a post, once. |
| `repost_post` | `post_id` (text) | Reposts a post, once, and not one this account quoted. |
| `bookmark_post` | `post_id` (text) | Bookmarks a post. |
| `follow_user` | `handle` (text) | Follows a user, once. |
| `unfollow_user` | `handle` (text) | Unfollows a user, which may then be followed again. |

## Everything else

These are the tool's own: its status, the writes that wait, the queue,
and the psyops. None calls X for the agent, and none is counted against
the quota.

- **A list** takes `after`, `before` and `count`, as every list of
  ours does, and answers `more_before` and `more_after`. `count` is 50
  where absent.
- **`list_writes` and `cancel_write` are served only where the
  template's `writes` is `"approved"`.**

### Status

| Tool | Arguments | Details |
|---|---|---|
| `get_status` | none | Whether X is set up; the account signed in, by its handle; each need that waits for a person; what is left of the quota and when it renews; how many posts are in the queue; how many writes wait. |

### Writes that wait

| Tool | Arguments | Details |
|---|---|---|
| `list_writes` | `after`, `before`, `count` (optional) | The writes that wait for a person, and those decided in the last day, by id: each with what it is, its text, the post or the user it is of, its `state` (`waiting`, `posted`, `rejected`, `failed`, `cancelled`), and why where it failed. |
| `cancel_write` | `id` (number) | Takes back a write that waits. One a person decided is an error. Its count against the quota is given back. |

### The queue

| Tool | Arguments | Details |
|---|---|---|
| `read_queue` | `after`, `before`, `count` (optional) | The posts in this agent's queue, in the order they came: each with its `post_id`, its `score`, the `psyop` that delivered it, that psyop's `message`, and when it was queued. Reading removes nothing. |
| `mark_handled` | `post_ids` (list of text) | Removes posts from the queue. All of them or none: one that is not in the queue is an error that names it. |

### Psyops

| Tool | Arguments | Details |
|---|---|---|
| `set_psyop` | `name` (text, 1 to 100 characters); `psyop` (object: `sources`, `trigger`, `sort`, `stages`, `message`) | Makes a psyop, or replaces the one of that name, which keeps what it delivered. Refused, with why, where it has no source, a stage names an agent that is no ranker, or a number is out of range. A new psyop is enabled. |
| `get_psyop` | `name` (text) | A psyop as it was set, whether it is enabled, when it last ran and how that run ended, when it runs next, and where the last run failed, why. |
| `list_psyops` | `after`, `before`, `count` (optional) | The psyops, by name: each with whether it is enabled, its trigger, when it last ran and how that ended. |
| `remove_psyop` | `name` (text) | Removes a psyop, and what it remembers of what it delivered. Posts it put in the queue stay. Refused while it runs. |
| `enable_psyop` | `name` (text) | Has an interval psyop run on its interval again. |
| `disable_psyop` | `name` (text) | Stops a psyop running on its interval. `run_psyop` still runs it. |
| `run_psyop` | `name` (text); `wait_seconds` (number, optional: 0 to 3600, 300 where absent) | Runs a psyop now. Where the run ends in that time, answers how many posts were gathered, how many passed each stage, and how many were delivered, or why it failed. Otherwise answers that it runs still: `get_psyop` states its end, and the wait running out stops nothing. One run of a psyop at a time: a second is refused. |
| `list_rankers` | `after`, `before`, `count` (optional) | The agents a stage may name: those the template's `rankers` reaches, as the daemon has them now, each with its name, its template, its index and its tags. Whether one of them answers structured decisions is not known until it is asked. |
