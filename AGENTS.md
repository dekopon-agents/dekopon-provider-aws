# Guidance for coding agents

This repository builds one Wasm component that calls AWS for a Dekopon agent. Core's [boundaries](https://github.com/dekopon-agents/dekopon/blob/main/AGENTS.md#boundaries-that-must-survive), [Rust guidelines](https://github.com/dekopon-agents/dekopon/blob/main/AGENTS.md#rust-guidelines) and [comments](https://github.com/dekopon-agents/dekopon/blob/main/AGENTS.md#comments) apply.

- The guest never holds a key, session token or signature. It names a login, a service and a region, and the broker signs the request after checking it.
- There are no static AWS keys anywhere, tests and examples included. The broker gets a short-lived role session through web identity.
- Tests use made-up accounts, names and answers.

The shared [provider-workflows](https://github.com/dekopon-agents/provider-workflows) job is `ci / validate`. Clone it as a sibling and run its `build.sh`. No `CHANGELOG.md` change in a feature pull request: the commit has one `Changelog:` trailer for each entry a user would notice. Pull requests never push to main.
