---
{
  "type": "tool",
  "name": "x-psychological-operations",
  "description": "A tool an agent reads and writes on X with, as one X account, within a quota of dollars, and gathers and ranks posts with.",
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
        "description": "Whether the agent has the psyops' tools: those that set a\npsyop and run it, the one that lists the agents a stage may\nask, and the delivery queue's. With `false` none of them is\nlisted, none can be called, and the tool asks the daemon for\nnothing over the agents and daemons below. Whatever these two\nsay, the agent has `get_status` and `request_credits`.",
        "type": "boolean"
      },
      "structured_decision_agents": {
        "description": "The agents of this daemon a psyop's stage may ask to rank its\nposts. One of: the word `\"any\"`, every agent; a list,\n`{\"agents\": [{\"template\": \"…\", \"index\": 0}]}`, exactly those;\nor tags, `{\"any_tags\": [\"structured-decisions\"]}`, those that\ncarry them. A list of none, `{\"agents\": []}`, is no agent. The\ntool may list those agents and send them a structured decision,\nand no others of this daemon. The agent the tool is of is never\nasked, whatever this reaches: it is the one waiting.",
        "$ref": "#/$defs/Reach_AgentsListed"
      },
      "structured_decision_daemons": {
        "description": "The other daemons whose agents a psyop's stage may ask as well,\nby this daemon's records of them. One of: the word `\"any\"`,\nevery record; a list, `{\"ids\": [\"3xK9qT0aB2c\"]}`, exactly\nthose; or tags of the records, `{\"any_tags\": [\"judges\"]}`. A\nlist of none, `{\"ids\": []}`, is no daemon: a stage then asks\nagents of this daemon alone. The tool may relay to those\ndaemons and list its records of them. Whichever agents one of\nthem lists to the account its record names may be asked.",
        "$ref": "#/$defs/Reach_DaemonsListed"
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
      "structured_decision_daemons",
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
        "structured_decision_daemons": {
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
        "description": "Exactly the agents listed, as a grant's `within` names them: the\nobject `{\"agents\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is a [`Key`]: the template and index that are one agent's on the daemon holding it.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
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
        "description": "One agent a grant reaches, by what names it once and for all on the\ndaemon that holds it: the template it was made from and its number\namong every agent that daemon ever made from that template. The\npair is given to nothing else ever, so a listed agent that is\ndeleted is reached by nothing after. No name is carried: a name is\noptional and may be given again, and a grant must not come to reach\nanother agent by one being renamed. No other member decodes.",
        "type": "object",
        "properties": {
          "template": {
            "description": "The template the agent was made from, by id.",
            "type": "string"
          },
          "index": {
            "description": "The agent's number among all agents the daemon ever made from\nthat template.",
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
        "description": "Which of a kind a grant reaches, by their tags: those carrying\nevery one of `all_tags` and any one of `any_tags`. A member that\nis empty is absent, and passes everything; both empty is every one\nof the kind, which `\"any\"` says more plainly. Read as a TEST, as\nthe daemon reads a `within`: a thing passes when it passes every\nmember given. The two words are the ones every list filter of the\ndaemon's already has, so a grant here and a grant of the daemon's\nread tags the same way. No other member decodes: a `within` that\nnamed something beside its tags would otherwise read as no tags at\nall, which is everything, and a grant must never widen by being\nmisread. Naming records is the other form of a\n[`Reach`](super::Reach), and is never written with this one.",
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
      "Reach_DaemonsListed": {
        "anyOf": [
          {
            "type": "string",
            "const": "any"
          },
          {
            "$ref": "#/$defs/DaemonsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "DaemonsListed": {
        "description": "Exactly the remote daemons listed, as a grant's `within` names them: the\nobject `{\"ids\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is a remote daemon by the ID of the daemon's record of it.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
        "type": "object",
        "properties": {
          "ids": {
            "description": "The remote daemons reached.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/DaemonId"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "ids"
        ]
      },
      "DaemonId": {
        "description": "A remote daemon's record, by the hash of what it reaches and as whom: base62, the shortest form.",
        "type": "string",
        "pattern": "^[0-9A-Za-z]{1,11}$"
      },
      "Request": {
        "description": "Some of what a daemon has that the tool may make a request of: an\nobject of one member, named for the kind, whose value is how far\ninto the kind the tool reaches, as `{\"accounts\": \"any\"}` or\n`{\"agents\": {\"any_tags\": [\"oncall\"]}}`.",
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
            "description": "Standalone tools: `\"any\"`, a list as `{\"tools\": [{\"template\":\n\"…\", \"index\": 0}]}`, or tags.",
            "type": "object",
            "properties": {
              "standalone_tools": {
                "$ref": "#/$defs/StandaloneToolsWithin"
              }
            },
            "required": [
              "standalone_tools"
            ],
            "additionalProperties": false
          },
          {
            "description": "Dependency tools: `\"any\"`, a list as `{\"tools\": [{\"template\":\n\"…\", \"owner\": \"template\"}]}`, or tags.",
            "type": "object",
            "properties": {
              "dependency_tools": {
                "$ref": "#/$defs/DependencyToolsWithin"
              }
            },
            "required": [
              "dependency_tools"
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
        "description": "Exactly the accounts listed, as a grant's `within` names them: the\nobject `{\"identities\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is an account by its identity, the issuer and the subject the daemon admits it by.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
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
        "description": "The identity the other end's token established: its issuer and its\nsubject, as its [`Authenticator`](super::Authenticator) verified\nthem.\n\nThe one identity of every party: a daemon's account, a provider a\ndaemon is connected to, a daemon a provider serves. On the wire, as\nJSON, `{\"issuer\": …, \"subject\": …}`.",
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
      "StandaloneToolsWithin": {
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
            "$ref": "#/$defs/StandaloneToolsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "StandaloneToolsListed": {
        "description": "Exactly the standalone tools listed, as a grant's `within` names them: the\nobject `{\"tools\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is a [`Key`]: the template and index that are one tool's on the daemon holding it.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
        "type": "object",
        "properties": {
          "tools": {
            "description": "The standalone tools reached.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/StandaloneToolKey"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "tools"
        ]
      },
      "StandaloneToolKey": {
        "description": "One standalone tool a grant reaches, by what names it once and for\nall on the daemon that holds it: the template it was made from and\nits number among every tool that daemon ever made from that\ntemplate. The pair is given to nothing else ever, so a listed tool\nthat is deleted is reached by nothing after. No name is carried: a\nname is optional and may be given again, and a grant must not come\nto reach another tool by one being renamed. No other member\ndecodes.",
        "type": "object",
        "properties": {
          "template": {
            "description": "The template the tool was made from, by id.",
            "type": "string"
          },
          "index": {
            "description": "The tool's number among all tools the daemon ever made from\nthat template.",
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
      "DependencyToolsWithin": {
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
            "$ref": "#/$defs/DependencyToolsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "DependencyToolsListed": {
        "description": "Exactly the dependency tools listed, as a grant's `within` names them: the\nobject `{\"tools\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is a [`Key`]: the dependency template and whose the tool is.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
        "type": "object",
        "properties": {
          "tools": {
            "description": "The dependency tools reached.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/DependencyToolKey"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "tools"
        ]
      },
      "DependencyToolKey": {
        "description": "One dependency tool a grant reaches, by what names it once and for\nall on the daemon that holds it: the dependency template it runs\nfrom, and whose it is. One JSON object,\n`{\"template\":…,\"owner\":…}`. No other member decodes.",
        "type": "object",
        "properties": {
          "template": {
            "description": "The dependency template, by id.",
            "type": "string"
          },
          "owner": {
            "description": "Whose the tool is: see [`Owner`].",
            "$ref": "#/$defs/DependencyToolKeyOwner"
          }
        },
        "additionalProperties": false,
        "required": [
          "template",
          "owner"
        ]
      },
      "DependencyToolKeyOwner": {
        "description": "Whose a listed dependency tool is: the one agent it is for, or\nnobody in particular. Externally tagged on the wire, snake case:\n`{\"agent\":{\"template\":…,\"index\":…}}`, or the string `\"template\"`. An\nagent is named by its template and index and never by its name,\nwhich may be given again.",
        "oneOf": [
          {
            "description": "The one agent, once and for all: a tool's whose\ntemplate's `scope` is `instance`.",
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
            "description": "Every agent that declares the template: a tool's whose\ntemplate's `scope` is `template`.",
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

The tool an agent reads and writes on X with, and gathers and ranks
posts with. It is not X's, and X does not endorse it.

| | |
|---|---|
| **Source** | [github.com/WiggidyW/diverge-x-psychological-operations](https://github.com/WiggidyW/diverge-x-psychological-operations) |
| **Image** | [`registry.diverge.network/ronald/x-psychological-operations`](https://diverge.network/registry/ronald/x-psychological-operations) |

An agent's tool is one X account. Through it the agent reads X and
writes to it, within a quota of dollars, and makes **psyops**:
pipelines that gather posts, have another agent rank them, and put
what passes in the agent's queue.

**Every agent's tool spends from one balance**: the credits of the X
App at X, which a person buys. The tool keeps what X states of it,
refuses a call it does not cover, and has an agent
[ask a person for more](#asking-for-credits).

**A person sets it up in [its frontend](#the-frontend)**, which is a
browser: they register an X App there, once for every agent's tool on
the daemon, and sign each agent's account in. Until that is done, the
tool asks for it, and every tool that calls X answers that X is not
set up.

Each agent has a tool of its own. The image's `scope` is `instance`,
and its `mode` is `lazy`: it runs while a call is in progress, while
a person has its frontend open, and while it asks a person for
something.

## Adding it to your agents

It is a dependency tool. An agent's image declares it:

```json
{
  "image": { "digest": "sha256:…", "references": [{ "registry": "registry.diverge.network", "name": "ronald/x-psychological-operations" }] },
  "extra_memory": 0,
  "extra_disk": 0,
  "arguments": {
    "x_api": true,
    "psyops": true,
    "structured_decision_agents": { "any_tags": ["structured-decisions"] },
    "structured_decision_daemons": { "ids": ["3xK9qT0aB2c"] },
    "quota_usd": 2.5,
    "requests": [{ "accounts": "any" }]
  }
}
```

All six are required.

- **`x_api`** and **`psyops`**, each `true` or `false`, are which of
  the tool's [tools](#tools) the agent has. A tool it does not have
  is not listed, and cannot be called.

  | Argument | With `true`, the agent has |
  |---|---|
  | `x_api` | the 22 tools that use X's API itself: the reads, the writes, and the write queue's |
  | `psyops` | the 10 psyops' tools: those that set a psyop and run it, the one that lists the agents a stage may ask, and the delivery queue's |

  Whatever they say, it has `get_status` and `request_credits`. A
  psyop's gather reads X whether or not the agent has the tools that
  do. With both `false` it has those two alone, and the tool is its
  frontend: X, signed in as the agent's account, for a person.
- **`structured_decision_agents`** is which agents of this daemon a
  psyop's stage may ask to rank: a reach over the daemon's agents, as
  a grant's `within` states one. `"any"`, `{"agents": [{"template":
  …, "index": …}]}`, or tags. It is required, and a list of none,
  `{"agents": []}`, reaches none.
- **`structured_decision_daemons`** is which other daemons' agents a
  stage may ask as well: a reach over this daemon's records of them,
  as a grant's `within` states one. `"any"`, `{"ids": […]}`, or tags
  of the records. It is required, and a list of none, `{"ids": []}`,
  reaches none: a stage then asks agents of this daemon alone.
  Whichever agents one of those daemons lists to the account its
  record names may be asked, through `relay`.
- **`quota_usd`** is the most the agent may spend at X in any 24
  hours, in US dollars. It is required, and 0.001 at least.
- **`requests`** is whom the tool may ask for what only a person can
  do: a list, each an object of one member, named for a kind, whose
  value is how far into the kind the tool reaches. The kinds are
  `accounts`, `agents`, `standalone_tools` and `dependency_tools`, as
  `{"accounts": "any"}` or `{"agents": {"any_tags": ["oncall"]}}`.
  It is required. With an empty list nobody is asked, and a person
  has to know to open the frontend.
- **The agent the tool is of is never asked to rank**, whatever
  `structured_decision_agents` reaches: it is the one running the
  stage, and would wait on itself.
- **It is an agent's, and nothing else.** A standalone tool of this
  image does not start, and neither does one declared with the scope
  `template`.
- **Permissions:** it asks for what it needs itself.

## The frontend

The frontend is a browser, in the tool's container, shown in the
page, with a panel over it that says what a person is to do. What the
browser is at is the tool's mode:

| Mode | When | The browser | Ends when |
|---|---|---|---|
| **X App** | the image has no X App, and this tool is the one asking for it | X's developer console, in a profile of its own | the person pastes the Client ID and the Client Secret, and clicks Done |
| **Account** | there is an X App, and this agent has no account, or its sign-in lapsed | x.com, in the agent's profile | the person has approved the app, and clicks Done |
| **Idle** | neither is needed | x.com's home, in the agent's profile | never |
| **Scroll** | idle, and a psyop's gather waits for posts from For You | the same as idle | enough posts are saved, or the gather's time runs out |
| **Deliver** | idle, replies or quotes wait in the write queue, their timer has run out, and no gather is scrolled for | the front one's page on X | a person has posted them all, or a gather's scroll or a request for credits takes its place |
| **Credits** | idle, the agent called `request_credits`, the X App's balance is short of what it asked for, and no other tool of the image shows the console | X's developer console, in the console's profile, signed in as it was last left | the balance is enough, a person's reply says something, or the call's time runs out |

Idle, there is no panel: the frontend is X, signed in as the agent's
account, for a person to use as they like.

A tool that finds no X App while another agent's tool is the one
asking for it is in none of these. Its frontend shows no browser,
only a note that says so, and nothing is started for it: there is
nothing for a person to do there, and X's sign-in page would only ask
them to sign in before it is time. It goes on to **Account** by
itself once the app is saved.

### What a person does

- **Nothing a person does is detected.** The panel lists the steps,
  offers what is pasted into X with copy buttons, takes what X gives
  back in two fields, and the person says when they are done. It is
  drawn over the browser, and is dragged by its title.
- **To register the X App**, the person signs in to X's developer
  console, creates an app there, sets it to read and write as a web
  app with the tool's callback address, and pastes the Client ID and
  the Client Secret X then shows. Nothing else of the app is asked
  for.
- **To sign an account in**, the person signs in to x.com as the
  account the agent is to be, clicks Approve the app, and approves it
  on X's page. X sends the browser back to the tool itself, which is
  in the same container: nothing is pasted. The panel then names the
  account X approved, and the person clicks Done, or Not this
  account.
- **The developer account need not be an agent's account.** The
  console is opened in a profile of its own, which is kept once the
  app is saved: see [the browser](#the-browser).
- **To add credits**, the person buys them in X's developer console,
  which the browser is at, and clicks **Check**. The panel says how
  much to add, what the balance is, and what is wanted. It takes
  nothing else: the X App is not asked for there, and cannot be
  changed there. See [asking for credits](#asking-for-credits).
- **The tool asks X for what its calls need**: to read and write
  posts, to read users, to read and write likes, follows and
  bookmarks, and to renew its token. No direct messages.

### How a person is asked

While the tool lacks its X App or its account, a request stands, made
of whoever the template's `requests` reach: one sentence, and a link
to this frontend.

- **One tool of the image asks for the X App.** A tool that finds no
  X App tries a lock every tool of the image contends for, in the
  image's database. The one that holds it looks again, and only then
  asks. The others wait, and say so in their frontends, and go on by
  themselves once an app is saved.
- **The account is asked for only once there is an X App.**
- **A request that someone answers is made again 3 seconds later**,
  while what it asks for is still missing: an answer is not the thing
  done. One the daemon would not take is made again after 30.
- **It is withdrawn the moment what it asks for is saved.**
- **An account X will not renew the token of is asked for again.**
- **Credits are asked for only when the agent asks**, with
  `request_credits`: see [asking for credits](#asking-for-credits).

### The browser

- **Nothing runs while nobody looks.** The display, the window
  manager and the browser start when a person opens the frontend, and
  stop 30 seconds after the last one leaves. A browser is nearly all
  the memory this tool can hold, and holds it only then.
- **It is Chromium**, on a virtual display the page shows with noVNC.
  The person's clipboard and the browser's are one, as text.
- **The agent's sign-in at x.com is kept.** When the browser has
  ended, the agent's profile is packed, without its caches, into the
  instance's database, and put back before the browser next starts.
- **The console's sign-in is kept too**, for every tool of the image.
  It is the sign-in of the account that registered the X App, which
  is the one that buys its credits. When the console's browser has
  ended, and an app is saved, its profile is packed into the image's
  database, beside the app, and removed from the container. It is put
  back each time a tool's browser starts at the console, so a person
  who adds credits finds the console signed in. One tool of the image
  shows the console at a time.
- **A browser, a window manager or a display that ends while someone
  looks is started again.**
- **The page states the memory the container holds**, at its lower
  left, as the kernel accounts it.
- **Whoever may open the frontend may act as the agent's account.**
  That is the daemon's `frontend` grant over this tool, and the tool
  asks nothing more.
- **Whoever may open the frontend of a tool that asks for credits
  sees X's console signed in**, as the account that pays. That is the
  same grant, over whichever agent's tool is asking.

## Credentials

The tool reads two things, which the frontend writes.

| What | Where | Columns |
|---|---|---|
| The X App | the image's database, table `x_app`: the newest row | `client_id`, `client_secret`, `saved_at` |
| The account | the instance's database, table `x_account`: its one row | `user_id`, `handle`, `access_token`, `refresh_token`, `expires_at`, `scope`, `saved_at` |

- **The frontend saves each** when a person clicks Done.
- **The X App is every tool's of the image** on the daemon. The
  account is this agent's alone.
- **A token within 30 seconds of its end is renewed** before a call,
  with the X App's credentials, and what X answers is written back.
- **A token X will not renew** marks the account as lapsed. Every
  call then says it must be signed in again, and a person is asked
  to.
- **A new release of the image begins with both databases empty.**
  The daemon keeps an image's database for its digest, and an agent's
  tool's for a template made of that digest.

## What a person scrolled past

X's API does not give the For You feed. A person sees it at x.com,
in the frontend's browser, and saves posts from it there: see
[the For You wait](#the-for-you-wait). What they save is kept in one
more table, for as long as a gather takes.

| What | Where | Columns |
|---|---|---|
| The posts a person scrolled past in For You | the instance's database, table `for_you` | `post_id`, `seen`, and what X's page showed of the post where it was noted: `likes`, `reposts`, `replies`, `views`, `posted` |

- **A Save in the frontend writes it**: a row for each post on the
  page that the waiting psyop could take.
- **The psyop's `for_you` source takes them**: see
  [sources](#sources). It is emptied when a gather begins, and when
  one ends however it ends.
- **`get_status` answers how many are saved**, as `for_you`.

## Tools

### Using X

An agent has these where its template's `x_api` is `true`.

| tool | what it does | X charges |
|---|---|---|
| `get_me` | the account this agent is | 0.010 |
| `get_post` | one post | 0.005, and 0.005 for each picture or video asked for |
| `list_replies` | the direct replies to a post, of the last seven days | 0.005 a post of the conversation |
| `search_posts` | X's recent search | 0.005 a post |
| `list_mentions` | the posts that mention the account | 0.005 a post |
| `list_timeline` | the account's home timeline | 0.005 a post |
| `get_user` | a user, by its handle | 0.010 |
| `get_users` | users, by their ids: who wrote a post | 0.010 a user |
| `list_following` | whom a user follows | 0.010 a user, and 0.010 for the user asked of |
| `list_followers` | who follows a user | 0.010 a user, and 0.010 for the user asked of |
| `list_bookmarks` | the account's bookmarks | 0.005 a post |
| `open_attachment` | a picture or a video of a post, to look at | 0.005, and 0.005 for each picture or video the post has |
| `create_post` | posts | 0.015, or 0.200 with a link |
| `reply_to_post` | replies to a post, once | 0.015, or 0.200 with a link |
| `quote_post` | quotes a post, once | 0.015, or 0.200 with a link |
| `like_post` | likes a post, once | 0.015 |
| `repost_post` | reposts a post, once | 0.015 |
| `bookmark_post` | bookmarks a post | 0.005 |
| `follow_user` | follows a user, once | 0.015, and 0.010 for the user |
| `unfollow_user` | unfollows a user | 0.010, and 0.010 for the user |

The six that read posts take `media`: with it, each post's pictures
and videos are asked for too, at 0.005 each.

### Everything else

An agent has those marked `psyops` where its template's `psyops` is
`true`, those marked `x_api` where its `x_api` is, and the other two
always.

| tool | what it does |
|---|---|
| `get_status` | whether X is set up, what was spent, what is left, what calls that run now hold of it, the X App's balance, how many posts are queued, how many posts are saved from For You |
| `request_credits` | has a person bring the X App's balance to an amount, and waits for them |
| `list_delivery_queue` | `psyops`: the posts in the queue |
| `mark_delivery_handled` | `psyops`: removes posts from the queue |
| `list_write_queue` | `x_api`: the replies and quotes X would not take, which wait for a person to post |
| `remove_from_write_queue` | `x_api`: withdraws one of them |
| `set_psyop` | `psyops`: makes a psyop, or replaces one |
| `get_psyop` | `psyops`: a psyop, and how it last ran |
| `list_psyops` | `psyops`: the psyops |
| `remove_psyop` | `psyops`: removes a psyop |
| `run_psyop_gather` | `psyops`: begins a run of a psyop: gathers its posts, and keeps them for its stages |
| `run_psyop_stage` | `psyops`: runs the next stage of a psyop's run; the last delivers to the queue |
| `run_psyop_cancel` | `psyops`: scraps a psyop's run |
| `list_structured_decision_agents` | `psyops`: the agents a stage may ask |

None of these calls X, save `run_psyop_gather`, whose gathering is
paid for as any read is, and `request_credits`, which asks X what the
balance is.

## Reading

```json
{ "post_id": "1894512345678901234", "media": true, "max_age_seconds": 60 }
```

```json
{ "id": "1894512345678901234", "author_id": "295218901", "text": "…", "created_at": "2026-12-11T09:12:00Z",
  "likes": 5210, "reposts": 410, "replies": 388, "quotes": 61, "views": 901222,
  "media_count": 1, "media": [{ "type": "photo", "url": "https://pbs.twimg.com/media/….jpg" }],
  "in_reply_to": "1894500000000000000",
  "cost": 0.01, "left": 2.49, "cached": false, "fetched": "2026-12-11T20:15:02Z" }
```

- **Every read states `cost` and `left`**, in US dollars, and
  `cached` and `fetched`.
- **A post states who wrote it as `author_id`, and nothing else of
  them.** X gives a post's author beside it only when asked, and
  charges for one as for a user: twice what the post costs. So no
  read of posts asks for authors. `get_users` reads the users of ids,
  100 at most, for the posts whose authors matter.
- **`media`**, `true` or `false`, and `false` where absent, has X
  asked for each post's pictures and videos, which it gives beside
  the post: 0.005 each, and a post has 4 at most. Without it a post
  states `media_count`, how many it has, and no `media`.
- **`max_age_seconds`** is how old an answer from the cache may be:
  900 where absent, 86400 at most, and `0` always asks X.
- **A list** takes `count`, 20 where absent and 100 at most, and
  answers `next` where there is a page after, which `after` asks for.
  X gives no way back. `count` is 10 at least for `search_posts` and
  `list_replies`, and 5 at least for `list_mentions`, which are the
  fewest X gives a page of.
- **A handle** is given with or without its `@`.
- **`get_users`** answers `users`, in the order asked, and `missing`,
  the ids X has no user of. An id named twice is asked for once.
- **`open_attachment`** answers content: a text block that says of
  it, then the picture or the video. It reads the post with its
  media, whatever `get_post` was asked. Only an address the post
  itself has is fetched.
- **X saying to wait** is an error that says until when.

## The cache

Every read of X's API is kept, as the whole of what X answered, in
the image's database. What everyone may see is every tool's of the
image: what one agent's tool read is what another's is answered, for
the same call, and it costs neither anything.

- **An entry is what X answered one address.** Every call of one
  endpoint asks the same fields, so a psyop's read and a tool's are
  one entry. A read with `media` and one without are two.
- **Every tool's:** a search, the replies to a post, a user by its
  handle, and users by their ids. A search gives only what everyone
  may see.
- **The account's alone:** `get_me`; a post read by its id, and a
  psyop's `for_you` posts, which are read by id; and whom a protected
  account follows or is followed by. A post is read without its
  author, so nothing says whether it is a protected account's, which
  only that account's followers may see.
- **A timeline, mentions and bookmarks are apart already**: the
  account's id is in their address.
- **Not kept:** an answer with nothing in it, an answer that is a
  failure, and an answer over 1 MiB.
- **Pictures and videos are not kept.**
- **It is cleaned when it is written to**, which is the only time it
  grows: every entry older than 24 hours is deleted, and then the
  oldest, until what is kept is 1 GiB at most.

## Money

X sells its API by use, and states no cost in its answers. The tool
counts what each call costs, by X's price list as X's pricing page
stated it on 2026-12-11.

| What X gives back, or takes | Counted at |
|---|---|
| a post | 0.005 |
| a user | 0.010 |
| a picture or a video beside a post | 0.005 |
| a post made, a reply, a quote | 0.015, or 0.200 with a link |
| a like, a repost, a follow | 0.015 |
| an unfollow | 0.010 |
| a bookmark | 0.005 |

- **A read costs what X gave back**, each thing at its price, and
  not the call.
- **Nothing is counted as free.** X says it charges an X App for one
  post or user once in a UTC day, and calls that no promise; and
  whatever else calls X with the app is not seen here. So every post
  and user X gives is counted, each time. Where X did charge less,
  [the balance](#the-balance) shows it when X is next asked.
- **A read answered from the cache costs nothing.**
- **A write is charged its price once, when X takes it.** One X
  refuses costs nothing.
- **A call is covered twice before X is asked**: by the agent's
  quota, and then by the X App's balance. One that either does not
  cover at the most it could cost is refused. Of a list, the most is
  `count` posts, each with 4 pictures or videos where `media` is
  asked.
- **Prices are in the image.** When X changes them, the image is
  released again.

### The quota

`quota_usd` is the most this agent may spend at X in any 24 hours.

- **It is over the last 24 hours**, at every moment: what was spent
  leaves it 24 hours after it was spent.
- **A call holds the most it could cost while it runs**, and what one
  call holds is left to no other. Holds are taken one at a time, so
  calls that run at once cannot together spend past the quota. What a
  call did not spend of its hold is free again when it ends.
  `get_status` states what is held now, as `held`.
- **What a refusal says**: what the call could cost, what is left,
  what is held, and when the oldest spending leaves the 24 hours.

### The balance

X bills one account for every call made with the X App, whichever
agent's account made it. What is left there is the app's **balance**,
which X states at `GET /2/usage/credits`.

- **It is kept in the image's database**, for every tool of the
  image: one number, and when X stated it. It is what X states as
  bought and as given, together, so it is below nothing where the
  app owes: X's own total hides a debt, which what is bought next
  pays first.
- **A call takes the most it could cost from it, in one statement**,
  where what is kept is under 60 seconds old and covers it.
- **One over 60 seconds old is asked of X first**, by one tool at a
  time: whoever needs it takes a lock in the image's database, looks
  again, and only then asks. What X states is written, less what the
  call takes.
- **When the call ends, what it took and did not spend is put back.**
  A call X refused gets all of it back. It is not put back where X
  was asked again since the call began: X's figure took the tool's
  count's place then.
- **The balance is the tool's count for a minute at most.** Each
  time X is asked, what the tools counted since is replaced by what
  X says, so what else spends from the app, and what X charged less
  for, are both in it.
- **A call it does not cover is refused**, and X is not asked for
  it:

  ```
  the X App's credit balance does not cover this: `search_posts` could cost 0.5 US dollars, and the balance is 0.285, as X stated it at 2026-12-13T20:15:02Z. Every agent of this tool spends from that one balance. Call `request_credits` with a `minimum_usd` of 0.5 at least: it asks a person to add credits at X, and waits for them
  ```

- **Where X will not state the balance, the call is refused**, with
  X's reason: nothing is spent from a balance that is not known.
- **`get_status` states it** as `balance`, with `balance_fetched`,
  as kept. It asks X nothing.
- **The quota is looked at first.** A call the quota refuses takes
  nothing from the balance.

### Asking for credits

```json
{ "minimum_usd": 5, "timeout_seconds": 3600 }
```
```json
{ "met": true, "balance": 12.4, "minimum": 5.0, "fetched": "2026-12-13T20:31:44Z" }
```

`request_credits` has a person bring the balance to `minimum_usd`,
and waits for them.

- **Where the balance is that much, it answers at once**, with
  `already`. X is asked where what is kept is over 60 seconds old.
- **Otherwise the tool goes into credits mode**, where it is idle or
  delivering its write queue. A request stands, of whoever the
  template's `requests` reach, that says how much to add, what the
  balance is and what is wanted, with a link to the frontend. It is
  made again when what is short changes.
- **Its frontend shows X's developer console**, signed in as it was
  last left, with a panel that says how much to add and has a
  **Check** button. The mode takes nothing of the X App.
- **X is asked for the balance every 60 seconds**, and at once when
  someone answers the request or clicks **Check**.
- **A reply that says something is the tool's answer.** The wait
  ends, whatever the balance is, and the answer is content: first a
  text block of JSON with `met`, `replied`, the `balance`, the
  `minimum` and `fetched`, and then the reply as it was written. It
  is for the agent to read: a person who will not add credits says so
  there.
- **An empty reply is a person saying they are done.** X is asked,
  and where the balance is still short the request is made again.
- **It answers `met` when the balance is enough.**
- **`timeout_seconds` is how long it waits**: 1800 where absent, which
  is half an hour, and 7200 at most. Where it runs out first, the call is an error that says
  what the balance is, the request is withdrawn, and the tool leaves
  the mode. Calling again asks again.
- **One tool of the image shows the console at a time.** Another's
  call asks nobody and shows nothing: it watches the balance, which
  the first is having raised, answers when it is enough, and takes
  its turn at the console when the first has ended.
- **One call of a tool asks at a time.** Another waits for it, within
  its own time.
- **Refused where the balance is short and the tool is not idle**: a
  gather that waits for a person to scroll has the browser. While
  credits are asked for, a gather that needs scrolling is refused.
- **While the request stands, the tool is kept running**, as the
  daemon keeps any tool whose request is open.
- **What X charges for stating the balance, if anything, is not
  counted.**

## Writing

- **The agent writes freely, up to its quota and the X App's
  balance.** Nothing waits for anyone.
- **A thing is done to a post once**: one like, one reply, and one
  quote or repost, of which either excludes the other. A user is
  followed once, until it is unfollowed. A repeat is refused before
  anything is spent.
- **Text is 1 to 280 characters.** One that holds a link, which is
  anything X would make one of, costs what X charges a post "with a
  URL".
- **A write X refuses is an error**, with X's reason, save a reply or
  a quote X refuses for the conversation's sake: that one is kept for
  a person to post. See [the write queue](#the-write-queue).

## Psyops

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

### Sources

- **`search`**, with its `query`; **`timeline`**; **`mentions`**;
  **`for_you`**. A psyop has 1 to 10.
- **`for_you`** is the posts a person scrolled past in X's For You
  feed. It takes the newest of them, `max_posts` at most, and reads
  them through the API, which is paid for as any read is. What it
  does not take is not kept for a later run, as no source keeps
  anything from one run to the next: those are cleared, unread and
  unpaid for. A psyop has one at most, and its gather waits for a
  person to save them: see [the For You wait](#the-for-you-wait).
- **A `for_you` source's `filter` is applied before anything is paid
  for**, where it can be: a post that fails it by what X's page
  showed of it is cleared, and is never asked of X. A post with
  nothing noted is read, and filtered then. `max_posts` counts the
  posts that pass that first filter.
- **`max_posts`** is how many a source reads at most: 100 where
  absent, 500 at most.
- **`filter`** keeps the posts that pass every member it gives:
  `min_likes`, `max_likes`, and the same of `reposts`, `replies` and
  `views`, and `min_age_seconds`, `max_age_seconds`.
- **`priority`** orders the sources: posts of a lower number come
  first, and those of a source with none come last. Within one
  priority, `sort` orders them: `newest`, `oldest`, `likes`,
  `reposts` or `replies`.
- **A post is taken once**, and never one the psyop delivered before.

### Stages

A stage scores every post it is given, from 0 to 1, and keeps those
that pass. A psyop has 255 at most, and with none, everything it gathers
passes.

A stage is two things: its **structured decisions**, which score the
posts, and what it keeps of them.

| Member of a stage | What it is |
|---|---|
| `structured_decisions` | who is asked, and what: 255 at most. With none, nobody is asked |
| `output_threshold` | keeps the posts at or above a score, from 0 to 1 |
| `output_top` | then keeps the best few: `{"type": "fixed", "value": 5}`, or `{"type": "fraction", "value": 0.2}`, which rounds up |

A structured decision asks one agent one thing of the stage's posts.

| `type` | asks its agent | scores a post |
|---|---|---|
| `score` | of each post, which of `levels` it is | 0 at the first level, 1 at the last |
| `rank` | of each pool of posts, which one | by how it was chosen among its pools |

| Member of a structured decision | Required | What it is |
|---|---|---|
| `type` | yes | `score` or `rank` |
| `weight` | yes | how much it counts beside the stage's others: more than 0 |
| `agent` | yes | whom it asks |
| `instructions` | yes | what the agent is asked |
| `levels` | for `score` | 2 to 20, from the least to the most |
| `batch` | no | `score`: how many posts one decision asks of, 20 where absent, 50 at most |
| `pool`, `rounds` | no | `rank`: how many posts are chosen among at once, 10 where absent, and how many rounds, 3 where absent |
| `post_id`, `author`, `metrics`, `images` | no | what the agent is shown of a post: each `false` where absent |

- **`agent`** is one `list_structured_decision_agents` answers, named
  as it is there: `{"template": …, "index": …}`, and where it is on
  another daemon, with its `relay`, as `{"template": …, "index": …,
  "relay": ["3xK9qT0aB2c"]}`. A psyop that names another is refused
  when it is set.
- **An agent is never named by its name.** The list states the name
  where an agent has one, for reading.
- **It is the daemon's own structured decision**, which an agent
  answers with numbers. The agent's image must answer them.
  Objective-Superintelligence and Python-Agent do; the model loops
  `cc`, `codex`, `openrouter`, `lone` and `hermes` do not.
- **A `rank`** of no more posts than a pool holds scores a post the
  probability it was given. With more, the first round pools the
  posts as they came, and each later one sorts them by their score so
  far and pools neighbours; a post's score is the mean of its rounds.
- **What the agent is shown** of a post beside its text is the
  structured decision's own: two of one stage may show different
  things.

  | Member | The agent is shown | At X, a post |
  |---|---|---|
  | `post_id` | the post's id, and its address at X | nothing |
  | `author` | who wrote it: the handle, and the name | 0.010 |
  | `metrics` | its likes, reposts, replies, quotes and views | nothing |
  | `images` | its pictures, and a still of each video | up to 0.020 |

- **`post_id` is for an agent that can read a post from its id or its
  address.** The agent's answer names a post by its id either way.
- **`author` and `images` are paid for in the gather**, for every
  post, where any structured decision of the psyop has them: the
  gather then reads the authors of the posts it kept, each once, and
  asks X for each post's pictures and videos. A psyop none of whose
  structured decisions has them reads neither. A video is shown as
  its still, and not as a video.

#### How a stage's structured decisions are weighed

1. **Each scores every post**, as its `type` says.
2. **Its scores are made shares**: each divided by their total, so
   that they add up to 1 over the posts. A `score` and a `rank` are
   then alike, however many pools the `rank` had. Where the total is
   nothing, every post has an equal share.
3. **A post's shares are weighed**: the mean of them, each by its
   structured decision's `weight`. Only the proportions between
   weights count: 2 and 1 are as 4 and 2.
4. **The result is set against the best post**, which is 1. So
   `output_threshold` is of the best: 0.5 keeps the posts at least
   half as good as the stage's best, however many posts there are.

- **Shares keep proportions.** A post scored twice another has twice
  its share. Scores that barely differ stay nearly alike: nothing is
  stretched.
- **A structured decision that scores every post alike says nothing
  of their order**, whatever its weight.
- **One that sets a post far above the rest counts for more** than
  one of the same weight that spreads its scores evenly.
- **The posts go on best first**, and as they came where two are the
  same.

#### Who is asked when

- **Agents that differ are asked at once.**
- **One agent is asked its structured decisions one after another,
  in the order they are written**: the first is answered whole, every
  batch or round of it, before the second begins.
- **A stage waits for every agent it asks**, however long that takes.

#### What fails

- **A structured decision that fails is left out**, and the others
  decide: their weights make up the whole. The stage's answer states
  `failed`, each with which `structured_decision` of the stage it
  was, the first being 1, and `why`. The run's `last_outcome` keeps
  them, each with its `stage`.
- **Where every one fails, the stage fails**, with each one's reason.
  Nothing has changed: it is still the next step, and may be run
  again.

#### A stage that asks nobody

A stage with no `structured_decisions` scores every post 1, and keeps
the order the gather gave. Its `output_top` then keeps the first few:
with `sort` set to `likes`, the most liked.

```json
{ "output_top": { "type": "fixed", "value": 5 } }
```

### What a run can cost

`set_psyop`, `get_psyop` and `list_psyops` state `max_cost`: the most
one run of the psyop can cost at X, in US dollars.

- **It is the gathering's**, and nothing else of a run is X's. For
  each source:

  | What | For each of | At |
  |---|---|---|
  | its posts | `max_posts`, and X's smallest page past it | 0.005 |
  | their pictures and videos, where a structured decision has `images` | the same posts | 0.020 |
  | their authors, where a structured decision has `author` | `max_posts` | 0.010 |

- **A search may read 9 posts past its `max_posts`, and mentions 4**,
  since X gives a page of no fewer than 10 and 5.
- **A run costs less** by whatever the cache answers, whatever X has
  fewer of, whatever a `for_you` source's filter rules out before it
  is read, and by every author who wrote more than one of the posts.
- **A gather is refused unless that much is left of the quota**, and
  held by no other call, **and the X App's balance covers it**: see
  [running](#running).
- **What an agent that ranks costs to run is not counted.**

### Running

A run is the agent's to step through, with three tools.

```json
{ "name": "eth replies", "timeout_seconds": 7200 }
```
```json
{ "name": "eth replies", "gathered": 142, "cost": 0.87, "next": { "stage": 1, "of": 2 } }
```
```json
{ "name": "eth replies", "stage": 2 }
```
```json
{ "name": "eth replies", "stage": 2, "of": 2, "given": 31, "passed": 5, "ended": "delivered", "queued": 5, "in_queue": 12, "cost": 0.87 }
```

- **`run_psyop_gather` begins a run**: it gathers the psyop's posts,
  and keeps them for its stages. It is refused where a run of the
  psyop is begun already.
- **`run_psyop_stage` runs the next stage**, by its number, the first
  being 1, on what the step before it kept. Any other stage is
  refused, and what is refused says which step is next.
- **The last stage delivers**: what passes it is put in the queue,
  and nothing of the run is kept. A psyop with no stage delivers at
  its gather.
- **A stage that fails changes nothing**: it is still the next step,
  and may be run again. A stage fails where every one of its
  structured decisions does; one that fails beside others that answer
  is left out, and the stage says so.
- **`run_psyop_cancel` scraps a run**: what it gathered, what a
  person saved for it, and a step of it in progress, which is
  stopped. Nothing is queued, and what gathering cost is not given
  back.
- **A psyop runs only when the agent runs it.** To run a step later,
  or without waiting, have
  [Background](https://github.com/divergenetwork/Background) call it.
- **Each call is its step.** It answers when the step has ended, and
  takes as long as the step takes.
- **No time is set on the agent that ranks.** The tool watches that
  agent's log from its decision to the decision's response, and the
  watch ends when the agent's run does.
- **A gather holds its `max_cost` of the quota, from its beginning to
  its end.** It is refused, before anything is read and before anyone
  is asked to scroll, where that much is not left and free. So gathers
  that run at once cannot together spend past the quota, and one that
  begins is paid for to its end. What it did not spend is free again
  when it ends, and when it is cancelled.
- **A gather takes its `max_cost` from the X App's balance too**,
  before anything is read, and is refused where the balance does not
  cover it: see [the balance](#the-balance). The balance gets back
  what the gather did not spend, when it ends and when it is
  cancelled.
- **A gather spends from what it holds, and from nothing else.**
  Should X give more than was asked of it, gathering ends there, the
  run goes on with what it has, and `gathering_stopped` says why.
  Where that leaves the authors unread, the posts go on without them.
- **Where X says to wait, gathering waits.**
- **One step of a psyop at a time.**
- **`get_psyop` states `progress`** where a run is begun: the next
  stage, and how many posts wait for it. Setting a psyop that has a
  run begun scraps the run.

### The For You wait

A psyop with a `for_you` source needs a person: X's API does not give
that feed. So its gather asks one, and waits, before it reads anything
else: a gather nobody scrolls for has read nothing of its other
sources, and has cost nothing. What it holds of the quota, it holds
while it waits.

- **The tool goes into scroll mode.** Its frontend is X, as it is when
  idle, with a panel over it: what the agent wants, how many posts are
  saved of how many, and a **Save** button.
- **A request stands**, of whoever the template's `requests` reach,
  with a link to the frontend. It is made again 3 seconds after
  someone answers it, while posts are still wanted.
- **Nothing is captured until a person clicks Save.** A Save reads
  the posts on the page at that moment. X keeps only the posts near
  the screen on the page, so a person scrolls, saves, and scrolls on.
- **A Save reads each post's id**, and what the page shows of it: its
  likes, reposts, replies and views, and when it was made. Nothing
  else is read. The page is asked of the browser as a document, and
  nothing is run in it.
- **A saved post is kept only where the psyop could take it**: it
  passes the source's `filter` by what the page showed, and the psyop
  has not delivered it before.
- **The wait ends when the source's `max_posts` are kept.** The panel
  goes, the request is withdrawn, and the gather reads those posts
  through the API, which is where they are paid for.
- **`timeout_seconds` is how long the gather waits**: 3600 where
  absent, 86400 at most. Where it runs out first, the tool leaves
  scroll mode, the call is an error that says how many were saved of
  how many, nothing is kept, and nothing was paid.
- **One psyop is scrolled for at a time**: the tool has one browser.
  Another's gather waits in line, in the order they were called, until
  the gather before it has ended. Its `timeout_seconds` runs from its
  call: one still in line when it runs out is an error, and nobody was
  asked for it. While it waits it holds its `max_cost`.
- **No tab is checked.** What a person saves is what is collected,
  whichever page of X they are at.

## The write queue

X's API refuses a reply or a quote where the account has not been
mentioned and is no part of the conversation. X's own site refuses the
same account nothing of the kind. So what the API refuses that way is
kept, and a person posts it by hand, as the agent's account, in the
frontend.

```json
{ "queued": true, "write_queue_id": 7, "why": "Forbidden: You are not allowed because you have not been mentioned or are not part of the conversation thread.", "cost": 0, "left": 0.97 }
```

- **Only that refusal is kept**: X's status 403, with a reason that
  holds `not allowed because`. Any other refusal is an error, as any
  write's is.
- **`reply_to_post` and `quote_post` answer `queued`**, with what
  names the post in the write queue and X's reason. It costs nothing.
- **What waits counts as done.** A second reply to that post is
  refused while one waits, and after a person has posted it.
- **`list_write_queue` lists what waits**, the oldest first, and
  **`remove_from_write_queue` withdraws one**, after which the agent
  may reply to, or quote, that post again.
- **100 wait at most.** One past that is an error, with X's reason.
- **The agent is told nothing when a person posts one.** It is listed
  no longer.

### When a person is asked

- **A timer of 5 minutes begins when a post joins the write queue**,
  and begins again with each one that joins after it. So an agent in
  the middle of many replies has people asked once, when it is done.
- **When the timer has run out, the tool is in delivery mode**: a
  request stands, of whoever the template's `requests` reach, with a
  link to the frontend. It is made again 3 seconds after someone
  answers it, while posts wait.
- **The timer is kept in the database.** The tool is `lazy`, and is
  often stopped before 5 minutes have passed: it reads the timer when
  it next starts, and asks at once where it has run out.
- **Delivery mode is the least of the modes.** It begins only where
  the tool is idle and no gather is scrolled for or waits in line to
  be. A gather that needs a person to scroll takes its place, and so
  does a sign-in that lapsed: the request is withdrawn, and the timer
  begins again for what is left.
- **A post that joins while a person is delivering just joins**, and
  begins no timer.
- **While the request stands, the tool is kept running**, as the
  daemon keeps any tool whose request is open.

### What a person does

- **The browser is at the front post's own page on X**, the oldest
  that waits.
- **The panel says whether it is a reply or a quote**, holds its text
  with a **Copy** button, and the steps: click Reply, or Repost and
  then Quote; paste; post.
- **The person clicks Posted**, the post leaves the write queue, and
  the browser goes to the next one's page. Nothing is detected, and
  the tool types nothing into X.
- **There is no other button.** One a person cannot post stays in
  front until the agent withdraws it.
- **When none is left, the panel goes**, and the frontend is X again.

## The queue

- **What passes the last stage is put in the queue**: each post with
  its `score`, the `psyop`, and the psyop's `message`.
- **A post is in the queue once**, in the place it first came.
- **`list_delivery_queue` removes nothing.** `mark_delivery_handled` removes what the
  agent names, all of it or none.

## What it keeps

| Where | What |
|---|---|
| The image's database | the X App, the cache, the X App's balance at X and when X stated it, and the browser profile signed in at X's console |
| The instance's database | the account and its tokens, what was spent in the last 24 hours, what was done to which post and user, the write queue and its timer, the psyops and how each last ran, what a failed stage was given, what each psyop delivered, the queue, and the posts a person scrolled past that no psyop has taken |

What was done to which post, and what each psyop delivered, are kept
without end: each is an id a row, and the second goes with its psyop.

## What it needs

1.25 GiB of memory and 1 GiB of disk, and outbound HTTPS to X. Nearly
all of the memory is the browser's, and is held only while a person
has the frontend open.

Of the daemon, one grant over the agents `structured_decision_agents`
reaches, one over the daemons `structured_decision_daemons` reaches,
and one for each of `requests`. Where `psyops` is `false`, it asks
for the last alone: no stage asks an agent.

```json
{ "agents": { "actions": ["message", "list"], "within": { "any_tags": ["structured-decisions"] } } }
{ "daemons": { "actions": ["relay", "list"], "within": { "ids": ["3xK9qT0aB2c"] } } }
{ "accounts": { "actions": ["request"], "within": "any" } }
```

`message` is how a stage puts a structured decision to its agent.
`list` is how `list_structured_decision_agents` answers, and how a
stage's agent is checked. `relay` is how an agent of another daemon is
listed and asked: that daemon then judges the request as the account
its record names, so what may be asked there is that daemon's to say.
The daemons' `list` is how the tool finds the records it may relay
to. `request` is how a person is asked to set the tool up. The
tool sends its own agent no message.

## Not verified

The tool's tests play X's part with a server of their own and the
daemon's with a fake, and use a real Postgres. Nothing here has been
run against X or against a daemon.

Of the frontend, not observed:

- registering an X App and signing an account in, which are a
  person's to do at X: the steps the panel gives are those the old
  plugin's code took a person through, and X's console may have
  changed since;
- buying credits in X's console, and where in it they are bought;
- that the console's sign-in, put back in another agent's container,
  is still a sign-in to X;
- that the lock every tool of the image contends for holds through
  the daemon's Postgres proxy.

Of the balance, taken from X's documents as they stood on 2026-12-13,
and not observed:

- that `GET /2/usage/credits`, asked with an agent's account's token,
  states the balance of the account that pays for the X App. X's
  document takes a user's token there and names no scope. **Where it
  does not, every call that spends is refused**, with X's reason: it
  is the first thing to try against X;
- what X charges for that call, if anything, and how often it may be
  made: the document says neither;
- how soon after a call X's balance shows it.

Of what X charges, taken from X's documents or from the old plugin's
code, and not observed:

- which scopes X needs for each call, the fewest and the most each
  list gives, and the words of X's refusals;
- what X charges for a like, a repost, a follow and an unfollow: its
  price list names none, and this takes the first three to be its
  "User Interaction: Create" and the last its "Interaction: Delete";
- that X charges for the author it gives beside a post, which is why
  no read asks for one, and for a picture or a video beside a post,
  which this counts at 0.005. X's own documents say neither. Others
  report that X has charged for both since 2026-11-22;
- what makes a post one "with a URL";
- how X refuses a call for want of credits.
