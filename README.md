# dekopon-provider-aws

A plugin that lets a [Dekopon](https://github.com/dekopon-agents/dekopon) agent call AWS. The broker signs each request with a role it gets through web identity, so the plugin never holds a key.

Not built yet. This is the scaffold: the component builds, loads and says that it can't call AWS.
## Local validation

With [provider-workflows](https://github.com/dekopon-agents/provider-workflows) checked out alongside this repository:

```sh
../provider-workflows/build.sh
DEKOPON_PROVIDER_COMPONENT="$PWD/aws-provider.wasm" cargo test --locked
```

Licensed under Apache-2.0 or MIT, at your option.
