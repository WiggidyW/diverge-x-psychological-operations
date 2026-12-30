# X-Psychological-Operations: how it works

Written 2026-12-11. This report says how X-Psychological-Operations
works as a Diverge tool: what it is, where its credentials come from,
how an agent reads and writes on X through it, what it caches and what
it counts as spent, and how posts are gathered and ranked. The tools
themselves are in [TOOLS.md](TOOLS.md).

A person registers the X App and signs an account in through the
tool's frontend, which is a browser: see
[the frontend](#12-the-frontend). The image's own document,
`.diverge/DIVERGE.md`, states each part as
it is built.

Statements about the old plugin come from its source
(`psychological-operations` at `fb6e830`). Statements about Diverge
come from its source (specification 1.0.4, SDK 1.0.3). Statements about
X come from what the old plugin's code does, and are not checked
against X's current documentation, with one exception: what X charges
was read from X's pricing page on 2026-12-11.

## 1. Conclusion

- **It is one tool, and each agent has its own.** An agent's tool is
  one X account: its tokens, its pipelines, its queue, its quota. The
  image's scope is `instance`.
- **X is reached through X's own API**, with OAuth 2.0 tokens, as the
  old plugin reaches it. No page of x.com is driven by a program.
- **The credentials are read from the tool's databases.** Nothing in
  this build puts them there, so until something does, every call to X
  answers that X is not set up.
- **The agent reads and writes freely, up to a quota of money.** The
  template says how many dollars the agent may spend at X in 24 hours,
  and the tool counts what each call costs.
- **Every read is cached**, for every agent of the tool at once, and a
  read answered from the cache costs nothing.
- **Every agent's tool spends from the X App's one balance at X.** The
  tool keeps what X states of it, refuses a call it does not cover,
  and has an agent ask a person for more.
- **A pipeline runs when the agent runs it, a step at a time**: a
  gather, then each stage in turn, the last of which delivers. The
  tool has no timer and no schedule, and is `lazy`. Running a thing
  at a time, or without waiting for it, is Background's work.
- **A ranking is a structured decision.** A pipeline hands its posts to
  one named agent as a structured decision, and reads the numbers that
  agent answers. That agent's image must be one that answers
  structured decisions, and none of the model loops in `diverge-agents`
  does today.
- **What survives a ranking is put in the agent's queue**, and the
  call that ran the pipeline answers how many posts that is.
- **The For You feed is a source**, of what a person scrolled past,
  once something shows a person X and keeps what went by.
- **Discord, Twitch and Python expressions are not carried over.**

## 2. What the old plugin is

The old plugin runs agents on X, Discord and Twitch from one program
on the operator's machine.

- **An agent is a tag.** The tag names an X account's OAuth tokens, a
  Discord bot, a browser profile, a queue and a quota.
- **X is the API.** Reading and writing go to `https://api.x.com/2`
  with each account's own OAuth 2.0 tokens, under one X App that the
  operator registers.
- **Every read is cached**, as the whole response, by the address
  asked, for 15 minutes, in one table that every agent shares. Only
  "who am I" is kept apart for each account.
- **A psyop is a pipeline.** It names sources (searches, the home
  timeline, mentions, the For You feed), filters and sorts what they
  give, scores the posts in stages through ObjectiveAI functions, and
  puts what survives in agents' queues.
- **A score is one number for each post**, from 0 to 1. A stage keeps
  posts above a threshold, the top few, or both.
- **A civilization runs the pipelines on their intervals** and wakes agents.
- **Writes are metered and never approved.** Each agent has a quota of
  tool calls for each hour, and does a thing to a post once.
- **X saying to wait is not handled**, and neither is what a call
  costs.

## 3. What this one is

| | |
|---|---|
| Image | `x-psychological-operations`, a tool |
| Scope | `instance`: one tool for each agent that has it |
| Mode | `lazy`: a call in progress keeps it running |
| Doors | MCP for its agent, and a frontend for a person |
| Keeps | its two databases, and nothing on disk |
| Network | outbound HTTPS to `api.x.com`, and to X's media hosts |

- **An agent is given it**, by its template being listed on the
  agent's record. The tool acts for the one agent that owns it.
- **One tool is one X account.**

### Arguments

```json
{
  "x_api": true,
  "psyops": true,
  "structured_decision_agents": { "instances": [], "tags": ["structured-decisions"] },
  "structured_decision_civilizations": { "ids": ["3xK9qT0aB2c"], "tags": [] },
  "quota_usd": 2.5,
  "requests": {
    "accounts": { "identities": [], "tags": ["people"] },
    "agents": { "instances": [], "tags": [] },
    "tools": { "instances": [], "tags": [] }
  }
}
```

- **`x_api`** and **`psyops`** say which of the tool's tools the agent
  has: those that use X's API itself, and the psyops'. Each is `true`
  or `false`, and required. A tool the agent does not have is not
  listed, and a call of it is refused as a call of a tool that is not
  there. Two tools are of neither, and every agent has them: the
  status, and the one that asks for credits. With both `false` those
  two are all there is, which is allowed. With `psyops` `false` the
  tool asks the civilization for nothing over agents or civilizations.
- **`structured_decision_agents`** says which agents of this civilization
  the tool may send a structured decision to: those listed, and
  those that carry any one of the tags. A pipeline's stage names one of
  them. Both lists are required, and with both empty it is none.
- **`structured_decision_civilizations`** says which other civilizations' agents
  it may ask as well: by the ids of this civilization's records
  of them, and by those records' tags. Both lists are required, and with
  both empty it is none. The request is relayed, and the other
  civilization judges it as the account its record names.
- **`quota_usd`** is how many US dollars the agent may spend at X in
  any 24 hours. It is required, so that nobody spends by leaving it
  out. See [the quota](#the-quota).
- **`requests`** says whom the tool may ask for what only a person can
  do: accounts, agents and tools, each by a list and by tags. Every list
  is required, and with all of them empty nobody is asked.
- **The civilization does not hold the tool to these.** It authorizes each
  request by the template's `authorizer`, and shows the tool whatever it
  asks for. So the tool asks only for what its arguments name, and never
  with an empty filter, which is everything.

### What it asks of the civilization

- To list the agents `structured_decision_agents` names, and to send one a
  structured decision.
- To list its records of the civilizations `structured_decision_civilizations`
  names, and to relay those two requests to them.
- To make a request of those `requests` names. One the authorizer refuses
  is the last the tool makes until it next starts, and the agent is told.

Nothing else: the tool sends its own agent no message.

## 4. The credentials

The tool reads two things, each from where it will be kept.

| What | Where | Shared by |
|---|---|---|
| The X App: its client id and secret | the image's database, table `x_app` | every tool of the image on the civilization |
| The account: its X id, its handle, its tokens, when they expire, their scopes | this tool's database, table `x_account` | nothing |

- **The frontend fills both**, when a person is done there: see
  [the frontend](#12-the-frontend).
- **The X App read is the newest one kept.**
- **A token is renewed by the tool**: one within 30 seconds of its
  expiry is renewed before a call, with the X App's credentials, and
  the pair X answers is written back. This is the one thing the tool
  writes of its credentials.
- **Where X refuses to renew**, the call is an error that says the
  account must be signed in again. Nothing is cleared.
- **With either missing**, every tool that calls X is an error that
  says which, and `get_status` says the same.
- **The secrets are kept as they are given.** Whoever can read the
  databases can read them.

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
    { "structured_decisions": [
        { "type": "score", "weight": 2, "agent": { "template": "aa11…", "index": 0 },
          "instructions": "How much does this post invite a thoughtful reply about protocol design?",
          "levels": ["Not at all", "A little", "Clearly", "Strongly"] },
        { "type": "rank", "weight": 1, "agent": { "template": "bb22…", "index": 0 },
          "instructions": "Which of these posts is most on the subject of protocol design?" }
      ], "output_threshold": 0.5 },
    { "structured_decisions": [
        { "type": "rank", "weight": 1, "agent": { "template": "aa11…", "index": 0 },
          "instructions": "Which of these posts is most worth replying to today?", "pool": 10, "rounds": 3 }
      ], "output_top": { "type": "fixed", "value": 5 } }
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
| `for_you` | the posts a person scrolled past in X's For You feed |

- **Each source reads `max_posts` at most**, 100 where absent and 500
  at most, and may carry a `filter`: least and most likes, reposts,
  replies and views, and least and most age in seconds.
- **`priority`** orders sources: posts of a lower number come first,
  and a source with none comes last. Within one priority, `sort`
  orders them: `newest`, `oldest`, `likes`, `reposts` or `replies`.
- **A post is taken once**, from the first source that gives it, and
  never one that an earlier run of the psyop delivered.
- **Gathering is paid for**, as any read is, and is answered from the
  cache as any read is. It is done a page at a time.
- **A gather holds the most it could cost, from its beginning to its
  end.** It is refused where that much is not left of the quota and
  free, before it reads anything or asks anyone. Gathers that run at
  once each hold their own, so together they cannot spend past the
  quota.
- **It takes as much from the X App's balance**, and is refused where
  the balance does not cover it. The balance gets back what the
  gather did not spend.
- **Who wrote the posts is read last, and only where a stage shows
  it**: the authors of the posts that were kept, each once, a hundred
  to a read. So are the posts' pictures and videos asked for only
  where a stage shows them.
- **A person comes before X.** A gather with a `for_you` source waits
  for its posts before it reads its other sources, so that one nobody
  scrolls for has cost nothing.
- **X's limits are kept.** Where X says to wait, the run waits.

### The For You feed

X's API does not give the For You feed. A person sees it at x.com,
in a browser, signed in.

- **A gather whose psyop has a `for_you` source waits for a
  person.** The tool goes into scroll mode: its frontend is X, as it
  is when idle, with a panel that has a Save button. A request
  stands, as the X App's and the account's do.
- **Nothing is captured until a person clicks Save**, as the old
  plugin settled on. A Save is the page at that moment, asked of the
  browser as a document, and read for its posts: each one's id, and
  what the page shows of its counts and its time.
- **A saved post is kept only where the psyop could take it**, in
  this tool's database, table `for_you`: it passes the source's
  filter by what the page showed, and the psyop has not delivered it.
- **The wait ends when the source's `max_posts` are kept**, or when
  the gather's time runs out: an hour unless the call says otherwise,
  24 hours at most. Run out, the call is an error, and nothing is
  kept.
- **A `for_you` source takes the newest that wait**, `max_posts` at
  most, reads those posts through the API, paid for and cached as any
  read is, and clears what it took, whatever came of it.
- **Its filter is applied before anything is paid for**, where it can
  be. Whatever fills the table may note beside an id what X's page
  showed of the post: its likes, reposts, replies and views, and when
  it was made. A post that fails the source's filter by those is
  cleared and never asked of X. The filter is applied again to what X
  answers, which is exact where the page's numbers are rounded.
- **What it does not take is cleared too**, unread and unpaid for. No
  source keeps anything from one run to the next. Only what a run
  meant to take and the quota did not cover stays, since X cannot be
  asked for it again.
- **The old plugin opened the browser as the psyop ran, and held the
  run until a person closed it**, with no number to reach. Here the
  wait ends by itself.
- **`get_status` says how many are saved.**

### Running

- **A run is its agent's to step through**, with three tools:
  `run_psyop_gather` begins one, `run_psyop_stage` runs its next
  stage, and `run_psyop_cancel` scraps it.
- **Steps go in order.** A gather is refused where a run is begun; a
  stage is refused before the gather, and unless it is the next one.
  Stages are numbered from 1.
- **What a step is to be given is kept, and nothing else**: after the
  gather, every post gathered; after a stage, what passed it.
- **The last stage delivers**, and nothing of the run is then kept. A
  psyop with no stage delivers at its gather.
- **A stage that fails changes nothing**: it is still the next step.
- **A cancel scraps the run**, and stops a step in progress.
- **Each call is its step**, and keeps the tool running while it
  lasts. One step of a psyop at a time.
- **Running a step at a time, every so often, or without waiting for
  it, is Background's work**: a job there calls it for the agent.

## 6. A ranking

A stage scores every post it is given, from 0 to 1, keeps those that
pass, and hands them to the next stage.

A stage is its **structured decisions**, and what it keeps. Each
structured decision asks one agent one thing of the stage's posts, and
has a weight. A stage with none asks nobody: every post is 1, in the
order the gather gave.

| A structured decision | Asks the agent | Scores a post |
|---|---|---|
| `score` | of each post, which of `levels` it is | where the answer falls among the levels: 0 at the first, 1 at the last |
| `rank` | of each pool of posts, which one | its share of its pool's choice, over the rounds |

### Several at once, and their weights

A `score` gives a post a number from 0 to 1 against its levels. A
`rank` gives it its share of a pool. The two are not alike as they
come, so each is made relative before they are weighed.

- **Each structured decision's scores are made shares**: divided by
  their total, so that they add up to 1 over the posts, whatever was
  asked and however many pools there were. Where the total is
  nothing, every post has an equal share.
- **A post's shares are weighed** by each decision's `weight`, and the
  mean is taken. Only the proportions between weights count.
- **The result is set against the stage's best post**, which is 1, so
  that a threshold means the same however many posts there are.
- **Shares, and not a stretch from the lowest to the highest**: scores
  that barely differ stay nearly alike, and a decision that scores
  every post alike says nothing of their order.
- **Agents that differ are asked at once. One agent is asked its
  decisions one after another, in the order they are written.**
- **A decision that fails is left out**, and the stage says which and
  why. Where every one fails, the stage fails.

### What the agent is sent

A structured decision is the civilization's own: a prompt, and questions,
each answered with numbers and never with words.

- **`score`** is one `score` question for each post, which is the
  structured decision of that name. The question is
  the post; its levels are the decision's `levels`. The agent answers a
  probability for each level, and the civilization's log states the score:
  each level's position weighed by its probability. Divided by the last
  position, that is the post's score.
- **`rank`** is one `choice` question for each pool. Its options are
  the pool's posts. The agent answers a probability for each option.
- **The prompt is the decision's `instructions`.**
- **A post is sent as its text.** `post_id`, `author`, `metrics` and
  `images`, each `false` unless the decision says otherwise, add its
  id and its address at X, who wrote it, its counts, and its pictures.
- **`author` and `images` cost at X**, since a post is read without
  either: where any decision has one, the gather reads it for every
  post. `post_id` and `metrics` cost nothing. A video is sent as its
  still.
- **Several questions go in one decision**: `batch` posts for `score`,
  20 where absent; every pool of a round for `rank`.

### Many posts, and rounds

- **What a `score` gives is fixed by its levels**, and what a `rank`
  gives is a share of what it was asked among. Both are made shares of
  the stage's posts before anything is kept, so a stage's scores are
  comparable within a run, and not from one run to the next.
- **With no more posts than `pool`, one question ranks them all**, and
  a post's score is the probability it was given.
- **With more, `rank` runs `rounds` rounds.** The first pools the
  posts in the order they came. Each later one sorts them by their
  score so far, best first, and pools neighbours, so that like meets
  like.
- **A post's score in a round** is the probability it was given, times
  how many posts its pool had, divided by `pool`: an even split is
  `1 / pool` in every pool, a short last one among them.
- **A post's score is the mean of its rounds.**

### What passes

- **`output_threshold`** keeps posts at or above a score, which is of
  the stage's best post: 0.5 keeps those at least half as good as it.
- **`output_top`** keeps the best few: `{"type": "fixed", "value": 5}`,
  or `{"type": "fraction", "value": 0.2}`, which rounds up.
- **Both** apply the threshold first.

### The agent that ranks

- **It is one the template's `structured_decision_agents` names**,
  or one a civilization of its `structured_decision_civilizations` lists to the
  tool. It is named in the structured decision by its template and its index, with
  the route to its civilization where that is another, and never by its
  name: a name may be given to another agent. Another is refused when
  the psyop is set, and `list_structured_decision_agents` answers who
  can be named. It is looked at again
  at every step of a run: a psyop that names an agent it may no longer ask
  is refused, before anything is spent, until it is set with another or
  that one may be asked again. A run that was begun is kept.
- **Its image must answer structured decisions.** Of the agents there
  are today, Objective-Superintelligence does, by putting the decision
  to voter agents and weighing their votes, and Python-Agent does, by a
  script. The model loops `cc`, `codex`, `openrouter`, `lone` and
  `hermes` do not, and the civilization refuses a decision sent to one.
- **A decision waits for that agent to be idle**, runs alone, and is
  no turn of its conversation. A sleeping agent is started by it.
- **The tool watches for the answer**: it reads the agent's log from
  its own decision to that decision's response, and nothing else.
- **No time is set on it.** The watch ends when the agent's run does.

### When a ranking fails

- **An agent that cannot be asked fails its structured decision at
  once**, with why: it answers no structured decisions, it takes no
  pictures, or the civilization does not let the tool reach it.
- **An agent whose run ends with no answer** fails its structured
  decision.
- **An answer is checked**, since the civilization checks none: one that
  leaves a question out, or gives a number of probabilities that is
  not the number of levels, fails its structured decision.
- **A stage fails where every one of its structured decisions does.**
  One that fails beside others that answer is left out, and the stage
  says so.
- **A failed run keeps what the failed stage was given**, and the next
  run begins there, so nothing is gathered twice.
- **The call that ran the psyop answers the failure**, and `get_psyop`
  states the last one.

## 7. The queue

- **What passes the last stage is put in the agent's queue**: each
  post, its score, the psyop, and the psyop's `message`.
- **A post is in the queue once.** One that is there keeps its place.
- **The agent reads it with `list_delivery_queue`**, acts, and removes what it
  has dealt with, with `mark_delivery_handled`.
- **Nothing leaves the queue by itself.**

## 8. Acting on X

### Reading

The agent reads X as its account: a post, its replies, a search, its
mentions, its timeline, a user, users by their ids, whom a user
follows and is followed by, its bookmarks, and a post's pictures and
videos.

- **A post is read without its author.** X gives one beside a post
  only when asked, and charges for it as for a user, which is twice
  what the post costs. A post states its author's id, and the agent
  reads the users of ids, a hundred at a time, for the posts whose
  authors matter to it.
- **A post's pictures and videos are read where the call asks for
  them**, since X gives each beside the post too. Without, a post
  states how many it has.

### Writing

A post, a reply, a quote, a like, a repost, a bookmark, a follow and
an unfollow.

- **The agent writes freely**, up to its quota and the X App's
  balance. Nothing waits for a person.
- **A thing is done to a post once.** One like, one reply, and one
  quote or repost; one follow of a user, which an unfollow frees. A
  repeat is refused before anything is spent.
- **Text is 280 characters at most.**
- **A write X refuses is an error**, with X's reason, save one.
- **A reply or a quote X refuses for the conversation's rules is kept
  for a person to post**, in the write queue: X's status 403, with a
  reason that holds `not allowed because`, which is what the old
  plugin matched. The call answers that it is queued, at no cost, and
  the post counts as done. The agent lists what waits, and may
  withdraw one.
- **People are asked 5 minutes after the last one joined**, so that an
  agent in the middle of many replies has them asked once. The timer
  is kept in the database, since a lazy tool is often stopped before
  it runs out, and is read when the tool next starts.

### The cache

Every read of X's API is cached, as the whole of what X answered.

- **It is in the image's database**, so every tool of the image shares
  what everyone may see: what one agent's tool read is what another's
  is answered, for the same call.
- **An entry is what X answered one address**, its path and its query.
  Every call of one endpoint asks the same fields, so a psyop's read
  and a tool's are one entry.
- **"Who am I" is kept for each account apart.** A timeline, mentions
  and bookmarks are apart already: the account's id is in their
  address.
- **So is a post read by its id**, and the list of whom a protected
  account follows or is followed by. A post is read without its
  author, so nothing says whether it is a protected account's, which
  only that account's followers may see. A search gives only what
  everyone may see, and is every tool's.
- **A read is answered from the cache** where the entry is no older
  than the call accepts: 15 minutes, unless the call says otherwise,
  and 24 hours at most.
- **Not kept:** an answer with nothing in it, and an answer that is a
  failure.
- **Pictures and videos are not cached.** They are fetched from their
  addresses, cost nothing at X, and would be most of the table.

### Cleaning the cache

The tool has no timer, so the cache is cleaned when it is written to,
which is the only time it grows.

- **An entry older than 24 hours is deleted**, and is never served.
- **The table holds 1 GiB of answers at most.** Past that, the
  oldest are deleted until it is under.
- **An answer over 1 MiB is not kept.**
- **What X charged for on an earlier day is deleted** in the same
  pass, and spending older than 24 hours when spending is recorded.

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
  a search that gives 100 posts costs 0.50 for them, and one that
  gives none costs nothing.
- **What X gives beside a post is counted too**: a user at 0.010, and
  a picture or a video at 0.005. X's page does not say that it
  charges for them; others report that it has since 2026-11-22. So
  the tool asks for no author, asks for pictures and videos only
  where they are wanted, and counts what it is given.
- **Nothing is counted as free.** X says it charges for one post or
  user once in a UTC day, and calls that a soft guarantee. The tool
  cannot know which X charged for: whatever else calls X with the App
  is not seen here. So each is counted each time, and where X charged
  less, the balance shows it when X is next asked.
- **A read answered from the cache costs nothing.**
- **The tool counts what each call costs**, by those prices, and
  keeps every count: when, which call, and how much.
- **The count is the tool's own.** X states no cost in its answers.
- **The quota is over the last 24 hours**, at every moment. What was
  spent leaves it 24 hours after it was spent.
- **A call is refused where what is left would not cover the most it
  could cost.** Of a list, that is its `count` posts, each with four
  pictures or videos where those are asked for. It is then charged
  what it did cost.
- **A call holds the most it could cost while it runs.** What is held
  is left to no other call, and holds are taken one at a time, in the
  tool's memory: a tool is one program for one agent. What a call did
  not spend of its hold is free again when it ends.
- **Every answer of a call to X says what it cost and what is left.**
- **What a psyop gathers is paid for**, and counted against the same
  quota.
- **The queue, the psyops' own tools and the status cost nothing.** A
  ranking is not X's, and is not counted here.
- **Prices are in the image.** When X changes them, the image is
  released again.

### The balance

The quota is one agent's. What X takes from is not: X bills the
account that registered the X App for every call made with it,
whichever agent's account made the call. What is left there is the
App's balance, and when it is gone X refuses every agent's calls.

- **X states the balance**, at `GET /2/usage/credits`, as what was
  bought and what was given. It states the cost of no call.
- **The tool keeps what X states, in the image's database**: one
  number for the App, and when X stated it. It keeps what was bought
  and what was given together, which is below nothing where the App
  owes.
- **A call takes the most it could cost from it before X is asked**,
  in one statement, where what is kept is under 60 seconds old and
  covers it. The statement does the arithmetic: nothing reads the
  balance to change it, so calls of many tools at once are all
  counted, and none takes past it.
- **One over 60 seconds old is asked of X first, by one tool at a
  time.** Whoever needs it takes a Postgres advisory lock in the
  image's database, looks again, since another may have asked
  meanwhile, and only then asks X. It writes what X states less what
  its call takes.
- **When a call ends, what it took and did not spend is put back**,
  in place. It is not put back where X was asked again since the
  call began: X's figure took the count's place then, and putting
  back would count it twice.
- **So the balance is the tools' count for a minute at most.** Each
  time X is asked, what X says replaces it: what else spent from the
  App, and what X charged less for, are both in it.
- **A call the balance does not cover is refused before X is asked**,
  after the quota is looked at. The refusal says what the call could
  cost and what the balance is, and names the tool that asks for
  more.
- **A balance X will not state refuses the call.**
- **The agent asks a person for credits**, with a tool that says the
  balance it wants and waits. Where the balance is short, the tool
  goes into a mode of its own, [credits](#12-the-frontend): a request
  stands that says how much to add, and the frontend shows X's
  console. X is asked for the balance every 60 seconds, and at once
  when the request is answered or a person says they are done.
- **A reply that says something is that tool's answer**, with the
  balance, whatever the balance is: it is for the agent to read. An
  empty one has the request made again where the balance is still
  short. The wait ends as an error after its time: half an hour
  where the call does not say, two hours at most.

## 9. What it keeps

| Where | What |
|---|---|
| The image's database | the X App's client id and secret, the cache, the App's balance at X and when X stated it, and the browser profile signed in at X's console |
| This tool's database | the account and its tokens, the psyops and how each last ran, the queue, what each psyop delivered, what a failed stage was given, what was done to which post and user, what was spent in the last 24 hours, and the posts a person scrolled past that no psyop has taken |
| Memory | the runs in progress |

- **A container that stops loses nothing but a run in progress**, which
  the next run takes up.
- **Kept without end:** what was done to which post and user, and what
  each psyop delivered. Each is an id a row, and the second goes when
  its psyop is removed.
- **A new release of the image begins with nothing.** The civilization keeps
  an image's database for that image's digest, and an agent's tool's
  database for a template made of it. So a release loses the X App,
  the account, the psyops and the queue, and each must be given again.

## 10. What it does not do

- **It drives no page of x.com**, and reads none.
- **It does not sign in, and passes no check X makes of a person.**
- **It hides nothing of what it is from X.** Its calls are the X App's,
  under the account's own authorization.
- **It does not go on when X says to stop.**
- **It makes no account, and joins none.** Whether an account that an
  agent writes as says so, and what it may write, are X's rules for
  the account's owner to keep.

## 11. Carried over, and not

| The old plugin | Here |
|---|---|
| An agent is a tag | An agent is the Diverge agent that has the tool |
| One X App for every agent | The same, kept for the image |
| Tokens kept for the X account | Kept for the agent's tool |
| Every read cached for 15 minutes, for every agent | The same, with 24 hours at most, a budget, and protected posts left out |
| One read asked different fields by a pipeline and by a tool | One set of fields for an endpoint |
| Psyops made by the operator's CLI | Made by the agent, with a tool |
| A psyop delivers to listed tags | It delivers to its own agent |
| Stages score through ObjectiveAI functions and profiles | Through a structured decision to one agent |
| A Swiss-system strategy, drawn by ObjectiveAI | `rank`, with `pool` and `rounds`, drawn here |
| Python in filters, sorts and caps | Not carried over |
| The For You feed, saved by hand in a browser the psyop opens and waits on until it is closed | The same Save, in the frontend's browser, which a gather waits on until enough is saved |
| Discord and Twitch | Not carried over |
| A reply X refused, posted by hand in a browser a person starts with a command, which follows them through X's page and detects the post | The same queue, delivered in the frontend when a timer runs out: the post's page, a Copy button, and Posted, with nothing detected |
| A quota of tool calls for each hour | A quota of dollars for any 24 hours |
| Psyops run on their intervals | A psyop runs when its agent runs it |
| No waiting when X limits | A read says until when, and a pipeline waits |
| The civilization's wake-up | The answer of the call |

## 12. The frontend

The frontend is a browser, in the tool's container, shown in the page
through VNC, with a draggable panel over it. It is built, and the
image's document states it in full. In short:

- **A tool is in one of six modes.** With no X App in the image, and
  holding the image's lock, it is in **X App** mode: the browser is
  X's developer console, in a profile of its own. With an App and no
  account, it is in **Account** mode: the browser is x.com, in the
  agent's profile. Otherwise it is **idle**, and the browser is X,
  signed in as the agent's account, for a person to use.
- **Three modes are an idle tool's.** In **Scroll** mode a psyop's
  gather waits for a person to save posts from For You. In **Deliver**
  mode people are asked to post what waits in the write queue: the
  browser is at the front post's page, and the panel holds its text,
  a Copy button and one button, Posted. In **Credits** mode people
  are asked to add credits to the X App: the browser is X's console,
  and the panel says how much to add and has one button, Check.
- **The modes have an order**: the X App and the account, then
  Scroll and Credits, then Deliver, then idle. A higher one takes a
  lower one's place: a gather's scroll or a request for credits cuts
  a delivery off, and the delivery's timer begins again for what is
  left. Scroll and Credits each wait for the tool to be idle, and
  neither takes the other's place.
- **Credits mode is not X App mode.** The browser is at the same
  console, in the same profile, and nothing of the App is asked for
  or taken: the App is registered once.
- **The console's sign-in is kept**, in the image's database, when
  its browser ends, once an App is saved, and put back each time a
  tool's browser starts at the console. It is the sign-in of the
  account that pays, and is removed from the container once kept.
- **One tool of the image shows the console at a time**, by the same
  lock that decides which one asks for the X App. Another that wants
  credits asks nobody and watches the balance, which the first is
  having raised.
- **One psyop is scrolled for at a time**, and another's gather waits
  in line until the one before it has ended.
- **A request stands while a mode asks for something**, as the grok
  bot's does: made again 3 seconds after someone answers it, and
  withdrawn when the thing is saved.
- **The X App is asked for by one tool of the image.** A tool that
  finds none takes a Postgres advisory lock in the image's database,
  looks again, and only then asks. The others wait, and show no
  browser while they do: only a note that another tool is asking.
- **Nothing a person does is detected.** The panel says what to do,
  offers what is pasted into X, takes the Client ID and the Client
  Secret back, and the person clicks Done. The old plugin read X's
  pages to follow a person through them; this reads none.
- **Signing in and approving are one mode.** The person signs in,
  clicks a button, and the tool sends the browser to X's approval
  page. X sends the browser back to the tool itself, which is in the
  same container.
- **The browser runs only while a person has the frontend open**, and
  the agent's sign-in at x.com is kept in its database between.

## 13. Not known

1. **Which agent ranks.** A ranking needs an agent that answers
   structured decisions. If the model loops are to rank, they must come
   to answer them first.
2. **Whether X's scopes and limits are today what the old plugin's
   code takes them to be.** The old plugin asks for no scope to read
   bookmarks, follows or likes by.
3. **What X charges for a like, a repost, a follow and an unfollow.**
   Its price list names none of them.
4. **Whether X charges for what it gives beside a post**: its
   author, and its pictures and videos. The tool asks for no author,
   and counts a picture or a video at 0.005. It can be known by
   comparing a count with the balance X states.
5. **What makes a post one "with a URL"**, which costs thirteen times
   another. The tool takes it to be any text X would make a link of.
6. **What a reply to a post that mentions the account costs.** X has a
   lower price, 0.010, for a post it calls summoned, and does not say
   here what makes one.
7. **Whether X states the App's balance to an agent's account's
   token**, what it charges for stating it, and how soon the balance
   shows a call. Where X does not state it, every call that spends is
   refused: it is the first thing to try against X.
