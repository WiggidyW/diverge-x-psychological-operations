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

## Building and testing

```sh
cargo test --locked
podman build -f x-psychological-operations/Containerfile .
```
