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

- **28 tools**: 11 that read X, 8 that write to it, and 9 of its own
  for its status, its queue and its psyops.
- **Every read is cached** for every agent of the tool at once, 15
  minutes unless a call says otherwise and a day at most.
- **Every call says what it cost**, by X's price list, and what is
  left of the quota.
- **It has no frontend yet.** Nothing here registers an X App or
  signs an account in; the tool reads both from its databases, and
  says X is not set up until something has written them.

The [document](x-psychological-operations/.diverge/DIVERGE.md) says
the rest.

## Building and testing

```sh
cargo test --locked
podman build -f x-psychological-operations/Containerfile .
```
