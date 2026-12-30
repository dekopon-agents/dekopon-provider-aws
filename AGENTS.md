# Guidance for coding agents

[Dekopon's](https://github.com/dekopon-agents/dekopon/blob/main/AGENTS.md) boundaries, Rust guidelines and
documentation rules apply here.
[provider-workflows](https://github.com/dekopon-agents/provider-workflows#build-locally) builds the
component.

- The plugin never holds a key, a session token or a signature. It names a login, a service and a region,
  and the broker signs. No AWS key appears anywhere, tests and examples included.
- Tests use made-up accounts, names and answers.
- One field that can hold a secret rules out the whole answer. Refuse both starting a Logs Insights
  query and fetching results because the query can unmask protected data and its ID can't tell you
  whether it did.

To add a service, take its model from the botocore wheel that `tests/operations.py` pins (move the pin first
if the service is newer). For global services, use the commercial partition's `aws-global` signing scope
from `endpoints.json`. Update `src/services.rs` and `tests/botocore-1.45.9.json`. Read every output and
its description before you change `tests/operations.py`. AWS can put a signed link in a field called
`Location` and mark harmless paging tokens as sensitive. Check `src/catalog.rs` against the pinned wheel with

```sh
python3 tests/operations.py botocore-1.45.9-py3-none-any.whl | cmp - src/catalog.rs
```
