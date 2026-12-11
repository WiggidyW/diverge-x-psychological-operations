# X-Psychological-Operations: how it works

Written 2026-12-11. This report says how X-Psychological-Operations
will work as a Diverge tool: what it is, how it is set up without
anyone opening its frontend unasked, how posts are gathered and ranked,
and how an agent acts on X through it. The tools themselves are in
[TOOLS.md](TOOLS.md).

Nothing here has been built or run. Statements about the old plugin
come from its source (`psychological-operations` at `fb6e830`).
Statements about Diverge come from its source (specification 1.0.4, SDK
1.0.3). Statements about X come from what the old plugin's code does
and from the documents kept beside it, and are not checked against X's
current documentation, with one exception: what X charges was read
from X's pricing page on 2026-12-11.

## 1. Conclusion

- **It is one tool, and each agent has its own.** An agent's tool is
  one X account: its sign-in, its pipelines, its queue. The image's
  scope is `instance`, as Notes' and Requests' is.
- **X is reached through X's own API**, with OAuth 2.0, as the old
  plugin reaches it today. No page of x.com is driven by a program.
- **Nothing is set up in advance.** A tool that lacks something a
  person must give it asks for it, with a request that links to its
  frontend, and goes on once it is given. A person opens the frontend
  only when a request sends them there.
- **A ranking is a structured decision.** A pipeline hands its posts to
  one named agent as a structured decision, and reads the numbers that
  agent answers. That agent's image must be one that answers
  structured decisions, and none of the model loops in `diverge-agents`
  does today.
- **What survives a ranking is put in the agent's queue**, and the
  call that ran the pipeline answers how many posts that is.
- **A pipeline runs when the agent runs it**, and the call answers
  when the run has ended. The tool has no timer and no schedule, and
  is `lazy`. Running a thing at a time, or without waiting for it, is
  another tool's work.
- **Writes can be held for a person.** The template says whether the
  agent may not write, may write once a person approves each write, or
  may write freely.
- **The quota is money.** The template says how many dollars the agent
  may spend at X in 24 hours, and the tool counts what each call costs.
  A read answered from what the tool keeps costs nothing.
- **Discord, Twitch, the For You feed and Python expressions are not
  carried over.**

## 2. What the old plugin is

The old plugin runs agents on X, Discord and Twitch from one program
on the operator's machine.

- **An agent is a tag.** The tag names an X account's OAuth tokens, a
  Discord bot, a browser profile, a queue and a quota.
- **X is the API.** Reading and writing go to `https://api.x.com/2`
  with each agent's own OAuth 2.0 tokens, under one X App that the
  operator registers. The embedded browser is for a person: to sign in,
  to consent, and to post by hand what the API refused.
- **A psyop is a pipeline.** It names sources (searches, the home
  timeline, mentions, the For You feed), filters and sorts what they
  give, scores the posts in stages through ObjectiveAI functions, and
  puts what survives in agents' queues.
- **A score is one number for each post**, from 0 to 1. A stage keeps
  posts above a threshold, the top few, or both.
- **A daemon runs the pipelines on their intervals** and wakes agents.
  Nothing on X wakes an agent by itself.
- **Writes are metered and never approved.** Each agent has a quota of
  reads and writes for each hour, and does a thing to a post once.

## 3. What this one is

| | |
|---|---|
| Image | `x-psychological-operations`, a tool |
| Scope | `instance`: one tool for each agent that declares it |
| Mode | `lazy`: a call in progress and a request held open each keep it running |
| Doors | MCP for its agent, and a frontend for a person |
| Keeps | its database, and nothing on disk |
| Network | outbound HTTPS to `api.x.com` |

- **An agent declares it as a dependency.** A standalone tool of the
  image does not start, as Notes' does not: the tool acts for the one
  agent that owns it.
- **One tool is one X account.** Two agents that are to be one account
  each sign in to it. Nothing joins them.
- **There is no browser in the container**, and so no profile to keep.
  A person uses their own browser.

### Arguments

```json
{
  "targets": [{ "accounts": "any" }],
  "rankers": { "any_tags": ["ranker"] },
  "writes": "approved",
  "quota_usd": 2.5
}
```

- **`targets`** says whom the tool may ask to set it up and to approve
  writes: the same rules Requests takes, each a kind and a reach.
