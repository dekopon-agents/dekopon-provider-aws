# dekopon-provider-aws

A [Dekopon](https://github.com/dekopon-agents/dekopon) agent can call an AWS operation and pipe its JSON reply to `jq`. Run `aws --help` for service names, request formats and available logins.

```sh
aws backup GET '/copy-jobs/?state=FAILED' --region eu-central-1 --secret drn:secret:example/reader
```

The `aws.call` capability proposes the named login, signing service and region. The broker checks the grant, exchanges its web identity for a short-lived role session and signs the request. The plugin never holds the signing credentials. The grant and AWS role determine which operations can run, including writes. There is no confirmation or automatic retry.

## Reading replies

Each command makes one request. JSON replies keep their original values. An empty success prints `null`. XML replies keep the root element and text values. Siblings with the same name become a list, as do `member` and `item` even when they occur once. Other single elements keep their shape. XML attributes and namespace declarations are omitted.

The output limit is 1 MiB. Ask for a smaller page if needed. For example, pass `MaxRecords=20` to RDS, then repeat the call with `Marker=...` from the last result. A broker response limit may apply first. A failed command writes its reason to stderr. If a reply fails after a write, check the resource before repeating the operation.

## Limits

Use commercial AWS regions. For S3, put the bucket in the path and supply its region. The command does not follow redirects to another region. The broker refuses to sign paths with percent escapes other than `%20`, including an ARN that needs `%2F` inside a path segment.

REST calls support a method and path with an optional query. REST services returning JSON can also take a JSON body. Operations requiring extra headers, XML request bodies, raw file data or streams are unsupported.

## Local validation

With [provider-workflows](https://github.com/dekopon-agents/provider-workflows) checked out alongside this repository, run the following commands. The tests use scripted responses and make no AWS calls.

```sh
../provider-workflows/build.sh
DEKOPON_PROVIDER_COMPONENT="$PWD/aws-provider.wasm" cargo test --locked
```

To add a service, add a row in `src/services.rs` and pin its metadata in `tests/botocore-1.45.9.json`. The snapshot uses the latest `service-2.json.gz` metadata for each service in the botocore 1.45.9 distribution and the commercial partition's `aws-global` hostname and signing scope from `endpoints.json` for global services.

Licensed under Apache-2.0 or MIT, at your option.
