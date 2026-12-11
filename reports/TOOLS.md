# X-Psychological-Operations' tools

The MCP tools the tool serves its agent, as [DESIGN.md](DESIGN.md)
proposes them. None is built.

They are in two tables: the tools that [use X itself](#using-x), and
[everything else](#everything-else), which is the tool's own.

An argument is required unless it is marked optional. An amount of
money is a number of US dollars: `0.005` is half a cent.

## Using X

Each of these is a call to X, as the account the agent is, unless the
tool answers it from what it keeps.

- **Each costs what X charges for it**, and the table says what that
  is, by X's price list as it was read on 2026-12-11. A read is charged
  for each post or user X gives back. A write is charged once.
- **X charges for one post or user once in a UTC day.** One X already
  charged for that day costs nothing when it is given again.
- **What is spent is counted against the quota**: the template's
  `quota_usd`, over the last 24 hours. A call is refused where what is
  left would not cover the most it could cost: of a list, `count` times
  the price.
- **Every answer states `cost`**, what the call did cost, and `left`,
  what is left of the quota.
- **`get_me`, `get_post` and `get_user` are answered from what the
  tool keeps**, where it holds a copy no older than `max_age_seconds`.
  That costs nothing, and the answer states when the copy was
  `fetched`. `max_age_seconds` is 86400 where absent, and `0` always
  asks X.
- **Each is an error while X is not set up**, which says what a person
  was asked for.
- **A list** takes `count`, 20 where absent and 100 at most, and
  `after`, the `next` an answer gave. X gives no way back, so there is
  no `before`.
- **The eight that write are served only where the template's `writes`
  is not `"none"`.** Where it is `"approved"`, a write waits for a
  person: the call answers the write's `id` and `state` `waiting`, and
  the agent is told what becomes of it. It costs nothing until X takes
  it.

| Tool | Arguments | Costs | Details |
|---|---|---|---|
| `get_me` | `max_age_seconds` (optional) | `0.010`, or nothing from a kept copy | The account this agent is: its id, its handle, its name. |
| `get_post` | `post_id` (text); `max_age_seconds` (optional) | `0.005`, or nothing from a kept copy | One post: its id, its author's handle, its text, when it was made, its counts, its pictures and videos by address, and the post it replies to, quotes or reposts. |
| `list_replies` | `post_id` (text); `count`, `after` (optional) | `0.005` for each post | The direct replies to a post, newest first, each as `get_post` states one, without its text. |
| `search_posts` | `query` (text); `count`, `after` (optional) | `0.005` for each post | X's recent search, the last seven days, for `query`, as X writes a query. Newest first. |
| `list_mentions` | `count`, `after` (optional) | `0.005` for each post | Posts that mention this account, newest first. |
| `list_timeline` | `count`, `after` (optional) | `0.005` for each post | This account's home timeline, newest first. |
| `get_user` | `handle` (text); `max_age_seconds` (optional) | `0.010`, or nothing from a kept copy | A user: its id, its handle, its name, its bio, its picture's address, and how many it follows and is followed by. |
| `list_following` | `handle` (text); `count`, `after` (optional) | `0.010` for each user | The accounts a user follows. |
| `list_followers` | `handle` (text); `count`, `after` (optional) | `0.010` for each user | The accounts that follow a user. |
| `list_bookmarks` | `count`, `after` (optional) | `0.005` for each post | This account's bookmarked posts. |
| `open_attachment` | `post_id` (text); `url` (text) | nothing | A picture or a video of a post, as content the agent sees. `url` is one `get_post` answered for that post. Of a video, the smallest version. It is fetched from its address, which is no call X charges for. |
| `create_post` | `text` (text, 280 characters at most) | `0.015`, or `0.200` where `text` holds a link | Posts, and answers the post's id. |
| `reply_to_post` | `post_id` (text); `text` (text, 280 at most) | `0.015`, or `0.200` where `text` holds a link | Replies to a post, once. A reply X refuses for the conversation's rules becomes a person's to post, and the answer says so. |
| `quote_post` | `post_id` (text); `text` (text, 280 at most) | `0.015`, or `0.200` where `text` holds a link | Quotes a post, once, and not one this account reposted. |
| `like_post` | `post_id` (text) | `0.015` | Likes a post, once. |
| `repost_post` | `post_id` (text) | `0.015` | Reposts a post, once, and not one this account quoted. |
| `bookmark_post` | `post_id` (text) | `0.005` | Bookmarks a post. |
| `follow_user` | `handle` (text) | `0.015` | Follows a user, once. |
| `unfollow_user` | `handle` (text) | `0.010` | Unfollows a user, which may then be followed again. |

X's price list names no price for a like, a repost, a follow or an
unfollow. The figures above take the first three to be its "User
Interaction: Create" and the last its "Interaction: Delete". That
reading is not confirmed.

## Everything else

These are the tool's own: its status, the writes that wait, the queue,
and the psyops.

- **Only `run_psyop` spends.** What a psyop's sources read is paid for
  as any read is, and counted against the same quota. No other tool
  here calls X.
- **A psyop runs when the agent runs it**, and at no other time. The
  tool has no timer, and `run_psyop` answers only when the run has
  ended.
- **A list** takes `after`, `before` and `count`, as every list of
  ours does, and answers `more_before` and `more_after`. `count` is 50
  where absent.
- **`list_writes` and `cancel_write` are served only where the
  template's `writes` is `"approved"`.**

| Tool | Arguments | Details |
|---|---|---|
| `get_status` | none | Whether X is set up; the account signed in, by its handle; each need that waits for a person; the quota, what was spent in the last 24 hours, what is left, and when the oldest of that spending leaves the 24 hours; how many posts are in the queue; how many writes wait. |
| `list_writes` | `after`, `before`, `count` (optional) | The writes that wait for a person, and those decided in the last day, by id: each with what it is, its text, the post or the user it is of, its `state` (`waiting`, `posted`, `rejected`, `failed`, `cancelled`), what it cost where it was posted, and why where it failed. |
| `cancel_write` | `id` (number) | Takes back a write that waits. One a person decided is an error. |
| `read_queue` | `after`, `before`, `count` (optional) | The posts in this agent's queue, in the order they came: each with its `post_id`, its `score`, the `psyop` that delivered it, that psyop's `message`, and when it was queued. Reading removes nothing. |
| `mark_handled` | `post_ids` (list of text) | Removes posts from the queue. All of them or none: one that is not in the queue is an error that names it. |
| `set_psyop` | `name` (text, 1 to 100 characters); `psyop` (object: `sources`, `sort`, `stages`, `message`) | Makes a psyop, or replaces the one of that name, which keeps what it delivered. Refused, with why, where it has no source, a stage names an agent that is no ranker, or a number is out of range. |
| `get_psyop` | `name` (text) | A psyop as it was set, when it last ran, how that run ended, what that run cost, and where it failed, why. |
| `list_psyops` | `after`, `before`, `count` (optional) | The psyops, by name: each with when it last ran and how that ended. |
| `remove_psyop` | `name` (text) | Removes a psyop, and what it remembers of what it delivered. Posts it put in the queue stay. Refused while it runs. |
| `run_psyop` | `name` (text) | Runs a psyop now, and answers when the run has ended: how many posts were gathered, how many passed each stage, how many were delivered, and what the run cost, or why it failed. It takes as long as the run takes, and a ranking may take an hour. Gathering ends where the quota would not cover the next page, and the run goes on with what it has, and says so. One run of a psyop at a time: a second is refused. |
| `list_rankers` | `after`, `before`, `count` (optional) | The agents a stage may name: those the template's `rankers` reaches, as the daemon has them now, each with its name, its template, its index and its tags. Whether one of them answers structured decisions is not known until it is asked. |
