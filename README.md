# X-Psychological-Operations

X-Psychological-Operations for
[Diverge](https://github.com/divergenetwork/Diverge): the tool an agent
reads and writes on X with, and gathers and ranks posts with. It is
not X's, and X does not endorse it.

| | |
|---|---|
| **Image** | [`registry.diverge.network/ronald/x-psychological-operations`](https://diverge.network/registry/ronald/x-psychological-operations) |
| **Folder** | [`x-psychological-operations`](x-psychological-operations) |
| **Document** | [`x-psychological-operations/.diverge/DIVERGE.md`](x-psychological-operations/.diverge/DIVERGE.md) |
| **Design** | [`reports/DESIGN.md`](reports/DESIGN.md), [`reports/TOOLS.md`](reports/TOOLS.md) |

An agent's tool is one X account. Through it the agent reads X and
writes to it, within a quota of dollars a day, and makes psyops:
pipelines that gather posts, have another agent rank them with a
structured decision, and put what passes in the agent's queue.

- **32 tools**: 11 that read X, 8 that write to it, and 13 of its own
  for its status, its queue, its write queue and its psyops.
- **A reply or a quote X's API refuses is posted by a person**: it
  waits in the write queue, and 5 minutes after the last one joined,
  people are asked to post what waits, in the frontend.
- **A psyop's run is stepped through**: a gather, then each stage in
  turn, the last of which delivers. A psyop that reads the For You
  feed asks a person to scroll it in the frontend and save posts.
- **Every read is cached** for every agent of the tool at once, 15
  minutes unless a call says otherwise and a day at most.
- **Every call says what it cost**, by X's price list, and what is
  left of the quota.
- **Its frontend is a browser**, in the tool's container, with a
  panel of steps over it: a person registers the X App there, once
  for every agent, and signs each agent's account in. The tool asks
  for both until they are done. After that the frontend is X, signed
  in as the agent's account.
- **The browser runs only while a person has the frontend open.**

The [document](x-psychological-operations/.diverge/DIVERGE.md) says
the rest.

## Building and testing

```sh
cargo test --locked
podman build -f x-psychological-operations/Containerfile .
```
