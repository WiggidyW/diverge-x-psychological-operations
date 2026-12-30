# X-Psychological-Operations' tools

The MCP tools the tool serves its agent, as [DESIGN.md](DESIGN.md)
states them.

They are in two tables: the tools that [use X itself](#using-x), and
[everything else](#everything-else), which is the tool's own.

An agent has the tools its template gives it. `x_api` gives the 22
that use X's API: the first table, and the write queue's two.
`psyops` gives the 10 psyops' tools: those of a psyop, the one that
lists the agents a stage may ask, and the delivery queue's two.
`get_status` and `request_credits` are every agent's. A tool an agent
does not have is not listed, and cannot be called.

An argument is required unless it is marked optional. An amount of
money is a number of US dollars: `0.005` is half a cent.

## Using X

Each of these is a call to X, as the account the agent is, unless the
tool answers it from its cache.

- **Each costs what X charges for it**, and the table says what that
  is, by X's price list as it was read on 2026-12-11. A read costs
  what X gave back: each post, each user, and each picture or video
  beside a post, at its price, each time. A write is charged once.
- **A post is read without its author.** X gives one beside a post
  only when asked, and charges for it as for a user. A post states
  `author_id`, and `get_users` reads the users of ids.
- **A post's pictures and videos are read where `media` asks for
  them**, at `0.005` each. Without it a post states `media_count`.
- **Nothing is counted as free.** X says it charges for one post or
  user once in a UTC day, and calls that no promise, so each is
  counted each time.
- **What is spent is counted against the quota**: the template's
  `quota_usd`, over the last 24 hours. A call is refused where what is
  left would not cover the most it could cost: of a list, `count`
  posts, each with 4 pictures or videos where `media` is asked.
- **A call holds the most it could cost while it runs.** What one call
  holds is left to no other, and holds are taken one at a time: calls
  that run at once cannot together spend past the quota.
- **A call is covered by the X App's balance too**, after the quota:
  the credits of the app at X, which every agent's tool spends from.
  The most the call could cost is taken from it before X is asked,
  and what it did not spend is put back when it ends. A call it does
  not cover is refused, and says to call `request_credits`.
- **Every answer states `cost`**, what the call did cost, and `left`,
  what is left of the quota.
- **Every read is answered from the cache** where it holds what X
  answered the same call no longer ago than `max_age_seconds`. That
  costs nothing, and the answer states `cached` and when it was
  `fetched`. `max_age_seconds` is optional on every read: 900 where
  absent, 86400 at most, and `0` always asks X. What everyone may see
  is every agent's of this tool in the cache; `get_me`, a post read by
  its id, and whom a protected account follows or is followed by, are
  the account's alone.
- **Each is an error while X is not set up**, which says what is
  missing: the X App, or the account.
- **A list** takes `count`, 20 where absent and 100 at most, and
  `after`, the `next` an answer gave. X gives no way back, so there is
  no `before`.
- **X saying to wait** is an error that says until when.

| Tool | Arguments | Costs | Details |
|---|---|---|---|
| `get_me` | `max_age_seconds` (optional) | `0.010` | The account this agent is: its id, its handle, its name. |
| `get_post` | `post_id` (text); `media`, `max_age_seconds` (optional) | `0.005`, and `0.005` for each picture or video asked for | One post: its id, its author's id, its text, when it was made, its counts, how many pictures and videos it has, and the post it replies to, quotes or reposts. With `media`, its pictures and videos by address. |
| `list_replies` | `post_id` (text); `count`, `after`, `media`, `max_age_seconds` (optional) | `0.005` for each post of the conversation X gives | The direct replies to a post made in the last seven days, newest first, each as `get_post` states one. |
| `search_posts` | `query` (text); `count`, `after`, `media`, `max_age_seconds` (optional) | `0.005` for each post | X's recent search, the last seven days, for `query`, as X writes a query. Newest first. |
| `list_mentions` | `count`, `after`, `media`, `max_age_seconds` (optional) | `0.005` for each post | Posts that mention this account, newest first. |
| `list_timeline` | `count`, `after`, `media`, `max_age_seconds` (optional) | `0.005` for each post | This account's home timeline, newest first. |
| `get_user` | `handle` (text); `max_age_seconds` (optional) | `0.010` | A user: its id, its handle, its name, its bio, its picture's address, and how many it follows and is followed by. |
| `get_users` | `user_ids` (list of text, 1 to 100); `max_age_seconds` (optional) | `0.010` for each user X gives back | Users, by their ids, in the order asked, each as `get_user` states one: who wrote a post, by its `author_id`. `missing` lists the ids X has no user of. |
| `list_following` | `handle` (text); `count`, `after`, `max_age_seconds` (optional) | `0.010` for each user, and `0.010` for the user asked of | The accounts a user follows. |
| `list_followers` | `handle` (text); `count`, `after`, `max_age_seconds` (optional) | `0.010` for each user, and `0.010` for the user asked of | The accounts that follow a user. |
| `list_bookmarks` | `count`, `after`, `media`, `max_age_seconds` (optional) | `0.005` for each post | This account's bookmarked posts. |
| `open_attachment` | `post_id` (text); `url` (text); `max_age_seconds` (optional) | `0.005`, and `0.005` for each picture or video the post has | A picture or a video of a post, as content the agent sees. `url` is one `get_post` answered for that post with `media`. Of a video, the smallest version. The post is read with its media. The picture or video is fetched from its address, which X does not charge for, and is not cached. |
| `create_post` | `text` (text, 280 characters at most) | `0.015`, or `0.200` where `text` holds a link | Posts, and answers the post's id. |
| `reply_to_post` | `post_id` (text); `text` (text, 280 at most) | `0.015`, or `0.200` where `text` holds a link | Replies to a post, once. Queued for a person where X refuses it for the conversation's sake. |
| `quote_post` | `post_id` (text); `text` (text, 280 at most) | `0.015`, or `0.200` where `text` holds a link | Quotes a post, once, and not one this account reposted. Queued for a person where X refuses it for the conversation's sake. |
| `like_post` | `post_id` (text) | `0.015` | Likes a post, once. |
| `repost_post` | `post_id` (text) | `0.015` | Reposts a post, once, and not one this account quoted. |
| `bookmark_post` | `post_id` (text) | `0.005` | Bookmarks a post. |
| `follow_user` | `handle` (text) | `0.015`, and `0.010` for the user | Follows a user, once. |
| `unfollow_user` | `handle` (text) | `0.010`, and `0.010` for the user | Unfollows a user, which may then be followed again. |

- **A thing done once is refused a second time** before anything is
  spent.
- **A write X refuses is an error**, with X's reason, and costs
  nothing.
- **A reply or a quote X refuses because the account is no part of
  the conversation is kept for a person to post by hand**, in the
  write queue. The call answers `queued`, its `write_queue_id` and X's
  reason, costs nothing, and the post counts as done. People are asked
  5 minutes after the last one joined.
- **A write that names a user** looks the user up by its handle first,
  which is a read, cached as any is.

X's price list names no price for a like, a repost, a follow or an
unfollow. The figures above take the first three to be its "User
Interaction: Create" and the last its "Interaction: Delete". That
reading is not confirmed. Neither is that X charges for an author it
gives beside a post, which is why no read asks for one, nor for a
picture or a video beside a post, which this counts at `0.005`.

## Everything else

These are the tool's own: its status, the queue, and the psyops.

- **Only `run_psyop_gather` spends.** What a psyop's sources read is
  paid for as any read is, and counted against the same quota and the
  same balance. `request_credits` asks X what the balance is, which
  is not counted. No other tool here calls X.
- **A psyop runs when the agent runs it**, a step at a time, and at
  no other time. The tool has no timer, and each step's call answers
  only when the step has ended.
- **A list** takes `after`, `before` and `count`, as every list of
  ours does, and answers `more_before` and `more_after`. `count` is 50
  where absent.

| Tool | Arguments | Details |
|---|---|---|
| `get_status` | none | Whether X is set up, and what is missing where it is not; the account, by its handle; the quota, what was spent in the last 24 hours, what is left, what calls that run now hold of it (`held`), and when the oldest of that spending leaves the 24 hours; the X App's `balance` at X, as the tool keeps it, and when X stated it (`balance_fetched`); how many posts are in the queue; how many replies and quotes wait in the write queue; how many posts a person scrolled past in For You wait for a psyop to take them; and `nobody_asked`, with why, only where the tool may not ask people for anything. |
| `request_credits` | `minimum_usd` (number, from 0.001); `timeout_seconds` (number, optional: 1 to 7200, 1800 where absent) | Has a person bring the X App's balance at X to `minimum_usd`, and waits for them. Answers at once, with `already`, where it is that much. Otherwise people are asked, by a request that says how much to add and links to the frontend, which shows X's console; X is asked for the balance every 60 seconds, and at once when someone replies or clicks Check. Answers `met`, the `balance`, the `minimum` and `fetched`. A reply that says something ends the wait and is the answer: content, first that as JSON with `replied`, then the reply as written. An empty reply has the request made again where the balance is still short. An error when its time runs out. One tool of the image shows the console at a time; another's call asks nobody and watches the balance. Refused where the balance is short and the tool is not idle. |
| `list_delivery_queue` | `after`, `before`, `count` (optional) | The posts in this agent's queue, in the order they came: each with its `post_id`, its `score`, the `psyop` that delivered it, that psyop's `message`, and when it was queued. Reading removes nothing. |
| `mark_delivery_handled` | `post_ids` (list of text) | Removes posts from the queue. All of them or none: one that is not in the queue is an error that names it. |
| `list_write_queue` | `after`, `before`, `count` (optional) | The replies and quotes X would not take through its API, which wait for a person to post them by hand as this agent's account, the oldest first: each with its `id`, its `kind`, the `post_id` it replies to or quotes, its `text`, X's reason, and when it was queued. One a person has posted is listed no longer. |
| `remove_from_write_queue` | `id` (number) | Withdraws one from the write queue. No person is asked to post it, and the agent may reply to, or quote, that post again. One that is not there is an error. |
| `set_psyop` | `name` (text, 1 to 100 characters); `psyop` (object: `sources`, `sort`, `stages`, `message`; a stage is its `structured_decisions`, each a `score` or a `rank` with its `weight`, `agent` and `instructions`, and `output_threshold` and `output_top`) | Makes a psyop, or replaces the one of that name, which keeps what it delivered. A stage's structured decisions are weighed together: each one's scores are made shares of their total, weighed, and set against the best post, which is 1. A stage with none asks nobody. Refused, with why, where it has no source, a stage names an agent that is no known, or a number is out of range. |
| `get_psyop` | `name` (text) | A psyop as it was set, the most one run of it can cost, whether a step of it runs now, the progress of a run that is begun (the next stage, and how many posts wait for it), when it last ran, and how that ended. |
| `list_psyops` | `after`, `before`, `count` (optional) | The psyops, by name: each with when it last ran and how that ended. |
| `remove_psyop` | `name` (text) | Removes a psyop, and what it remembers of what it delivered. Posts it put in the queue stay. Refused while it runs. |
| `run_psyop_gather` | `name` (text); `timeout_seconds` (number, optional: 1 to 86400, 3600 where absent) | Begins a run: gathers the psyop's posts, and keeps them for its stages. Answers how many were gathered, what it cost, and the next stage. Refused where a run of the psyop is begun already. Refused, before anything is read, unless the psyop's `max_cost` is left of the quota and held by no other call, and the X App's balance covers it; it holds that much until it ends. A psyop with no stage delivers here. Where the psyop has a `for_you` source, a person is asked to scroll X's For You feed in the frontend and save posts, and the call waits for them for `timeout_seconds`; where that runs out, the call is an error and nothing is kept. |
| `run_psyop_stage` | `name` (text); `stage` (number, the first being 1) | Runs the next stage of the psyop's run, on what the step before it kept. Any stage but the next is refused, with which is next. Agents that differ are asked at once, and one agent its own structured decisions in the order written. Answers how many posts it was given and how many passed, and the next stage; and `failed`, the structured decisions that failed and were left out, each with why. Where every one failed, the stage is an error. The last stage delivers: what passed is queued, and nothing of the run is kept. A stage that fails is an error, changes nothing, and may be run again. |
| `run_psyop_cancel` | `name` (text) | Scraps the psyop's run: what it gathered, what a person saved for it from For You, and a step in progress, which is stopped. Answers whether there was anything to scrap, and what. |
| `list_structured_decision_agents` | `after`, `before`, `count` (optional) | The agents a stage may ask: those of this civilization the template's `structured_decision_agents` names, and those each civilization of its `structured_decision_civilizations` lists to the tool, as the civilizations have them now. Each with its `template` and `index`, which name it in a stage; its `relay`, where it is on another civilization, which goes with them; its `name`, for reading only; and its tags. `unreached` lists the civilizations that could not be asked. Whether one of them answers structured decisions is not known until it is asked. |