- **`rankers`** says which agents the tool may send a structured
  decision to: a reach over agents, by tags or by a list. A pipeline's
  stage names one of them.
- **`writes`** is `"none"`, `"approved"` or `"free"`. It is required,
  so whoever makes the template chooses.
- **`quota_usd`** is how many US dollars the agent may spend at X in
  any 24 hours. It is required, so that nobody spends by leaving it
  out. See [the quota](#the-quota).

### What it asks of the daemon

- To send a message to the agent it is attached to.
- To send a message to, and to list, the agents `rankers` reaches.
- To make a request of what `targets` reaches.

## 4. Set-up, from nothing

A tool starts with nothing but its arguments. Each thing it lacks is a
**need**, and a need is met by a person.

| Need | Met when | Kept in |
|---|---|---|
| The X App | a person gives its client id and secret | the image's database, for every tool of the image on the daemon |
| The sign-in | a person authorizes the X account | this tool's database |
| A write to approve | a person approves or rejects it | this tool's database |
| A reply to post by hand | a person says it is posted, or gives it up | this tool's database |

### The request

While any need stands, the tool holds one request open, made of
`targets`. It is text, with a link to the tool's own frontend:

```text
X-Psychological-Operations for the agent `riddler` needs a person:
register the X App, and sign in to X.
[Open its frontend](diverge://dependency-tools/77aa/9f2c/0/frontend)
```

- **One request for each tool**, which says every need that stands.
  When the needs change, it is withdrawn and made again.
- **An answer is not read for what it says.** It makes the tool look
  again, and a need that still stands is asked again.
- **It is withdrawn when no need stands.**
- **The daemon keeps a request only while the tool holds it open.** A
  request held open keeps the tool running by itself.
- **A link is a `diverge://` address.** The viewer opens it at the
  tool's frontend tab. The person needs the daemon's `frontend` grant
  over the tool.

### What the agent sees meanwhile

- **A tool that needs X answers that it is not set up**, says which
  needs stand, and says a person was asked. The agent has nothing to
  do.
- **The agent is told when it is**: see [the messages](#8-the-messages).
- **`get_status` answers the same at any time.**

### The X App

One X App serves every tool of the image on a daemon. It is the
developer account that X bills.

1. The frontend states what to register at X's developer console: a
   confidential client with OAuth 2.0, the callback address below, and
   the scopes.
2. The person pastes the client id and the client secret.
3. The tool keeps them. They are checked by the first sign-in, since
   nothing else can check them.

### The sign-in

OAuth 2.0 with PKCE, as the old plugin does it, with the person's own
browser in place of an embedded one.

1. The frontend shows a link to X's authorization page, made for this
   sign-in.
2. The person opens it in a browser that is signed in to X as the
   account the agent is to be, and approves.
3. X sends the browser to the callback address,
   `http://127.0.0.1:14978/x-psychological-operations/callback`, with a
   code. Nothing listens there: the page does not load, and the code is
   in its address.
4. The person copies that address and pastes it into the frontend.
5. The tool checks it is the answer to its own link, exchanges the
   code for tokens, and asks X whose they are. The frontend says
   `Signed in as @handle`.

- **Tokens are renewed by the tool.** Where X refuses to renew them,
  the sign-in is a need again.
- **The scopes follow `writes`.** A tool that may not write asks X for
  nothing it could write with.
- **A person does every step X puts in front of a person**: the
  sign-in itself, and any check X makes of who is there.
- **The callback could come straight to the tool** where a provider
  exposes it at a public address. That is not designed here.

## 5. A pipeline

A pipeline, a **psyop**, is the agent's own. The agent makes it with a
tool, and it delivers to that agent.

```json
{
  "sources": [
    { "type": "search", "query": "from:vitalikbuterin -is:retweet", "max_posts": 100, "priority": 10 },
    { "type": "mentions", "max_posts": 50, "filter": { "min_likes": 2 } }
  ],
  "sort": "newest",
  "stages": [
    { "type": "rate", "agent": { "name": "judge" },
      "instructions": "How much does this post invite a thoughtful reply about protocol design?",
      "levels": ["Not at all", "A little", "Clearly", "Strongly"],
      "output_threshold": 0.5 },
    { "type": "rank", "agent": { "name": "judge" },
      "instructions": "Which of these posts is most worth replying to today?",
      "pool": 10, "rounds": 3,
      "output_top": { "type": "fixed", "value": 5 } }
  ],
  "message": "Worth a reply."
}
```

### Gathering

| Source | What it reads |
|---|---|
| `search` | X's recent search, the last seven days, for `query` |
| `timeline` | the account's home timeline, newest first |
| `mentions` | posts that mention the account |

- **Each source reads `max_posts` at most**, and may carry a `filter`:
  least and most likes, reposts, replies and views, and least and most
  age.
- **`priority`** orders sources: posts of a lower number come first.
  Within one priority, `sort` orders them: `newest`, `oldest`, `likes`,
  `reposts` or `replies`.
- **A post is taken once**, from the first source that gives it, and
  never one that an earlier run of the psyop delivered.
- **X's limits are kept.** Where X says to wait, the run waits, and
  says so in its outcome.
- **Gathering is paid for**, as any read is: see
  [the quota](#the-quota). It is done a page at a time, and it ends
  where the quota would not cover the next page. The run goes on with
  what it gathered, and its outcome says so.

### Running

- **A psyop runs when its agent runs it**, with `run_psyop`, and at no
  other time. The tool has no timer, and a psyop has no trigger.
- **The call is the run.** `run_psyop` answers when the run has ended,
  with its outcome, and takes as long as the run takes. The call keeps
  the tool running meanwhile, which is why the image may be `lazy`.
- **A call that is dropped ends its run.** What a stage was given is
  kept, as it is when a run fails, and the next run begins there.
- **Running a psyop at a time, every so often, or without waiting for
  it, is another tool's work**: one that calls `run_psyop` for the
  agent. That tool is not built.

## 6. A ranking

A stage scores every post it is given, from 0 to 1, keeps those that
pass, and hands them to the next stage. A stage with an `agent` asks
that agent, with a structured decision.

| Stage | Asks the agent | A post's score |
|---|---|---|
| `bare` | nothing | 1 |
| `rate` | of each post, which of `levels` it is | where the answer falls among the levels: 0 at the first, 1 at the last |
| `rank` | of each pool of posts, which one | the share of the choice it was given |

### What the agent is sent

A structured decision is the daemon's own: a prompt, and questions,
each answered with numbers and never with words.

- **`rate`** is one `score` question for each post. The question is
  the post; its levels are the stage's `levels`. The agent answers a
  probability for each level, and the daemon's log states the score:
  each level's position weighed by its probability. Divided by the last
  position, that is the post's score.
- **`rank`** is one `choice` question for each pool. Its options are
  the pool's posts. The agent answers a probability for each option,
  and that is each post's score: within one pool they sum to 1.
- **The prompt is the stage's `instructions`.**
- **A post is sent as its text.** `author`, `metrics` and `images`,
  each `false` unless the stage says otherwise, add who wrote it, its
  counts, and its pictures.
- **Several questions go in one decision**: `batch` posts for `rate`,
  20 where absent; every pool of a round for `rank`.

### Many posts, and rounds

- **`rate` scores are comparable from one run to the next**, since the
  levels are fixed. A threshold means the same every time.
- **`rank` scores are comparable only within a run.** With no more
  posts than `pool`, one question ranks them all, which is the old
  plugin's vector score.
- **With more, `rank` runs `rounds` rounds**, as a Swiss tournament
  does: each round pools posts whose scores so far are alike, and a
  post's score is the mean of what its rounds gave it. How pools are
  drawn is to be settled when it is built.

### What passes

- **`output_threshold`** keeps posts at or above a score.
- **`output_top`** keeps the best few: `{"type": "fixed", "value": 5}`,
  or `{"type": "fraction", "value": 0.2}`.
- **Both** apply the threshold first.

### The agent that ranks

- **It is one the template's `rankers` reaches**, named in the stage by
  its name or by its template and index. Another is refused when the
  psyop is set, and `list_rankers` answers who can be named.
- **Its image must answer structured decisions.** Of the agents there
  are today, Objective-Superintelligence does, by putting the decision
  to voter agents and weighing their votes, and Python-Agent does, by a
  script. The model loops `cc`, `codex`, `openrouter`, `lone` and
  `hermes` do not, and the daemon refuses a decision sent to one.
- **A decision waits for that agent to be idle**, runs alone, and is
  no turn of its conversation. A sleeping agent is started by it.
- **The tool watches for the answer.** It reads the response that
  carries its decision's id, and nothing else.

### When a ranking fails

- **An agent that cannot be asked fails the run at once**, with why:
  it answers no structured decisions, it takes no pictures, or the
  daemon does not let the tool reach it.
- **An agent that does not answer** in an hour, or whose run ends with
  no answer, fails the run.
- **A failed run keeps what the failed stage was given**, and the next
  run begins there, so nothing is gathered twice.
- **The call that ran the psyop answers the failure**, and `get_psyop`
  states the last one.

## 7. The queue

- **What passes the last stage is put in the agent's queue**: each
  post, its score, the psyop, and the psyop's `message`.
- **A post is in the queue once.** One that is there keeps its place.
- **The agent reads it with `read_queue`**, acts, and removes what it
  has dealt with, with `mark_handled`.
- **Nothing leaves the queue by itself.**

## 8. The messages

The tool tells its agent things with a message, as Messenger and Notes
do: one line, between two tags.

```text
<X-Psychological-Operations>
Write 4 was posted
</X-Psychological-Operations>
```

| Line | When |
|---|---|
| `X is set up` | the last need of set-up was met |
| `X needs a person` | a need came to stand: the sign-in lapsed |
| `Write N was posted` | a person approved it, and X took it |
| `Write N was rejected` | a person rejected it |
| `Write N failed` | a person approved it, and X refused it |

- **A message says no more than its line.** What waits, and why a
  thing failed, are what the tools answer.
- **A run sends no message.** The answer of the call that ran it says
  what was delivered, or why it failed.
- **A message starts an agent that is not running.**

## 9. Acting on X

### Reading

The agent reads X as its account: a post, its replies, a search, its
mentions, its timeline, a user, whom a user follows and is followed
by, its bookmarks, and a post's pictures and videos.

### Writing

A post, a reply, a quote, a like, a repost, a bookmark, a follow and
an unfollow.

| `writes` | A write |
|---|---|
| `"none"` | is not a tool the agent has |
| `"approved"` | waits for a person, and is done when one approves |
| `"free"` | is done at once |

- **A write that waits answers its number at once.** The request to
  `targets` says that writes wait, the frontend shows each in full with
  what it replies to, and a person approves or rejects it there. The
  agent is told what became of it.
- **A thing is done to a post once.** One like, one reply, and one
  quote or repost; one follow of a user.
- **Text is 280 characters at most.**
- **A reply X refuses for the conversation's rules is a person's to
  post.** The old plugin has a person post it in the embedded browser.
  Here it becomes a need: the frontend shows the text and the post, and
  a person posts it themselves and says so, or gives it up.

### The quota

The quota is money: `quota_usd`, the most the agent may spend at X in
any 24 hours.

X sells its API by use. Its developer account buys credit, and X takes
from it for each call. These are X's prices for what the tool does, as
X's pricing page stated them on 2026-12-11:

| X charges | For | US dollars |
|---|---|---|
| Posts: Read | each post a read gives back | 0.005 |
| User: Read | each user a read gives back | 0.010 |
| Following/Followers: Read | each user such a list gives back | 0.010 |
| Post: Create | a post, a reply or a quote | 0.015 |
| Post: Create (with URL) | one whose text holds a link | 0.200 |
| User Interaction: Create | a like, a repost or a follow, as this report reads it | 0.015 |
| Interaction: Delete | an unfollow, as this report reads it | 0.010 |
| Bookmark | a bookmark | 0.005 |

- **A read is charged for what it gives back**, and not for the call:
  a search that gives 100 posts costs 0.50, and one that gives none
  costs nothing.
- **X charges for one post or user once in a UTC day.** One that was
  charged for costs nothing when X gives it again before midnight UTC.
  X calls this a soft guarantee.
- **The tool counts what each call costs**, by those prices and that
  rule, and keeps every count: when, which call, for how many posts
  and users, and how much.
- **The count is the tool's own.** X states no cost in its answers.
  What X holds is the developer account's balance, which every tool of
  the image draws on.
- **What X charged for today is kept for the image**, since the X App
  is one for every tool of the image: a post one agent's tool paid for
  costs another's nothing that day.
- **The quota is over the last 24 hours**, at every moment. What was
  spent leaves it 24 hours after it was spent.
- **A call is refused where what is left would not cover the most it
  could cost.** Of a list, that is its `count` times the price. It is
  then charged what it did cost.
- **A read answered from what the tool keeps costs nothing.** The tool
  keeps each post and user X gives it, with when. `get_me`, `get_post`
  and `get_user` answer a kept copy that is young enough, and say when
  it was fetched. How old it may be is the call's to say, and a day
  where it does not.
- **A write that waits for a person costs nothing until X takes it.**
  One that the quota no longer covers when it is approved fails, and
  says so.
- **Every answer of a call to X says what it cost and what is left.**
- **What a psyop gathers is paid for**, and counted against the same
  quota.
- **The queue, the psyops' own tools and the status cost nothing.** A
  ranking is not X's, and is not counted here.
- **Prices are in the image.** When X changes them, the image is
  released again.

## 10. What it keeps

| Where | What |
|---|---|
| The image's database | the X App's client id and secret, and which posts and users X charged for in the current UTC day |
| This tool's database | the sign-in's tokens, the psyops and when each last ran, the queue, what each psyop delivered, what a failed stage was given, what was done to which post, the writes that wait, each post and user X gave it and when, and every count of money spent |
| Memory | the request it holds open, and the runs in progress |

- **The secrets are kept as they are given.** Whoever can read the
  databases can read them.
- **A kept post or user is this tool's alone.** An account sees posts
  that another does not, so no tool answers from another's copies.
- **A container that stops loses nothing but a run in progress**, which
  the next run takes up.

## 11. What it does not do

- **It drives no page of x.com**, and reads none.
- **It does not sign in, and passes no check X makes of a person.**
- **It hides nothing of what it is from X.** Its calls are the X App's,
  under the account's own authorization.
- **It does not go on when X says to stop.**
- **It makes no account, and joins none.** Whether an account that an
  agent writes as says so, and what it may write, are X's rules for
  the account's owner to keep.

## 12. Carried over, and not

| The old plugin | Here |
|---|---|
| An agent is a tag | An agent is the Diverge agent that declares the tool |
| One X App for every agent | The same, kept for the image |
| Sign-in in an embedded browser | In the person's own browser, with the address pasted back |
| Psyops made by the operator's CLI | Made by the agent, with a tool |
| A psyop delivers to listed tags | It delivers to its own agent |
| Stages score through ObjectiveAI functions and profiles | Through a structured decision to one agent |
| A Swiss-system strategy | `rank`, with `pool` and `rounds` |
| Python in filters, sorts and caps | Not carried over |
| The For You feed, saved by hand in the browser | Not carried over |
| Discord and Twitch | Not carried over |
| A reply X refused, posted by hand in the browser | A need, met in the frontend |
| Writes never approved | `writes` says |
| A quota of reads and writes for each hour | A quota of dollars for any 24 hours |
| Psyops run on their intervals | A psyop runs when its agent runs it |
| No waiting when X limits | It waits |
| The daemon's wake-up | The message |

## 13. To be decided

1. **Whether each agent is to have its own tool.** A shared one would
   let one sign-in serve several agents, and would need a rule for
   whose queue a post goes to.
2. **What `writes` is where the template does not say.** It is
   required here, so that nobody gets `"free"` by leaving it out.
3. **Which agent ranks.** A ranking needs an agent that answers
   structured decisions. If the model loops are to rank, they must come
   to answer them first.
4. **How a round's pools are drawn**, and whether a `rank` score is to
   be made comparable across runs.
5. **Whether the callback should come straight to the tool**, through
   an exposure, in place of the pasted address.
6. **Whether X's scopes and limits are today what the old plugin's
   code takes them to be.** That is to be read from X before anything
   is built.
7. **What X charges for a like, a repost, a follow and an unfollow.**
   Its price list names none of them. This report takes the first
   three to be "User Interaction: Create" and the last "Interaction:
   Delete".
8. **Whether X charges for what comes beside a post.** A post is read
   with its author, and X's price list does not say whether that
   author is a user read. The tool's count is exact only once that is
   known, and it can be known by comparing a count with the balance X
   states.
9. **What a reply to a post that mentions the account costs.** X has a
   lower price, 0.010, for a post it calls summoned, and does not say
   here what makes one.
10. **Whether a write that waits keeps the tool running.** It does
    while the request for it is held open, and the request is.
