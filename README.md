# AWS for Dekopon

A [Dekopon](https://github.com/dekopon-agents/dekopon) agent can use `aws` to call one AWS operation
and get its answer as JSON. The broker signs the request with a short-lived role session.
No static AWS key is stored, and the agent sees only the login's name.

For example, ask the agent to list failed AWS Backup copy jobs.

```sh
aws backup GET '/copy-jobs/?state=FAILED' --region eu-central-1 --secret drn:secret:example/reader
```

An empty list looks like `{"CopyJobs":[]}`. Use AWS's commercial regions. `aws --help` lists the services.

## Install

1. **[Install by digest](https://dekopon-agents.github.io/providers/ship/#install).** In `providers.yaml`,
   use `ghcr.io/dekopon-agents/provider-aws` with the manifest digest from the
   [AWS release](https://github.com/dekopon-agents/dekopon-provider-aws/releases/latest).
   Include your other providers in that set. In `broker.yaml`, replace `providers` with `providerSet`
   and merge the AWS grant under `capabilities`.

   ```yaml
   secretMapPath: secret-map.yaml
   providerSet:
     lockPath: cache/providers.lock.yaml
     storePath: cache/store
   capabilities:
     aws:
       constraints:
         timeoutMs: 30000
         http:
           allowedHosts: [backup.eu-central-1.amazonaws.com]
           allowedMethods: [GET]
           maxRequests: 1
           maxRequestBytes: 65536
           maxResponseBytes: 4194304
       capabilities:
         aws.call: {}
   ```

2. **In AWS, let the broker assume a role.** Publish the broker's OpenID Connect discovery document
   and public key, then register the issuer in IAM. Limit `sts:AssumeRoleWithWebIdentity` to that issuer,
   the STS endpoint as audience and one person (`drn:principal:NAME`) as subject. The agent is never
   the subject. Grant the role only `backup:ListCopyJobs` for this example.

   Under `secrets` in `secret-map.yaml` (mode `0600`), adapt
   [Dekopon's S3 login](https://github.com/dekopon-agents/dekopon/blob/main/docs/authorization.md#short-lived-logins)
   to your issuer, signing key and role. Rename `drn:secret:example/reports` to
   `drn:secret:example/reader` throughout. Set its `destinations` to
   `[backup.eu-central-1.amazonaws.com]` and its `bindings` to

   ```yaml
   - id: backup-jobs
     capabilities: [aws.call]
     sink: awsSigV4
     operation: backup.list-copy-jobs
     allowedHosts: [backup.eu-central-1.amazonaws.com]
     allowedMethods: [GET]
     allowedPaths: [{match: exact, path: /copy-jobs/}]
     allowQuery: true
   ```

3. **Permit it.** Set `credentials.aws` for the agent to `[drn:secret:example/reader]`. Give the person
   a Cedar permit for `aws.call` and one for `secret.use` on that login. Pin `context.via` and
   `context.agent` in both. From the configuration directory, run as the broker user

   ```sh
   dekopon-brokerd check broker.yaml --provider-set providers.yaml --store cache
   ```

   Restart the broker and ask the agent to list failed copy jobs.

## What it leaves open

- **The grant and role control reads and writes.** An agent can write or delete without confirmation.
  Dekopon never retries automatically. If a write loses its reply, check the resource before trying again.
- **The plugin refuses operations whose answer can hold a password, a key or a signed link,** even when the
  role allows them. It can't see a secret that somebody put in a log line, a table row or a function's
  result, so keep the role away from those.
- AWS charges for calls to some services.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you choose.

Report a security hole
[privately, in the main repository](https://github.com/dekopon-agents/dekopon/security/advisories/new).
