# dekopon-provider-aws

A [Dekopon](https://github.com/dekopon-agents/dekopon) agent can call an AWS operation and pipe its JSON reply to `jq`. Run `aws --help` for service names, request formats and available logins.

```sh
aws backup GET '/copy-jobs/?state=FAILED' --region eu-central-1 --secret drn:secret:example/reader
```

The `aws.call` capability proposes the named login, signing service and region. The broker checks the grant, exchanges its web identity for a short-lived role session and signs the request. The plugin never holds the signing credentials. The grant and AWS role determine which operations can run, including writes. There is no confirmation or automatic retry.

Before sending HTTP, the capability checks the operation against pinned AWS models. It refuses replies that can carry credentials, signing material or secret values, including newly issued credentials and presigned URLs. This applies even to direct calls with a permissive role. For example, API Gateway key metadata is available with `includeValue=false`. Asking for the value fails locally. Unknown operations, ambiguous routes and unrecognized exposure flags also fail locally.

One possible secret in a nested field rules out the entire reply. For example, CloudFront distribution details can contain origin credentials, and a CloudFormation resource ID can be a signed link. Try `ListStacks` for stack metadata or `ListExecutions` for Step Functions status. Even routine reads such as `DescribeListeners`, `DescribeCluster` and `GetDocument` can fail locally.

WAF request samples can include cookies and authorization headers, and rules can match a secret header value. SNS subscription attributes can include a password in the endpoint URL. The command refuses these reads and blocks potentially sensitive settings recorded by AWS Config, including query results. For metadata, try `wafv2 ListWebACLs`, `sns ListTopics` or `config ListDiscoveredResources`.

Logs Insights queries can unmask protected data. The command refuses both starting a query and fetching results by ID. Use `FilterLogEvents` without `unmask` for masked events. The role still needs to limit access to application data, including logs, function results and table rows where someone might have stored a secret.

## Reading replies

Each command makes one request. JSON replies keep their original values. An empty success prints `null`. XML replies keep the root element and text values. Siblings with the same name become a list, as do `member` and `item` even when they occur once. Other single elements keep their shape. XML attributes and namespace declarations are omitted.

The output limit is 1 MiB. Ask for a smaller page if needed. For example, pass `MaxRecords=20` to RDS, then repeat the call with `Marker=...` from the last result. A broker response limit may apply first. A failed command writes its reason to stderr. If a reply fails after a write, check the resource before repeating the operation.

## Limits

Use commercial AWS regions. For S3, put the bucket in the path and supply its region. The command does not follow redirects to another region. The broker refuses to sign paths with percent escapes other than `%20`, including an ARN that needs `%2F` inside a path segment.

REST calls support a method and path with an optional query. REST services returning JSON can also take a JSON body. Operations requiring extra headers, XML request bodies, raw file data, downloads or streams are unsupported.

## Local validation

With [provider-workflows](https://github.com/dekopon-agents/provider-workflows) checked out alongside this repository, run the following commands. The tests use scripted responses and make no AWS calls.

```sh
../provider-workflows/build.sh
DEKOPON_PROVIDER_COMPONENT="$PWD/aws-provider.wasm" cargo test --locked
```

To add a service, update `src/services.rs` and `tests/botocore-1.45.9.json`. Use the latest service model and the commercial partition's `aws-global` signing scope from `endpoints.json`. Review the output shapes and operation descriptions in the pinned wheel before updating `tests/operations.py`. AWS can put a signed URL in a field named `Location` and mark an ordinary paging token sensitive.

To verify the checked-in operation catalog with a local copy of the wheel, run

```sh
python3 tests/operations.py botocore-1.45.9-py3-none-any.whl | cmp - src/catalog.rs
```

Licensed under Apache-2.0 or MIT, at your option.
