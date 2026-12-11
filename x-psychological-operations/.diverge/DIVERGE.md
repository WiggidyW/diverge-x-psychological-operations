---
{
  "type": "tool",
  "name": "x-psychological-operations",
  "description": "A tool an agent reads and writes on X with, as one X account, within a quota of dollars, and gathers and ranks posts with.",
  "schema": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "title": "Arguments",
    "description": "The arguments a tool of this image is made with: who may rank for\nit, how much it may spend, and whom it may ask.",
    "type": "object",
    "properties": {
      "structured_decision_agents": {
        "description": "The agents of this daemon a psyop's stage may ask, to rank its\nposts: a reach over the daemon's agents, as a grant's `within`\nstates one. `\"any\"`, `{\"agents\": [{\"template\": …, \"index\":\n…}]}`, or tags, as `{\"any_tags\": [\"structured-decisions\"]}`. The\ntool may send those agents a structured decision, and list\nthem, and no others of this daemon. A list of none,\n`{\"agents\": []}`, reaches none.",
        "$ref": "#/$defs/AgentsWithin"
      },
      "structured_decision_daemons": {
        "description": "The other daemons whose agents a psyop's stage may ask as well:\na reach over this daemon's records of them, as a grant's\n`within` states one. `\"any\"`, `{\"ids\": […]}`, or tags of the\nrecords, as `{\"any_tags\": [\"judges\"]}`. The tool may relay to\nthose daemons, and list them: whichever agents one of them lets\nit list may be asked, through that daemon. A list of none,\n`{\"ids\": []}`, reaches none: a stage then asks agents of this\ndaemon alone.",
        "$ref": "#/$defs/Reach_DaemonsListed"
      },
      "quota_usd": {
        "description": "The most the agent may spend at X in any 24 hours, in US\ndollars: more than 0. What a call costs is counted by X's price\nlist, and a call the rest of this would not cover is refused.",
        "type": "number",
        "format": "double"
      },
      "requests": {
        "description": "Whom the tool may ask to set it up: each a [`Request`]. While\nthe image has no X App, or the agent no X account, the tool\nmakes a request of whoever these reach, which links to its\nfrontend. With none, nobody is asked, and a person has to know\nto open the frontend.",
        "type": "array",
        "items": {
          "$ref": "#/$defs/Request"
        }
      }
    },
    "additionalProperties": false,
    "required": [
      "structured_decision_agents",
      "structured_decision_daemons",
      "quota_usd",
      "requests"
    ],
    "$defs": {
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
        "description": "Some of the accounts, the agents, the standalone tools or the\ndependency tools a daemon has, that the tool may make a request of:\na kind, and how far into it the tool reaches.\n\nIt is an object of one member, named for the kind, holding the\ndaemon's own grant for it: `{\"accounts\": {\"actions\": [\"request\"],\n\"within\": \"any\"}}`.",
        "oneOf": [
          {
            "description": "Accounts: people, at their viewers.",
            "type": "object",
            "properties": {
              "accounts": {
                "$ref": "#/$defs/RequestOverReach_AccountsListed"
              }
            },
            "required": [
              "accounts"
            ],
            "additionalProperties": false
          },
          {
            "description": "Agents.",
            "type": "object",
            "properties": {
              "agents": {
                "$ref": "#/$defs/RequestOverAgentsWithin"
              }
            },
            "required": [
              "agents"
            ],
            "additionalProperties": false
          },
          {
            "description": "Standalone tools.",
            "type": "object",
            "properties": {
              "standalone_tools": {
                "$ref": "#/$defs/RequestOverStandaloneToolsWithin"
              }
            },
            "required": [
              "standalone_tools"
            ],
            "additionalProperties": false
          },
          {
            "description": "Dependency tools.",
            "type": "object",
            "properties": {
              "dependency_tools": {
                "$ref": "#/$defs/RequestOverDependencyToolsWithin"
              }
            },
            "required": [
              "dependency_tools"
            ],
            "additionalProperties": false
          }
        ]
      },
      "RequestOverReach_AccountsListed": {
        "description": "What the tool may do over a kind, and how far it reaches.",
        "type": "object",
        "properties": {
          "actions": {
            "description": "What it may do: `[\"request\"]`, and nothing else.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/Action"
            },
            "minItems": 1
          },
          "within": {
            "description": "How far it reaches, as the daemon's grant for the kind states\nit: `\"any\"`, a list, or tags.",
            "$ref": "#/$defs/Reach_AccountsListed"
          }
        },
        "additionalProperties": false,
        "required": [
          "actions",
          "within"
        ]
      },
      "Action": {
        "description": "What the tool may do over those it may ask.",
        "oneOf": [
          {
            "description": "Make a request of them.",
            "type": "string",
            "const": "request"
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
      "RequestOverAgentsWithin": {
        "description": "What the tool may do over a kind, and how far it reaches.",
        "type": "object",
        "properties": {
          "actions": {
            "description": "What it may do: `[\"request\"]`, and nothing else.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/Action"
            },
            "minItems": 1
          },
          "within": {
            "description": "How far it reaches, as the daemon's grant for the kind states\nit: `\"any\"`, a list, or tags.",
            "$ref": "#/$defs/AgentsWithin"
          }
        },
        "additionalProperties": false,
        "required": [
          "actions",
          "within"
        ]
      },
      "RequestOverStandaloneToolsWithin": {
        "description": "What the tool may do over a kind, and how far it reaches.",
        "type": "object",
        "properties": {
          "actions": {
            "description": "What it may do: `[\"request\"]`, and nothing else.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/Action"
            },
            "minItems": 1
          },
          "within": {
            "description": "How far it reaches, as the daemon's grant for the kind states\nit: `\"any\"`, a list, or tags.",
            "$ref": "#/$defs/StandaloneToolsWithin"
          }
        },
        "additionalProperties": false,
        "required": [
          "actions",
          "within"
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
      "RequestOverDependencyToolsWithin": {
        "description": "What the tool may do over a kind, and how far it reaches.",
        "type": "object",
        "properties": {
          "actions": {
            "description": "What it may do: `[\"request\"]`, and nothing else.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/Action"
            },
            "minItems": 1
          },
          "within": {
            "description": "How far it reaches, as the daemon's grant for the kind states\nit: `\"any\"`, a list, or tags.",
            "$ref": "#/$defs/DependencyToolsWithin"
          }
        },
        "additionalProperties": false,
        "required": [
          "actions",
          "within"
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
    "structured_decision_agents": { "any_tags": ["structured-decisions"] },
    "structured_decision_daemons": { "ids": ["3xK9qT0aB2c"] },
    "quota_usd": 2.5,
    "requests": [{ "accounts": { "actions": ["request"], "within": "any" } }]
  }
}
```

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
  hours, in US dollars. It is required, and more than 0.
- **`requests`** is whom the tool may ask to set it up: a list, each
  one kind and how far into it the tool reaches, as the daemon's own
  grant states it. `accounts`, `agents`, `standalone_tools` or
  `dependency_tools`, with `"actions": ["request"]` and a `within`.
  It is required. With an empty list nobody is asked, and a person
  has to know to open the frontend.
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
| **Deliver** | idle, replies or quotes wait in the write queue, their timer has run out, and no gather is scrolled for | the front one's page on X | a person has posted them all, or a gather's scroll takes its place |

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
  console is opened in a profile of its own, which is thrown away
  once the app is saved.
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
- **A browser, a window manager or a display that ends while someone
  looks is started again.**
- **The page states the memory the container holds**, at its lower
  left, as the kernel accounts it.
- **Whoever may open the frontend may act as the agent's account.**
  That is the daemon's `frontend` grant over this tool, and the tool
  asks nothing more.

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

| tool | what it does | X charges |
|---|---|---|
| `get_me` | the account this agent is | 0.010 |
| `get_post` | one post | 0.005, and 0.010 for its author |
| `list_replies` | the direct replies to a post, of the last seven days | 0.005 a post of the conversation, 0.010 an author |
| `search_posts` | X's recent search | 0.005 a post, 0.010 an author |
| `list_mentions` | the posts that mention the account | 0.005 a post, 0.010 an author |
| `list_timeline` | the account's home timeline | 0.005 a post, 0.010 an author |
| `get_user` | a user, by its handle | 0.010 |
| `list_following` | whom a user follows | 0.010 a user |
| `list_followers` | who follows a user | 0.010 a user |
| `list_bookmarks` | the account's bookmarks | 0.005 a post, 0.010 an author |
| `open_attachment` | a picture or a video of a post, to look at | what `get_post` does |
| `create_post` | posts | 0.015, or 0.200 with a link |
| `reply_to_post` | replies to a post, once | 0.015, or 0.200 with a link |
| `quote_post` | quotes a post, once | 0.015, or 0.200 with a link |
| `like_post` | likes a post, once | 0.015 |
| `repost_post` | reposts a post, once | 0.015 |
| `bookmark_post` | bookmarks a post | 0.005 |
| `follow_user` | follows a user, once | 0.015 |
| `unfollow_user` | unfollows a user | 0.010 |

### Everything else

| tool | what it does |
|---|---|
| `get_status` | whether X is set up, what was spent, what is left, what calls that run now hold of it, how many posts are queued, how many posts are saved from For You |
| `list_delivery_queue` | the posts in the queue |
| `mark_delivery_handled` | removes posts from the queue |
| `list_write_queue` | the replies and quotes X would not take, which wait for a person to post |
| `remove_from_write_queue` | withdraws one of them |
| `set_psyop` | makes a psyop, or replaces one |
| `get_psyop` | a psyop, and how it last ran |
| `list_psyops` | the psyops |
| `remove_psyop` | removes a psyop |
| `run_psyop_gather` | begins a run of a psyop: gathers its posts, and keeps them for its stages |
| `run_psyop_stage` | runs the next stage of a psyop's run; the last delivers to the queue |
| `run_psyop_cancel` | scraps a psyop's run |
| `list_structured_decision_agents` | the agents a stage may ask |

None of these calls X, save `run_psyop_gather`, whose gathering is paid for
as any read is.

## Reading

```json
{ "post_id": "1894512345678901234", "max_age_seconds": 60 }
```

```json
{ "id": "1894512345678901234", "author": "vitalikbuterin", "author_name": "vitalik.eth", "text": "…", "created_at": "2026-12-11T09:12:00Z",
  "likes": 5210, "reposts": 410, "replies": 388, "quotes": 61, "views": 901222,
  "media": [{ "type": "photo", "url": "https://pbs.twimg.com/media/….jpg" }],
  "in_reply_to": "1894500000000000000",
  "cost": 0.015, "left": 2.485, "cached": false, "fetched": "2026-12-11T20:15:02Z" }
```

- **Every read states `cost` and `left`**, in US dollars, and
  `cached` and `fetched`.
- **`max_age_seconds`** is how old an answer from the cache may be:
  900 where absent, 86400 at most, and `0` always asks X.
- **A list** takes `count`, 20 where absent and 100 at most, and
  answers `next` where there is a page after, which `after` asks for.
  X gives no way back. `count` is 10 at least for `search_posts` and
  `list_replies`, and 5 at least for `list_mentions`, which are the
  fewest X gives a page of.
- **A handle** is given with or without its `@`.
- **`open_attachment`** answers content: a text block that says of
  it, then the picture or the video. Only an address the post itself
  has is fetched.
- **X saying to wait** is an error that says until when.

## The cache

Every read of X's API is kept, as the whole of what X answered, in
the image's database. So every tool of the image shares it: what one
agent's tool read is what another's is answered, for the same call,
and it costs neither anything.

- **An entry is what X answered one address.** Every call of one
  endpoint asks the same fields, so a psyop's read and a tool's are
  one entry.
- **`get_me` is kept for each account apart.** A timeline, mentions
  and bookmarks are apart already: the account's id is in their
  address.
- **Not kept:** an answer with nothing in it, an answer that is a
  failure, an answer over 1 MiB, and an answer that holds a post of a
  protected account.
- **Pictures and videos are not kept.**
- **It is cleaned when it is written to**, which is the only time it
  grows: every entry older than 24 hours is deleted, and then the
  oldest, until what is kept is 1 GiB at most.

## Money

X sells its API by use, and states no cost in its answers. The tool
counts what each call costs, by X's price list as X's pricing page
stated it on 2026-12-11.

- **A read is charged for each post and each user X gives back**, a
  post's author among them, and not for the call.
- **X charges an X App for one post or user once in a UTC day.** The
  image's database keeps which it charged for today, so one that was
  paid for costs nothing again that day, to any tool of the image.
- **A read answered from the cache costs nothing.**
- **A write is charged its price once, when X takes it.** One X
  refuses costs nothing.
- **The quota is over the last 24 hours**, at every moment: what was
  spent leaves it 24 hours after it was spent.
- **A call is refused where what is left would not cover the most it
  could cost**: of a list, `count` posts and as many authors.
- **A call holds the most it could cost while it runs**, and what one
  call holds is left to no other. Holds are taken one at a time, so
  calls that run at once cannot together spend past the quota. What a
  call did not spend of its hold is free again when it ends.
  `get_status` states what is held now, as `held`.
- **Prices are in the image.** When X changes them, the image is
  released again.

## Writing

- **The agent writes freely, up to its quota.** Nothing waits for
  anyone.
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
    { "type": "rate", "agent": { "template": "aa11…", "index": 0 }, "instructions": "How much does this post invite a thoughtful reply about protocol design?",
      "levels": ["Not at all", "A little", "Clearly", "Strongly"], "output_threshold": 0.5 },
    { "type": "rank", "agent": { "template": "aa11…", "index": 0 }, "instructions": "Which of these posts is most worth replying to today?",
      "pool": 10, "rounds": 3, "output_top": { "type": "fixed", "value": 5 } }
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
that pass. A psyop has 5 at most, and with none, everything it gathers
passes.

| `type` | asks its agent | a post's score |
|---|---|---|
| `bare` | nothing | 1 |
| `rate` | of each post, which of `levels` it is | 0 at the first level, 1 at the last |
| `rank` | of each pool of posts, which one | how it was chosen among its pools |

- **`agent`** is one `list_structured_decision_agents` answers, named
  as it is there: `{"template": …, "index": …}`, and where it is on
  another daemon, with its `relay`, as `{"template": …, "index": …,
  "relay": ["3xK9qT0aB2c"]}`. A stage that names another is refused
  when the psyop is set.
- **An agent is never named by its name.** The list states the name
  where an agent has one, for reading.
- **A stage asks with a structured decision**: the daemon's own,
  which an agent answers with numbers. The agent's image must answer
  them. Objective-Superintelligence and Python-Agent do; the model
  loops `cc`, `codex`, `openrouter`, `lone` and `hermes` do not.
- **`rate`** takes `levels`, 2 to 20, from the least to the most, and
  `batch`, how many posts one decision asks of: 20 where absent.
- **`rank`** takes `pool`, how many posts are chosen among at once, 10
  where absent, and `rounds`, 3 where absent. With no more posts than
  a pool holds, a post's score is the probability it was given. With
  more, the first round pools the posts as they came, and each later
  one sorts them by their score so far and pools neighbours; a post's
  score is the mean of its rounds.
- **`author`**, **`metrics`** and **`images`** have the agent told
  who wrote a post, its counts, and shown its pictures.
- **`output_threshold`** keeps posts at or above a score, and
  **`output_top`** then keeps the best few:
  `{"type": "fixed", "value": 5}`, or `{"type": "fraction", "value":
  0.2}`, which rounds up.

### What a run can cost

`set_psyop`, `get_psyop` and `list_psyops` state `max_cost`: the most
one run of the psyop can cost at X, in US dollars.

- **It is the gathering's**, and nothing else of a run is X's: each
  source's `max_posts`, at 0.015 a post with its author.
- **A search may read 9 posts past its `max_posts`, and mentions 4**,
  since X gives a page of no fewer than 10 and 5.
- **A run costs less** by whatever X charged for already that day,
  whatever the cache answers, and whatever a `for_you` source's
  filter rules out before it is read.
- **A gather is refused unless that much is left of the quota**, and
  held by no other call: see [running](#running).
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
  and may be run again.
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
- **A gather spends from what it holds, and from nothing else.**
  Should X give more than was asked of it, gathering ends there, the
  run goes on with what it has, and `gathering_stopped` says why.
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
| The image's database | the X App, the cache, and which posts and users X charged the App for today |
| The instance's database | the account and its tokens, what was spent in the last 24 hours, what was done to which post and user, the write queue and its timer, the psyops and how each last ran, what a failed stage was given, what each psyop delivered, the queue, and the posts a person scrolled past that no psyop has taken |

What was done to which post, and what each psyop delivered, are kept
without end: each is an id a row, and the second goes with its psyop.

## What it needs

1.25 GiB of memory and 1 GiB of disk, and outbound HTTPS to X. Nearly
all of the memory is the browser's, and is held only while a person
has the frontend open.

Of the daemon, one grant over the agents `structured_decision_agents`
reaches, one over the daemons `structured_decision_daemons` reaches,
and one for each of `requests`:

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
- that the lock every tool of the image contends for holds through
  the daemon's Postgres proxy.

Taken from X's documents or from the old plugin's code, and not
observed:

- which scopes X needs for each call, the fewest and the most each
  list gives, and the words of X's refusals;
- what X charges for a like, a repost, a follow and an unfollow: its
  price list names none, and this takes the first three to be its
  "User Interaction: Create" and the last its "Interaction: Delete";
- whether X charges for the author that comes beside a post, which
  this counts;
- what makes a post one "with a URL";
- that X charges for one post or user once in a UTC day, as its page
  says.
