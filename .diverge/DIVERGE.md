---
{
  "type": "tool",
  "name": "x-psychological-operations",
  "description": "Lets an agent read and write on X as one account, within a budget, and gather and rank posts with other agents.",
  "schema": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "title": "Arguments",
    "description": "The arguments an X-Psychological-Operations tool is made with:\nwhich of its tools the agent has, which agents may rank for it, how\nmuch it may spend at X, and whom it may ask for what only a person\ncan do. All six are required.",
    "type": "object",
    "properties": {
      "x_api": {
        "description": "Whether the agent has the tools that use X's API itself: the\nreads, as `get_post` and `search_posts`, the writes, as\n`create_post` and `like_post`, and the write queue's. With\n`false` none of them is listed, and none can be called.",
        "type": "boolean"
      },
      "psyops": {
        "description": "Whether the agent has the psyops' tools: those that set a\npsyop and run it, the one that lists the agents a stage may\nask, and the delivery queue's. With `false` none of them is\nlisted, none can be called, and the tool asks the civilization for\nnothing over the agents and civilizations below. Whatever these two\nsay, the agent has `get_status` and `request_credits`.",
        "type": "boolean"
      },
      "structured_decision_agents": {
        "description": "The agents of this civilization a psyop's stage may ask to rank its\nposts. One of: the word `\"any\"`, every agent; a list,\n`{\"agents\": [{\"template\": \"…\", \"index\": 0}]}`, exactly those;\nor tags, `{\"any_tags\": [\"structured-decisions\"]}`, those that\ncarry them. A list of none, `{\"agents\": []}`, is no agent. The\ntool may list those agents and send them a structured decision,\nand no others of this civilization. The agent the tool is of is never\nasked, whatever this reaches: it is the one waiting.",
        "$ref": "#/$defs/Reach_AgentsListed"
      },
      "structured_decision_civilizations": {
        "description": "The other civilizations whose agents a psyop's stage may ask as well,\nby this civilization's records of them. One of: the word `\"any\"`,\nevery record; a list, `{\"ids\": [\"3xK9qT0aB2c\"]}`, exactly\nthose; or tags of the records, `{\"any_tags\": [\"judges\"]}`. A\nlist of none, `{\"ids\": []}`, is no civilization: a stage then asks\nagents of this civilization alone. The tool may relay to those\ncivilizations and list its records of them. Whichever agents one of\nthem lists to the account its record names may be asked.",
        "$ref": "#/$defs/Reach_CivilizationsListed"
      },
      "quota_usd": {
        "description": "The most the agent may spend at X in any 24 hours, in US\ndollars: 0.001 at least. What a call costs is counted by X's\nprice list, and a call the rest of this would not cover is\nrefused.",
        "type": "number",
        "format": "double",
        "minimum": 0.001,
        "maximum": 1000000000.0
      },
      "requests": {
        "description": "Whom the tool may ask, with a request that links to its\nfrontend, for what only a person can do: register the X App,\nsign the agent's X account in, scroll X's For You feed for a\npsyop, and post what X would not take from a program. A list of\nnone asks nobody, and a person has to know to open the\nfrontend.",
        "type": "array",
        "items": {
          "$ref": "#/$defs/Request"
        }
      }
    },
    "additionalProperties": false,
    "required": [
      "x_api",
      "psyops",
      "structured_decision_agents",
      "structured_decision_civilizations",
      "quota_usd",
      "requests"
    ],
    "examples": [
      {
        "x_api": true,
        "psyops": true,
        "structured_decision_agents": {
          "any_tags": [
            "structured-decisions"
          ]
        },
        "structured_decision_civilizations": {
          "ids": []
        },
        "quota_usd": 2.5,
        "requests": [
          {
            "accounts": "any"
          }
        ]
      }
    ],
    "$defs": {
      "Reach_AgentsListed": {
        "anyOf": [
          {
            "type": "string",
            "const": "any"
          },
          {
            "$ref": "#/$defs/AgentsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "AgentsListed": {
        "description": "Exactly the agents listed, as a grant's `within` names them: the\nobject `{\"agents\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is a [`Key`]: the template and index that are one agent's on the civilization holding it.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
        "type": "object",
        "properties": {
          "agents": {
            "description": "The agents reached.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/Key"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "agents"
        ]
      },
      "Key": {
        "description": "One agent a grant reaches, by what names it once and for all on the\ncivilization that holds it: the template it was made from and its number\namong every agent that civilization ever made from that template. The\npair is given to nothing else ever, so a listed agent that is\ndeleted is reached by nothing after. No name is carried: a name is\noptional and may be given again, and a grant must not come to reach\nanother agent by one being renamed. No other member decodes.",
        "type": "object",
        "properties": {
          "template": {
            "description": "The template the agent was made from, by id.",
            "type": "string"
          },
          "index": {
            "description": "The agent's number among all agents the civilization ever made from\nthat template.",
            "type": "integer",
            "format": "uint64",
            "minimum": 0
          }
        },
        "additionalProperties": false,
        "required": [
          "template",
          "index"
        ]
      },
      "Tags": {
        "description": "Which of a kind a grant reaches, by their tags: those carrying\nevery one of `all_tags` and any one of `any_tags`. A member that\nis empty is absent, and passes everything; both empty is every one\nof the kind, which `\"any\"` says more plainly. Read as a TEST, as\nthe civilization reads a `within`: a thing passes when it passes every\nmember given. The two words are the ones every list filter of the\ncivilization's already has, so a grant here and a grant of the civilization's\nread tags the same way. No other member decodes: a `within` that\nnamed something beside its tags would otherwise read as no tags at\nall, which is everything, and a grant must never widen by being\nmisread. Naming records is the other form of a\n[`Reach`](super::Reach), and is never written with this one.",
        "type": "object",
        "properties": {
          "all_tags": {
            "description": "Every one of these among the thing's tags. Absent when empty,\nand then any tags.",
            "type": "array",
            "items": {
              "type": "string"
            }
          },
          "any_tags": {
            "description": "Any one of these among the thing's tags; with `all_tags`, both\nhold. Absent when empty, and then any tags.",
            "type": "array",
            "items": {
              "type": "string"
            }
          }
        },
        "additionalProperties": false
      },
      "Reach_CivilizationsListed": {
        "anyOf": [
          {
            "type": "string",
            "const": "any"
          },
          {
            "$ref": "#/$defs/CivilizationsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "CivilizationsListed": {
        "description": "Exactly the remote civilizations listed, as a grant's `within` names them: the\nobject `{\"ids\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is a remote civilization by the ID of the civilization's record of it.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
        "type": "object",
        "properties": {
          "ids": {
            "description": "The remote civilizations reached.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/CivilizationId"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "ids"
        ]
      },
      "CivilizationId": {
        "description": "A remote civilization's record, by the hash of what it reaches and as whom: base62, the shortest form.",
        "type": "string",
        "pattern": "^[0-9A-Za-z]{1,11}$"
      },
      "Request": {
        "description": "Some of what a civilization has that the tool may make a request of: an\nobject of one member, named for the kind, whose value is how far\ninto the kind the tool reaches, as `{\"accounts\": \"any\"}` or\n`{\"agents\": {\"any_tags\": [\"oncall\"]}}`.",
        "oneOf": [
          {
            "description": "Accounts, which are people at their viewers: `\"any\"`, a list as\n`{\"identities\": [{\"issuer\": \"…\", \"subject\": \"…\"}]}`, or tags.",
            "type": "object",
            "properties": {
              "accounts": {
                "$ref": "#/$defs/Reach_AccountsListed"
              }
            },
            "required": [
              "accounts"
            ],
            "additionalProperties": false
          },
          {
            "description": "Agents: `\"any\"`, `\"attached\"`, which is the agent the tool is\nof, a list as `{\"agents\": [{\"template\": \"…\", \"index\": 0}]}`, or\ntags.",
            "type": "object",
            "properties": {
              "agents": {
                "$ref": "#/$defs/AgentsWithin"
              }
            },
            "required": [
              "agents"
            ],
            "additionalProperties": false
          },
          {
            "description": "Tools: `\"any\"`, a list as `{\"tools\": [{\"template\": \"…\",\n\"owner\": \"template\"}]}`, or tags.",
            "type": "object",
            "properties": {
              "tools": {
                "$ref": "#/$defs/ToolsWithin"
              }
            },
            "required": [
              "tools"
            ],
            "additionalProperties": false
          }
        ]
      },
      "Reach_AccountsListed": {
        "anyOf": [
          {
            "type": "string",
            "const": "any"
          },
          {
            "$ref": "#/$defs/AccountsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "AccountsListed": {
        "description": "Exactly the accounts listed, as a grant's `within` names them: the\nobject `{\"identities\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is an account by its identity, the issuer and the subject the civilization admits it by.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
        "type": "object",
        "properties": {
          "identities": {
            "description": "The accounts reached.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/Peer"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "identities"
        ]
      },
      "Peer": {
        "description": "The identity the other end's token established: its issuer and its\nsubject, as its [`Authenticator`](super::Authenticator) verified\nthem.\n\nThe one identity of every party: a civilization's account, a provider a\ncivilization is connected to, a civilization a provider serves. On the wire, as\nJSON, `{\"issuer\": …, \"subject\": …}`.",
        "type": "object",
        "properties": {
          "issuer": {
            "description": "The token's `iss`.",
            "type": "string"
          },
          "subject": {
            "description": "The token's `sub`.",
            "type": "string"
          }
        },
        "required": [
          "issuer",
          "subject"
        ]
      },
      "AgentsWithin": {
        "anyOf": [
          {
            "type": "string",
            "const": "any"
          },
          {
            "type": "string",
            "const": "attached"
          },
          {
            "type": "string",
            "const": "self"
          },
          {
            "type": "string",
            "const": "never_active"
          },
          {
            "$ref": "#/$defs/AgentsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "ToolsWithin": {
        "anyOf": [
          {
            "type": "string",
            "const": "any"
          },
          {
            "type": "string",
            "const": "attached"
          },
          {
            "type": "string",
            "const": "self"
          },
          {
            "$ref": "#/$defs/ToolsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "ToolsListed": {
        "description": "Exactly the tools listed, as a grant's `within` names them: the\nobject `{\"tools\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is a\n[`Key`]: the tool's template and whose the tool is.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
        "type": "object",
        "properties": {
          "tools": {
            "description": "The tools reached.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/ToolKey"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "tools"
        ]
      },
      "ToolKey": {
        "description": "One tool a grant reaches, by what names it once and for\nall on the civilization that holds it: the tool template it is made\nfrom, and whose it is. One JSON object,\n`{\"template\":…,\"owner\":…}`. No other member decodes.",
        "type": "object",
        "properties": {
          "template": {
            "description": "The tool template, by id.",
            "type": "string"
          },
          "owner": {
            "description": "Whose the tool is: see [`Owner`].",
            "$ref": "#/$defs/ToolKeyOwner"
          }
        },
        "additionalProperties": false,
        "required": [
          "template",
          "owner"
        ]
      },
      "ToolKeyOwner": {
        "description": "Whose a listed tool is: the one agent it is for, or\nnobody in particular. Externally tagged on the wire, snake case:\n`{\"agent\":{\"template\":…,\"index\":…}}`, or the string `\"template\"`. An\nagent is named by its template and index and never by its name,\nwhich may be given again. A tool another civilization runs has no form\nhere: no list names one.",
        "oneOf": [
          {
            "description": "The one agent, once and for all: a tool's whose\ntemplate's image's `scope` is `instance`.",
            "type": "object",
            "properties": {
              "agent": {
                "$ref": "#/$defs/Key"
              }
            },
            "required": [
              "agent"
            ],
            "additionalProperties": false
          },
          {
            "description": "Nobody in particular: a tool's whose template's image's\n`scope` is `template`.",
            "type": "string",
            "const": "template"
          }
        ]
      }
    }
  },
  "memory": 1342177280,
  "disk": 1073741824,
  "mode": "lazy",
  "scope": "instance",
  "frontend": true
}
---
# X-Psychological-Operations

Lets an agent read and write on X as one X account, within a budget
you set, and run **psyops**: pipelines that gather posts, have other
agents rank them, and hand the agent the ones that pass.

It is not X's, and X does not endorse it.

## Before you start

- **An X developer account**, to register one X App and buy its
  credits. X sells its API by use, and every agent's tool on the
  civilization spends from that one app's credits.
- **An X account for each agent.** One agent's tool is one account.
- **A person, for the setup and now and then after.** The X App is
  registered and each account signed in by hand, in the tool's own
  page, and some things only a person can do there.
- **For psyops, an agent that answers structured decisions**, such as
  Objective-Superintelligence or Python-Agent. The model agents `cc`,
  `codex` and `openrouter` do not.
- **A provider that reaches X**, with 1.25 GiB of memory for the tool.
  Nearly all of that is its browser, held only while a person has its
  page open.

## Setting it up

### 1. Give the agent the tool

```bash
diverge run tools templates create '{
  "image": {"digest": "sha256:<this image's digest>",
            "references": [{"registry": "registry.diverge.network", "name": "ronald/x-psychological-operations"}]},
  "extra_memory": 0,
  "extra_disk": 0,
  "arguments": {
    "x_api": true,
    "psyops": true,
    "structured_decision_agents": {"any_tags": ["structured-decisions"]},
    "structured_decision_civilizations": {"ids": []},
    "quota_usd": 2.5,
    "requests": [{"accounts": "any"}]
  }
}'
# {"created":"<tool template id>"}
diverge run agents edit '{"agent":{"name":"<agent>"},"patch":[{"op":"add","path":"/tools/<tool template id>","value":{}}]}'
```

All six arguments are required.

| argument | what it is |
|---|---|
| `x_api` | `true` gives the agent the 20 tools that read and write on X, and the two of the write queue |
| `psyops` | `true` gives the agent the 10 tools of psyops |
| `structured_decision_agents` | which agents of this civilization a psyop may ask to rank: `"any"`, `{"agents": [{"template": "…", "index": 0}]}`, or tags. `{"agents": []}` is none |
| `structured_decision_civilizations` | which other civilizations' agents a psyop may ask as well, by this civilization's records of them: `"any"`, `{"ids": ["…"]}`, or tags. `{"ids": []}` is none |
| `quota_usd` | the most the agent may spend at X in any 24 hours, in US dollars: 0.001 at least |
| `requests` | whom the tool may ask for what only a person can do: a list, each `{"accounts": …}`, `{"agents": …}` or `{"tools": …}`, with how far it reaches, as `{"accounts": "any"}`. With `[]` nobody is asked, and a person has to know to open the page |

- **Each agent has a tool of its own**, and so its own X account,
  budget, psyops and queue.
- **With `x_api` and `psyops` both `false`**, the agent has only
  `get_status` and `request_credits`, and the tool is its page: X,
  signed in as the agent's account, for a person.
- **The agent itself is never asked to rank**, whatever
  `structured_decision_agents` reaches.

### 2. Register the X App, once

Until there is an X App, the tool asks whoever `requests` reaches,
with a link to its page. Open it: from the request, or from the
tool's frontend tab in the Diverge viewer. It shows a browser at X's
developer console, with a panel of steps.

1. Sign in to X's developer console.
2. Create an app there. Set it to read and write, as a web app, with
   the callback address the panel gives.
3. Paste the Client ID and the Client Secret X shows into the panel,
   and click **Done**.

One X App serves every agent's tool on the civilization. The developer
account need not be any agent's account.

### 3. Sign the agent's X account in

The tool then asks for the account, in the same page, now at x.com.

1. Sign in to x.com as the account the agent is to be.
2. Click **Approve the app**, and approve it on X's page.
3. The panel names the account X approved. Click **Done**, or **Not
   this account**.

The tool asks X for leave to read and write posts, to read users, and
to read and write likes, follows and bookmarks. No direct messages.

## What an agent does with it

An agent sees each tool as `x-psychological-operations_<name>`.

**With `x_api`:**

| tool | what it does | X charges, in US dollars |
|---|---|---|
| `get_me` | the account this agent is | 0.010 |
| `get_post` | one post | 0.005 |
| `list_replies` | the direct replies to a post, of the last seven days | 0.005 a post of the conversation |
| `search_posts` | X's recent search | 0.005 a post |
| `list_mentions` | the posts that mention the account | 0.005 a post |
| `list_timeline` | the account's home timeline | 0.005 a post |
| `list_bookmarks` | the account's bookmarks | 0.005 a post |
| `get_user` | a user, by its handle | 0.010 |
| `get_users` | users, by their ids: who wrote a post | 0.010 a user |
| `list_following`, `list_followers` | whom a user follows, and who follows it | 0.010 a user, and 0.010 for the user asked of |
| `open_attachment` | a picture or a video of a post, to look at | 0.005, and 0.005 for each picture or video the post has |
| `create_post`, `reply_to_post`, `quote_post` | posts, replies, quotes | 0.015, or 0.200 with a link |
| `like_post`, `repost_post` | likes, reposts | 0.015 |
| `bookmark_post` | bookmarks | 0.005 |
| `follow_user` | follows a user | 0.015, and 0.010 for the user |
| `unfollow_user` | unfollows a user | 0.010, and 0.010 for the user |
| `list_write_queue`, `remove_from_write_queue` | the replies and quotes that wait for a person to post, and withdrawing one | nothing |

**With `psyops`:**

| tool | what it does |
|---|---|
| `set_psyop`, `get_psyop`, `list_psyops`, `remove_psyop` | makes or replaces a psyop, reads one and how it last ran, lists them, removes one |
| `list_structured_decision_agents` | the agents a psyop may ask |
| `run_psyop_gather` | begins a run: gathers the psyop's posts |
| `run_psyop_stage` | runs the next stage of the run; the last hands over what passed |
| `run_psyop_cancel` | scraps a run |
| `list_delivery_queue`, `mark_delivery_handled` | the posts handed over, and removing the ones dealt with |

**Always:**

| tool | what it does |
|---|---|
| `get_status` | whether X is set up, what was spent and what is left, the X App's balance, and what waits in each queue |
| `request_credits` | has a person bring the X App's balance up to an amount, and waits for them |

- **Reading a post does not read its author.** X charges for an
  author as for a user, twice what the post costs. The agent reads
  authors with `get_users` where they matter.
- **Pictures and videos are asked for only where the agent says**, at
  0.005 each, four at most a post.
- **A thing is done to a post once**: one like, one reply, and one
  quote or repost. A repeat is refused before anything is spent.
- **Text is 1 to 280 characters.**

## Money

Every call is counted at X's price list as it stood on 2026-12-11, in
the tables above. X states no cost in its answers, so the tool counts.

- **Two limits cover every call before X is asked**: the agent's
  `quota_usd`, and the X App's balance. A call that either does not
  cover, at the most it could cost, is refused, and says so.
- **The quota is over the last 24 hours**, at every moment: what was
  spent leaves it 24 hours later.
- **The balance is every agent's.** X bills one account for every call
  made with the X App. The tool asks X what is left there, at most
  once a minute, so what else spends from the app shows up too.
- **Nothing is counted as free.** X says it charges for one post or
  user once in a day, and calls that no promise, so every one is
  counted each time. Where X charged less, the balance shows it when
  X is next asked.
- **An answer from the cache costs nothing.** A read is kept for 15
  minutes unless the agent says otherwise, a day at most. What anyone
  on X may see is shared between the agents' tools; what only the
  account may see is not.
- **A write X refuses costs nothing.**
- **Prices are in the image.** When X changes them, a new image is
  released.

### When the balance runs short

A call the balance does not cover is refused, and tells the agent to
call `request_credits`. That tool asks whoever `requests` reaches to
add credits, and waits, half an hour unless the agent says otherwise,
two hours at most.

1. Open the tool's page. It shows X's developer console, signed in
   as it was last left, with a panel that says how much to add.
2. Buy the credits in the console.
3. Click **Check**.

- **A reply ends the wait.** The balance is asked of X at once. If it
  is enough, the agent is told so, with your reply; if not, the call
  fails, and the agent reads your reply. If you will not add credits,
  say so there.
- **The X App cannot be changed from this panel.**

## Replies and quotes X will not take

X's API refuses a reply or a quote where the account was not
mentioned and is no part of the conversation. X's own site refuses
the same account nothing of the kind. So the tool keeps what the API
refused that way, and asks a person to post it by hand.

- **The agent is told `queued`**, and it costs nothing. A second
  reply to that post is refused while one waits.
- **You are asked 5 minutes after the last one joined**, so an agent
  in the middle of many replies has you asked once.
- **In the tool's page**, the browser is at the post on X. The panel
  holds the text with a **Copy** button. Click Reply, or Repost and
  then Quote; paste; post; and click **Posted**. The next one comes
  up.
- **The tool types nothing into X**, and detects nothing: you say when
  it is done.
- **At most 100 wait.** The agent can withdraw one.

## Psyops

A psyop gathers posts, has agents score them in stages, and hands the
agent what passes the last stage.

```json
{ "name": "eth replies", "psyop": {
  "sources": [
    { "type": "search", "query": "from:vitalikbuterin -is:retweet", "max_posts": 100, "priority": 10 },
    { "type": "mentions", "max_posts": 50, "filter": { "min_likes": 2 } }
  ],
  "sort": "newest",
  "stages": [
    { "structured_decisions": [
        { "type": "score", "weight": 2, "agent": { "template": "aa11…", "index": 0 },
          "instructions": "How much does this post invite a thoughtful reply about protocol design?",
          "levels": ["Not at all", "A little", "Clearly", "Strongly"], "metrics": true },
        { "type": "rank", "weight": 1, "agent": { "template": "bb22…", "index": 0 },
          "instructions": "Which of these posts is most on the subject of protocol design?" }
      ], "output_threshold": 0.5 },
    { "structured_decisions": [
        { "type": "rank", "weight": 1, "agent": { "template": "aa11…", "index": 0 },
          "instructions": "Which of these posts is most worth replying to today?", "pool": 10, "rounds": 3 }
      ], "output_top": { "type": "fixed", "value": 5 } }
  ],
  "message": "Worth a reply."
} }
```

### Where posts come from

| source | the posts |
|---|---|
| `search` | X's recent search, for its `query` |
| `timeline` | the account's home timeline |
| `mentions` | the posts that mention the account |
| `for_you` | the posts a person scrolls past in X's For You feed, in the tool's page |

- **A psyop has 1 to 10 sources.** Each reads `max_posts` at most:
  100 unless it says, 500 at most.
- **A `filter` keeps the posts that pass it**: `min_likes`,
  `max_likes`, and the same of `reposts`, `replies` and `views`, and
  `min_age_seconds`, `max_age_seconds`.
- **`priority` orders the sources**, lower first, and `sort` orders
  the posts within one: `newest`, `oldest`, `likes`, `reposts` or
  `replies`.
- **A post is taken once**, and never one the psyop handed over
  before.

### How posts are scored

A psyop has up to 255 stages. A stage scores every post it is given
from 0 to 1, keeps those that pass, and gives them to the next. With
no stage, everything gathered passes.

| member of a stage | what it is |
|---|---|
| `structured_decisions` | who is asked, and what: up to 255. With none, nobody is asked, and the posts keep the order they were gathered in |
| `output_threshold` | keeps the posts at or above a score, from 0 to 1 |
| `output_top` | then keeps the best few: `{"type": "fixed", "value": 5}`, or `{"type": "fraction", "value": 0.2}` |

A structured decision asks one agent one thing of the stage's posts:

| member | required | what it is |
|---|---|---|
| `type` | yes | `score` asks, of each post, which of `levels` it is. `rank` asks, of a few posts at a time, which one |
| `weight` | yes | how much it counts beside the stage's others: more than 0 |
| `agent` | yes | whom it asks, as `list_structured_decision_agents` names it, with its `relay` where it is on another civilization |
| `instructions` | yes | what the agent is asked |
| `levels` | for `score` | 2 to 20, from the least to the most |
| `batch` | no | `score`: how many posts at a time, 20 unless it says, 50 at most |
| `pool`, `rounds` | no | `rank`: how many posts are chosen among at once, 10 unless it says, and over how many rounds, 3 unless it says |
| `post_id`, `author`, `metrics`, `images` | no | what the agent is shown of a post beside its text |

Where a stage asks more than one:

1. Each structured decision scores every post.
2. Its scores are made shares, which add up to 1 over the posts, so
   that a `score` and a `rank` count alike.
3. A post's shares are averaged, each by its `weight`. Only the
   proportions count: 2 and 1 are as 4 and 2.
4. The best post is set to 1. So an `output_threshold` of 0.5 keeps
   the posts at least half as good as the stage's best.

- **Agents that differ are asked at once.** One agent is asked its
  structured decisions one after another, in the order written.
- **A stage waits for every agent it asks**, however long that takes.
- **A structured decision that fails is left out**, and the stage
  says which and why. Where every one fails, the stage fails, and
  can be run again.
- **Showing `author` or `images` costs at X**: 0.010 a post for the
  author, and up to 0.020 a post for its pictures and videos, paid as
  the posts are gathered.

### Running one

The agent steps a run through: `run_psyop_gather`, then
`run_psyop_stage` for each stage in turn. The last stage hands over.

- **A psyop runs only when the agent runs it.** For a schedule, give
  the agent [Background](https://github.com/divergenetwork/Background)
  too.
- **`max_cost` is the most one run can cost at X**, which the agent
  is told when it makes a psyop. Only the gathering costs at X. What
  the ranking agents cost to run is not counted.
- **A gather is refused unless the quota and the balance both cover
  its `max_cost`**, and it holds that much of each until it ends.
- **A stage that fails changes nothing.** It is still the next step.
- **Cancelling a run gives nothing back** of what gathering cost.

### What the agent is handed

Each post that passes the last stage goes in the agent's queue, with
its score, the psyop and the psyop's `message`. A post is in the
queue once. The agent reads the queue and removes what it has dealt
with.

### A psyop that reads For You

X's API does not give the For You feed, so a person shows it to the
tool.

1. The gather asks whoever `requests` reaches, and waits: an hour
   unless the agent says otherwise, a day at most.
2. Open the tool's page. It is X, signed in as the agent, with a
   panel that says how many posts are wanted.
3. Scroll, and click **Save**. A Save takes the posts on the page at
   that moment. Scroll on and save again, until the panel goes.

- **Nothing is read until you click Save**, and a Save reads only
  each post's id and the counts the page shows.
- **Nothing is paid until enough are saved.** A gather nobody scrolls
  for costs nothing.
- **One psyop is scrolled for at a time.**
- **A reply ends the wait.** If enough posts are saved by then, the
  gather goes on, and the agent reads your reply with it; if not, the
  gather fails, and the agent reads your reply. If you cannot scroll
  now, say so there.

## The tool's page

The tool's frontend is a browser, with a panel over it that says what
you are to do. Open it from a request's link, or from the tool's
frontend tab in the Diverge viewer.

| the page shows | when | until |
|---|---|---|
| X's developer console | there is no X App yet | you paste the Client ID and Secret, and click Done |
| x.com, to sign in | the agent has no account, or its sign-in lapsed | you approve the app, and click Done |
| x.com, signed in, with no panel | nothing is needed | |
| x.com, with a Save button | a gather waits for For You posts | enough are saved, you reply, or its time runs out |
| a post's page on X | replies or quotes wait for you to post | you have posted them all |
| X's developer console | the agent asked for credits | the balance is enough, you reply, or its time runs out |

- **Whoever may open this page may act as the agent's X account.**
  That is Diverge's `frontend` grant over this tool. Grant it with
  care.
- **Whoever may open it while credits are asked for sees X's console
  signed in**, as the account that pays.
- **Nothing you do is detected.** The panel lists the steps, and you
  say when you are done.
- **Only the requests for credits and for For You posts take a
  reply.** The others cannot be answered: each stands until what it
  asks for is done.
- **Both sign-ins are kept**, the agent's at x.com and the
  developer's at the console, so you sign in once.
- **The browser runs only while someone has the page open.**

## What it is allowed to do

- **Message and list the agents `structured_decision_agents`
  reaches**, which is how a stage asks one.
- **Relay to and list the civilizations `structured_decision_civilizations`
  reaches.** What may be asked on one of those is that civilization's to
  say.
- **Ask whoever `requests` reaches**, which is how a person is asked.

With `psyops` `false` it asks for the last alone.

## What it keeps

- **For every agent's tool on the civilization:** the X App, its balance,
  the sign-in at X's console, and the answers of the last day.
- **For this agent:** its X account and sign-in, what it spent in the
  last 24 hours, what it did to which post and user, the replies and
  quotes that wait, its psyops, what each handed over, and its queue.

The agent's part lasts for as long as the agent has the tool.

**A new release of this image starts empty.** The X App is registered
again, and each agent's account signed in again.

## What has not been tried

The tool's tests play X's part and the civilization's. Nothing here has
been run against X or against a civilization. The points most likely to
matter:

- **Whether X states the balance to an agent's account.** If it does
  not, every call that spends is refused, with X's reason. It is the
  first thing to try.
- **Registering an X App and buying credits**, which are yours to do
  at X: its console may differ from the steps the panel gives.
- **What X charges** for a like, a repost, a follow, an unfollow, an
  author and a picture, which X's price list does not name plainly.

## If it does not work

| what the agent is told | why | what to do |
|---|---|---|
| X is not set up | There is no X App, or the agent has no account | Open the tool's page, and do what its panel says |
| The account must be signed in again | X would not renew its sign-in | Open the page, and sign in again |
| The quota does not cover this | The agent spent its `quota_usd` in the last 24 hours | Wait, as the refusal says until when, or make the template with a larger quota |
| The X App's credit balance does not cover this | The app is out of credits | The agent calls `request_credits`; add credits when you are asked |
| A reply answers `queued` | X's API would not take it | Post it by hand when you are asked |
| A stage fails | Every agent it asked failed | See why in the answer; an agent that cannot answer structured decisions is the usual cause |
| No request arrives | `requests` reaches nobody who is listening | Open the tool's frontend tab in the viewer yourself |

Source: [github.com/WiggidyW/diverge-x-psychological-operations](https://github.com/WiggidyW/diverge-x-psychological-operations).
