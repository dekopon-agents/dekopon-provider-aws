use std::path::PathBuf;

use dekopon_aws_provider::Aws;
use dekopon_provider_sdk::provider::{self, Header, Request, Response};
use dekopon_provider_sdk::{CommandRunOutcome, SecretUseProposal};
use dekopon_provider_sdk_testkit::{ComponentOutput, Harness, HttpScript, Native, conformance};
use serde_json::{Value, json};

const LOGIN: &str = "drn:secret:example/reader";
const REGION: &str = "eu-central-1";

fn component() -> PathBuf {
    std::env::var_os("DEKOPON_PROVIDER_COMPONENT")
        .expect("build and set DEKOPON_PROVIDER_COMPONENT")
        .into()
}

fn command(args: &[&str]) -> CommandRunOutcome {
    provider::command::<Aws>(
        &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        false,
    )
}

fn proposal(args: &[&str]) -> (Value, SecretUseProposal) {
    let args = [args, &["--region", REGION, "--secret", LOGIN]].concat();
    let outcome = command(&args);
    let CommandRunOutcome::Proposed {
        capability,
        input,
        secret_use: Some(login),
        ..
    } = outcome
    else {
        panic!("{outcome:?}")
    };
    assert_eq!(capability.to_string(), "aws.call");
    (input, login)
}

fn reply(status: u16, body: &str) -> Response {
    Response {
        status,
        headers: vec![],
        body: body.into(),
    }
}

fn exchange(args: &[&str], host: &str, request: Request, response: Response) -> ComponentOutput {
    let output = Harness::<Aws>::get(component())
        .http_sequence(host, [(request, response)])
        .call("aws.call", proposal(args).0)
        .unwrap();
    assert_eq!(output.http_calls.len(), 1);
    output
}

fn success(out: ComponentOutput) -> Value {
    assert_eq!(out.status, 0, "{}", out.stderr);
    assert_eq!(out.stderr, "");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn form(body: &str) -> Request {
    Request::new("POST", "/")
        .unwrap()
        .with_header(Header::text("content-type", "application/x-www-form-urlencoded").unwrap())
        .with_body(body)
}

fn target(version: &str, name: &str, body: &str) -> Request {
    Request::new("POST", "/")
        .unwrap()
        .with_header(
            Header::text("content-type", format!("application/x-amz-json-{version}")).unwrap(),
        )
        .with_header(Header::text("x-amz-target", name).unwrap())
        .with_body(body)
}

#[test]
fn component_exposes_one_command_with_examples_and_services() {
    conformance::<Aws>(component()).unwrap();
    assert_eq!(provider::manifest::<Aws>().unwrap().capabilities.len(), 1);
    let CommandRunOutcome::Rendered {
        stdout, status: 0, ..
    } = command(&["--help"])
    else {
        panic!("no help")
    };
    println!("{stdout}");
    assert!(stdout.contains("credentials, signing material or secret values"));
    for read in [
        "wafv2 ListWebACLs",
        "sns ListTopics",
        "config ListDiscoveredResources",
    ] {
        assert!(stdout.contains(read), "{read}");
    }
    assert!(stdout.contains("Only %20"));
    assert!(stdout.contains("jq '") && stdout.contains("member and item"));
    assert!(stdout.contains("Extra headers, XML request bodies and raw file bytes"));
    for service in ["sagemaker", "service-quotas"] {
        assert!(
            stdout.lines().any(|line| {
                let mut words = line.split_whitespace();
                words.next() == Some("JSON") && words.any(|name| name == service)
            }),
            "{service}"
        );
    }
    let metadata: Value = serde_json::from_str(include_str!("botocore-1.45.9.json")).unwrap();
    for name in metadata.as_object().unwrap().keys() {
        assert!(
            stdout
                .split_whitespace()
                .any(|s| s.trim_end_matches('*') == name),
            "{name}"
        );
    }
    for example in [
        "rds DescribeDBClusters DBClusterIdentifier=example",
        r#"dynamodb DescribeTable '{"TableName":"example"}'"#,
        "backup GET '/copy-jobs/?state=FAILED'",
    ] {
        assert!(stdout.contains(&format!("aws {example} --region {REGION} --secret {LOGIN}")));
    }
}

#[test]
fn signing_scope_follows_the_service_address() {
    for (args, signing, region) in [
        (["cloudwatch", "ListMetrics", "{}"], "monitoring", REGION),
        (
            ["sagemaker", "ListMlflowTrackingServers", "{}"],
            "sagemaker",
            REGION,
        ),
        (["sagemaker", "ListDomains", "{}"], "sagemaker", REGION),
        (
            [
                "service-quotas",
                "ListServiceQuotas",
                r#"{"ServiceCode":"bedrock"}"#,
            ],
            "servicequotas",
            REGION,
        ),
        (
            ["route53", "GET", "/2013-04-01/hostedzone"],
            "route53",
            "us-east-1",
        ),
    ] {
        assert_eq!(
            proposal(&args).1,
            SecretUseProposal::AwsSigV4 {
                secret: LOGIN.parse().unwrap(),
                service: signing.into(),
                region: region.into(),
            }
        );
    }
    let out = exchange(
        &["iam", "ListRoles"],
        "iam.amazonaws.com",
        form("Action=ListRoles&Version=2010-05-08"),
        reply(
            200,
            "<Roles><member><RoleName>example</RoleName></member></Roles>",
        ),
    );
    assert_eq!(
        success(out),
        json!({"Roles":{"member":[{"RoleName":"example"}]}})
    );
}

#[test]
fn json_target_preserves_the_object() {
    let body = r#"{"TableName":"example"}"#;
    let out = exchange(
        &["dynamodb", "DescribeTable", body],
        "dynamodb.eu-central-1.amazonaws.com",
        target("1.0", "DynamoDB_20120810.DescribeTable", body),
        reply(200, r#"{"Table":{"ItemCount":2}}"#),
    );
    assert_eq!(success(out), json!({"Table":{"ItemCount":2}}));
}

#[test]
fn sagemaker_lists_tracking_server_status_and_domains() {
    for (operation, result) in [
        (
            "ListMlflowTrackingServers",
            json!({"TrackingServerSummaries":[{"TrackingServerStatus":"MaintenanceInProgress"}]}),
        ),
        ("ListDomains", json!({"Domains":[{"DomainId":"d-example"}]})),
    ] {
        let out = exchange(
            &["sagemaker", operation, "{}"],
            "api.sagemaker.eu-central-1.amazonaws.com",
            target("1.1", &format!("SageMaker.{operation}"), "{}"),
            reply(200, &result.to_string()),
        );
        assert_eq!(success(out), result);
    }
}

#[test]
fn service_quotas_keeps_the_service_and_page_token() {
    let page = |body: &str, result: Value| {
        let out = exchange(
            &["service-quotas", "ListServiceQuotas", body],
            "servicequotas.eu-central-1.amazonaws.com",
            target("1.1", "ServiceQuotasV20190624.ListServiceQuotas", body),
            reply(200, &result.to_string()),
        );
        let answer = success(out);
        assert_eq!(answer, result);
        answer
    };
    let first = page(
        r#"{"ServiceCode":"bedrock"}"#,
        json!({"NextToken":"page+2/="}),
    );
    let second = page(
        &json!({"ServiceCode":"bedrock","NextToken":first["NextToken"]}).to_string(),
        json!({"Quotas":[{"QuotaName":"Example requests per minute","Value":42.0}]}),
    );
    assert_eq!(second["Quotas"][0]["Value"], 42.0);
}

#[test]
fn explicit_second_page_sends_the_returned_token_over_json_instead_of_cbor() {
    let page = |args: &str, result: &str| {
        success(exchange(
            &["codebuild", "ListProjects", args],
            "codebuild.eu-central-1.amazonaws.com",
            target("1.1", "CodeBuild_20161006.ListProjects", args),
            reply(200, result),
        ))
    };
    let first = page("{}", r#"{"nextToken":"page+2="}"#);
    assert_eq!(first, json!({"nextToken":"page+2="}));
    let second = page(
        &json!({"nextToken":first["nextToken"]}).to_string(),
        r#"{"projects":["example"]}"#,
    );
    assert_eq!(second, json!({"projects":["example"]}));
}

#[test]
fn form_preserves_one_cluster_and_groups_repeated_clusters() {
    let cluster = "<DBCluster><Port>0042</Port></DBCluster>";
    let one = json!({"Port":"0042"});
    for (count, expected) in [(1, one.clone()), (2, json!([one, one]))] {
        let xml = format!(
            r#"<DescribeDBClustersResponse xmlns="urn:example"><DescribeDBClustersResult><DBClusters>{}</DBClusters></DescribeDBClustersResult></DescribeDBClustersResponse>"#,
            cluster.repeat(count)
        );
        let out = exchange(
            &["rds", "DescribeDBClusters", "DBClusterIdentifier=example"],
            "rds.eu-central-1.amazonaws.com",
            form("Action=DescribeDBClusters&Version=2014-10-31&DBClusterIdentifier=example"),
            reply(200, &xml),
        );
        assert_eq!(
            success(out),
            json!({"DescribeDBClustersResponse":{"DescribeDBClustersResult":{"DBClusters":{"DBCluster":expected}}}})
        );
    }
}

#[test]
fn ec2_escapes_dotted_fields_and_keeps_a_single_item_in_a_list() {
    let out = exchange(
        &[
            "ec2",
            "DescribeInstances",
            "Filter.1.Name=tag:Name",
            "Filter.1.Value.1=a & b=+",
        ],
        "ec2.eu-central-1.amazonaws.com",
        form(
            "Action=DescribeInstances&Version=2016-11-15&Filter.1.Name=tag%3AName&Filter.1.Value.1=a+%26+b%3D%2B",
        ),
        reply(
            200,
            "<reservationSet><item><name>a &amp; b=+</name></item></reservationSet>",
        ),
    );
    assert_eq!(
        success(out),
        json!({"reservationSet":{"item":[{"name":"a & b=+"}]}})
    );
}

#[test]
fn rest_keeps_path_query_and_optional_json() {
    let path = "/copy-jobs/?state=FAILED";
    let out = exchange(
        &["backup", "GET", path],
        "backup.eu-central-1.amazonaws.com",
        Request::new("GET", path).unwrap(),
        reply(200, r#"{"CopyJobs":[]}"#),
    );
    assert_eq!(success(out), json!({"CopyJobs":[]}));
    let body = r#"{"BackupVaultName":"example"}"#;
    let out = exchange(
        &["backup", "PUT", "/backup-vaults/example", body],
        "backup.eu-central-1.amazonaws.com",
        Request::new("PUT", "/backup-vaults/example")
            .unwrap()
            .with_header(Header::text("content-type", "application/json").unwrap())
            .with_body(body),
        reply(204, ""),
    );
    assert_eq!(success(out), Value::Null);
}

#[test]
fn rest_xml_uses_path_style_and_a_slash_before_a_query() {
    for (path, wire) in [
        ("/example?location", "/example?location"),
        ("?prefix=ex", "/?prefix=ex"),
    ] {
        let out = exchange(
            &["s3", "GET", path],
            "s3.eu-central-1.amazonaws.com",
            Request::new("GET", wire).unwrap(),
            reply(200, "<LocationConstraint>eu-central-1</LocationConstraint>"),
        );
        assert_eq!(success(out), json!({"LocationConstraint":REGION}));
    }
}

#[test]
fn function_errors_override_http_success() {
    let path = "/2015-03-31/functions/example/invocations";
    let mut response = reply(
        200,
        r#"{"errorType":"BadInput","errorMessage":"bad state"}"#,
    );
    response
        .headers
        .push(Header::text("X-Amz-Function-Error", "Unhandled").unwrap());
    response
        .headers
        .push(Header::text("x-amzn-requestid", "example").unwrap());
    let out = exchange(
        &["lambda", "POST", path],
        "lambda.eu-central-1.amazonaws.com",
        Request::new("POST", path).unwrap(),
        response,
    );
    assert_ne!(out.status, 0);
    assert!(out.stdout.is_empty());
    assert_eq!(
        out.stderr,
        "AWS HTTP 200 BadInput: bad state (request example)\n"
    );
}

#[test]
fn aws_failures_keep_body_and_header_details_or_status() {
    let mut json = reply(
        400,
        r#"{"__type":"example#InvalidParameter","message":"bad state"}"#,
    );
    json.headers
        .push(Header::text("X-Amzn-RequestId", "first").unwrap());
    for (response, expected) in [
        (
            json,
            "AWS HTTP 400 InvalidParameter: bad state (request first)\n",
        ),
        (
            reply(
                403,
                "<ErrorResponse><Error><Code>Denied</Code><Message>No access</Message></Error><RequestId>second</RequestId></ErrorResponse>",
            ),
            "AWS HTTP 403 Denied: No access (request second)\n",
        ),
        (
            reply(
                400,
                "<Response><Errors><Error><Code>BadInput</Code></Error></Errors><RequestID>third</RequestID></Response>",
            ),
            "AWS HTTP 400 BadInput (request third)\n",
        ),
        (
            reply(200, "<Error><Message>Copy failed</Message></Error>"),
            "AWS HTTP 200: Copy failed\n",
        ),
        (reply(503, ""), "AWS HTTP 503\n"),
    ] {
        let out = exchange(
            &["backup", "GET", "/copy-jobs/"],
            "backup.eu-central-1.amazonaws.com",
            Request::new("GET", "/copy-jobs/").unwrap(),
            response,
        );
        assert_ne!(out.status, 0);
        assert!(out.stdout.is_empty());
        assert_eq!(out.stderr, expected);
    }
}

#[test]
fn missing_login_and_unknown_service_refuse_before_a_proposal() {
    let refused = |args: &[&str]| {
        let CommandRunOutcome::Failed { error } = command(args) else {
            panic!("expected usage failure")
        };
        assert_eq!(error.code, "usage");
        error.message
    };
    assert_eq!(
        refused(&["rds", "DescribeDBClusters", "--region", REGION]),
        "Add --secret <DRN>. Run aws --help to see your logins."
    );
    assert_eq!(
        refused(&["rdss", "DescribeDBClusters", "--secret", LOGIN]),
        "Unknown AWS service. Try rds, ecs, efs or run aws --help."
    );
    assert_eq!(
        refused(&["rds", "DescribeDBClusters", "--secret", LOGIN]),
        "Add --region <REGION> for this service."
    );
}

#[test]
fn native_rejects_bad_inputs_before_http_even_for_direct_invocation() {
    let native = Native::<Aws>::new();
    for (service, region, operation, parameters) in [
        ("other.invalid", REGION, "GET", vec!["/"]),
        ("backup", "other.invalid/", "GET", vec!["/"]),
        ("backup", "user@other.invalid?", "GET", vec!["/"]),
        ("backup", REGION, "GET", vec!["//other.invalid"]),
        ("backup", REGION, "GET", vec!["https://other.invalid/"]),
        ("backup", REGION, "GET", vec!["/\\other.invalid"]),
        ("rds", REGION, "DescribeDBClusters", vec!["bad"]),
        ("dynamodb", REGION, "DescribeTable", vec!["[]"]),
        ("dynamodb", REGION, "DescribeTable", vec!["{}", "{}"]),
        ("backup", REGION, "PUT", vec!["/backup-vaults/example", "{"]),
        ("s3", REGION, "PUT", vec!["/example", "<x/>"]),
    ] {
        let input = json!({"service":service,"region":region,"operation":operation,"parameters":parameters});
        let out = native.call("aws.call", &input.to_string());
        assert_eq!(out.status, 2, "{input}: {}", out.stderr);
        assert!(out.stdout.is_empty());
        assert!(native.requests().is_empty());
    }
}

#[test]
fn native_broker_refusal_is_preserved_without_retry() {
    let native = Native::<Aws>::new();
    let out = native.call(
        "aws.call",
        &proposal(&["backup", "GET", "/copy-jobs/"]).0.to_string(),
    );
    assert_eq!(native.requests().len(), 1);
    assert_ne!(out.status, 0);
    assert_eq!(out.stderr, "denied: no HTTP script\n");
    assert!(out.stdout.is_empty());
}

#[test]
fn native_output_limit_applies_to_complete_json_after_conversion() {
    let input = proposal(&["backup", "GET", "/copy-jobs/"]).0.to_string();
    let call = |body: &str| {
        Native::<Aws>::new()
            .http(HttpScript::new(
                "backup.eu-central-1.amazonaws.com",
                "GET",
                reply(200, body),
            ))
            .call("aws.call", &input)
    };
    let exact = format!("\"{}\"", "a".repeat(1024 * 1024 - 2));
    let out = call(&exact);
    assert_eq!(out.status, 0, "{}", out.stderr);
    assert_eq!(out.stdout, exact.as_bytes());
    for oversized in [
        format!("[{exact}]"),
        format!("<Text>{}</Text>", "\"".repeat(524288)),
    ] {
        let out = call(&oversized);
        assert_ne!(out.status, 0);
        assert!(out.stdout.is_empty());
        assert_eq!(
            out.stderr,
            "AWS JSON exceeds 1 MiB. Request a smaller page with MaxResults, MaxRecords, MaxItems or Limit, then pass NextToken, Marker or ExclusiveStartKey.\n"
        );
    }
}

#[test]
fn native_malformed_replies_do_not_leak_partial_results() {
    let input = proposal(&["backup", "GET", "/copy-jobs/"]).0.to_string();
    for body in [
        r#"{"first":true,"second":"#,
        "<Response><item>first</item>",
        &format!("{}{}", "<x>".repeat(129), "</x>".repeat(129)),
    ] {
        let out = Native::<Aws>::new()
            .http(HttpScript::new(
                "backup.eu-central-1.amazonaws.com",
                "GET",
                reply(200, body),
            ))
            .call("aws.call", &input);
        assert_ne!(out.status, 0);
        assert!(!out.stderr.is_empty());
        assert!(out.stdout.is_empty());
    }
}

fn direct(args: &[&str]) -> Value {
    json!({"service":args[0],"region":REGION,"operation":args[1],"parameters":args[2..]})
}

#[test]
fn credential_replies_never_reach_http() {
    check_credential_refusals(&[
        &["ecr", "GetAuthorizationToken", "{}"],
        &["sts", "AssumeRole", "RoleSessionName=example"],
        &["iam", "CreateAccessKey", "UserName=example"],
        &[
            "secretsmanager",
            "GetSecretValue",
            r#"{"SecretId":"example"}"#,
        ],
        &["apigateway", "GET", "/apikeys/example?includeValue=true"],
    ]);
}

fn check_credential_refusals(cases: &[&[&str]]) {
    let mut counts = Vec::new();
    let mut reasons = Vec::new();
    for args in cases {
        for input in [proposal(args).0, direct(args)] {
            let native = Native::<Aws>::new();
            let out = native.call("aws.call", &input.to_string());
            counts.push(native.requests().len());
            assert!(out.stdout.is_empty());
            assert_ne!(out.status, 0);
            assert!(!out.stderr.contains("example"));
            reasons.push(out.stderr);
        }
    }
    assert_eq!(counts, vec![0; cases.len() * 2]);
    assert_eq!(reasons, vec![CREDENTIALS; cases.len() * 2]);
}

#[test]
fn sagemaker_presigned_urls_never_reach_http() {
    check_credential_refusals(&[
        &[
            "sagemaker",
            "CreateHubContentPresignedUrls",
            r#"{"HubName":"example","HubContentType":"Model","HubContentName":"example"}"#,
        ],
        &[
            "sagemaker",
            "CreatePartnerAppPresignedUrl",
            r#"{"Arn":"arn:aws:sagemaker:eu-central-1:123456789012:partner-app/app-EXAMPLE12345"}"#,
        ],
        &[
            "sagemaker",
            "CreatePresignedDomainUrl",
            r#"{"DomainId":"d-example","UserProfileName":"example"}"#,
        ],
        &[
            "sagemaker",
            "CreatePresignedMlflowAppUrl",
            r#"{"Arn":"arn:aws:sagemaker:eu-central-1:123456789012:mlflow-app/example"}"#,
        ],
        &[
            "sagemaker",
            "CreatePresignedMlflowTrackingServerUrl",
            r#"{"TrackingServerName":"example"}"#,
        ],
        &[
            "sagemaker",
            "CreatePresignedNotebookInstanceUrl",
            r#"{"NotebookInstanceName":"example"}"#,
        ],
    ]);
}

#[test]
fn sagemaker_tokens_templates_and_job_settings_stay_private() {
    check_credential_refusals(&[
        &[
            "sagemaker",
            "StartSession",
            r#"{"ResourceIdentifier":"arn:aws:sagemaker:eu-central-1:123456789012:space/d-example/example"}"#,
        ],
        &[
            "sagemaker",
            "ListPipelineExecutionSteps",
            r#"{"PipelineExecutionArn":"arn:aws:sagemaker:eu-central-1:123456789012:pipeline/example/execution/example"}"#,
        ],
        &[
            "sagemaker",
            "RenderUiTemplate",
            r#"{"UiTemplate":{"Content":"example"},"Task":{"Input":"{}"},"RoleArn":"arn:aws:iam::123456789012:role/example"}"#,
        ],
        &[
            "sagemaker",
            "DescribeTrainingJob",
            r#"{"TrainingJobName":"example"}"#,
        ],
        &["sagemaker", "Search", r#"{"Resource":"TrainingJob"}"#],
    ]);
}

#[test]
fn sagemaker_hub_and_benchmark_environments_stay_private() {
    check_credential_refusals(&[
        &[
            "sagemaker",
            "DescribeHubContent",
            r#"{"HubName":"example","HubContentType":"Model","HubContentName":"example"}"#,
        ],
        &[
            "sagemaker",
            "ListInferenceRecommendationsJobSteps",
            r#"{"JobName":"example"}"#,
        ],
    ]);
}

#[test]
fn sagemaker_external_links_stay_private() {
    check_credential_refusals(&[
        &[
            "sagemaker",
            "GetCandidate",
            r#"{"LeaderboardArn":"arn:aws:sagemaker:eu-central-1:123456789012:leaderboard/example","CandidateId":"example"}"#,
        ],
        &["sagemaker", "DescribeAction", r#"{"ActionName":"example"}"#],
        &[
            "sagemaker",
            "DescribeArtifact",
            r#"{"ArtifactArn":"arn:aws:sagemaker:eu-central-1:123456789012:artifact/example"}"#,
        ],
        &[
            "sagemaker",
            "DescribeContext",
            r#"{"ContextName":"example"}"#,
        ],
        &["sagemaker", "DescribeTrial", r#"{"TrialName":"example"}"#],
        &["sagemaker", "DescribeDomain", r#"{"DomainId":"d-example"}"#],
        &["sagemaker", "ListActions", "{}"],
        &["sagemaker", "ListArtifacts", "{}"],
        &["sagemaker", "ListContexts", "{}"],
        &[
            "sagemaker",
            "QueryLineage",
            r#"{"StartArns":["arn:aws:sagemaker:eu-central-1:123456789012:artifact/example"],"IncludeSource":true}"#,
        ],
    ]);
}

#[test]
fn cloudfront_origin_headers_stay_private() {
    check_credential_refusals(&[
        &["cloudfront", "GET", "/2020-05-31/distribution"],
        &["cloudfront", "GET", "/2020-05-31/distribution/example"],
        &[
            "cloudfront",
            "GET",
            "/2020-05-31/distribution/example/config",
        ],
        &[
            "cloudfront",
            "GET",
            "/2020-05-31/distributionsByWebACLId/example",
        ],
        &["cloudfront", "POST", "/2020-05-31/distribution?WithTags"],
        &[
            "cloudfront",
            "PUT",
            "/2020-05-31/distribution/example/config",
        ],
    ]);
}

#[test]
fn physical_ids_can_be_wait_condition_links() {
    check_credential_refusals(&[
        &["cloudformation", "ListStackResources", "StackName=example"],
        &[
            "cloudformation",
            "DescribeStackResource",
            "StackName=example",
            "LogicalResourceId=example",
        ],
        &[
            "cloudformation",
            "DescribeStackResources",
            "StackName=example",
        ],
        &["cloudformation", "DescribeStackEvents", "StackName=example"],
        &["cloudformation", "DescribeEvents", "StackName=example"],
        &[
            "cloudformation",
            "DescribeChangeSet",
            "ChangeSetName=example",
        ],
        &[
            "cloudformation",
            "DescribeStackResourceDrifts",
            "StackName=example",
        ],
        &[
            "cloudformation",
            "DetectStackResourceDrift",
            "StackName=example",
            "LogicalResourceId=example",
        ],
        &[
            "cloudformation",
            "ListStackInstanceResourceDrifts",
            "StackSetName=example",
        ],
        &[
            "cloudformation",
            "ListStackRefactorActions",
            "StackRefactorId=example",
        ],
    ]);
}

#[test]
fn integrated_aws_results_require_known_safe_outputs() {
    let task = json!({
        "Type":"Task",
        "Resource":"arn:aws:states:::aws-sdk:secretsmanager:getSecretValue",
        "Parameters":{"SecretId":"example"},
        "End":true
    });
    let machine = json!({"StartAt":"first","States":{
        "first":{"Type":"Pass","Next":"read"},
        "read":task
    }});
    let safe = json!({"definition":machine.to_string(),"stateName":"first"}).to_string();
    let native = Native::<Aws>::new();
    let out = native.call(
        "aws.call",
        &direct(&["stepfunctions", "TestState", &safe]).to_string(),
    );
    assert_eq!(native.requests().len(), 1);
    assert_eq!(out.stderr, "denied: no HTTP script\n");
    check_credential_refusals(&[
        &[
            "stepfunctions",
            "TestState",
            &json!({"definition":task.to_string(),"roleArn":"example","revealSecrets":false})
                .to_string(),
        ],
        &[
            "stepfunctions",
            "TestState",
            &json!({"definition":machine.to_string(),"stateName":"read","roleArn":"example"})
                .to_string(),
        ],
        &[
            "stepfunctions",
            "TestState",
            r#"{"definition":"{\"Type\":\"Task\",\"Resource\":\"example\"}"}"#,
        ],
        &[
            "stepfunctions",
            "StartSyncExecution",
            r#"{"stateMachineArn":"example"}"#,
        ],
        &[
            "stepfunctions",
            "DescribeExecution",
            r#"{"executionArn":"example"}"#,
        ],
        &[
            "stepfunctions",
            "GetExecutionHistory",
            r#"{"executionArn":"example"}"#,
        ],
        &[
            "ssm",
            "DescribeAutomationStepExecutions",
            r#"{"AutomationExecutionId":"example"}"#,
        ],
        &[
            "apigatewayv2",
            "POST",
            "/restapis/example/resources/example/methods/GET",
            "{}",
        ],
    ]);
}

#[test]
fn sensitive_waf_sns_and_config_reads_never_reach_http() {
    check_credential_refusals(&[
        &["wafv2", "GetSampledRequests", "{}"],
        &["wafv2", "GetRuleGroup", "{}"],
        &["wafv2", "GetWebACL", "{}"],
        &["wafv2", "GetWebACLForResource", "{}"],
        &[
            "sns",
            "GetSubscriptionAttributes",
            "SubscriptionArn=example",
        ],
        &["config", "BatchGetAggregateResourceConfig", "{}"],
        &["config", "BatchGetResourceConfig", "{}"],
        &["config", "GetAggregateResourceConfig", "{}"],
        &["config", "GetResourceConfigHistory", "{}"],
        &["config", "SelectAggregateResourceConfig", "{}"],
        &["config", "SelectResourceConfig", "{}"],
    ]);
}

#[test]
fn endpoint_attributes_can_contain_device_tokens() {
    check_credential_refusals(&[
        &["sns", "GetEndpointAttributes", "EndpointArn=example"],
        &[
            "sns",
            "ListEndpointsByPlatformApplication",
            "PlatformApplicationArn=example",
        ],
    ]);
}

#[test]
fn parallel_approval_ids_are_tokens() {
    check_credential_refusals(&[&[
        "codepipeline",
        "ListActionExecutions",
        r#"{"pipelineName":"example"}"#,
    ]]);
}

#[test]
fn log_query_results_may_be_unmasked() {
    check_credential_refusals(&[
        &[
            "logs",
            "StartQuery",
            r#"{"logGroupName":"example","startTime":1,"endTime":2,"queryString":"fields unmask(@message)"}"#,
        ],
        &[
            "logs",
            "StartQuery",
            r#"{"queryString":"fields \u0075nmask(@message)"}"#,
        ],
        &["logs", "GetQueryResults", r#"{"queryId":"example"}"#],
        &[
            "logs",
            "GetQueryResults",
            r#"{"queryId":"example","nextToken":"page"}"#,
        ],
    ]);
}

#[test]
fn sts_context_assertions_stay_private() {
    check_credential_refusals(&[&[
        "sts",
        "IssueWorkloadIdentityContext",
        "TargetRoleArn=example",
    ]]);
}

const CREDENTIALS: &str =
    "AWS can return credentials, signing material or secret values. Request metadata instead.\n";

fn refused_before_http(args: &[&str]) -> String {
    let native = Native::<Aws>::new();
    let out = native.call("aws.call", &direct(args).to_string());
    assert!(native.requests().is_empty(), "{args:?}");
    assert_eq!(out.status, 2, "{args:?}: {}", out.stderr);
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty() && !out.stderr.contains("example"));
    out.stderr
}

#[test]
fn nested_credentials_signatures_and_bearer_links_are_refused() {
    for args in [
        &["sts", "AssumeRoleWithWebIdentity"][..],
        &["sts", "GetScopedCredentials"],
        &["sts", "GetWebIdentityToken"],
        &["iam", "CreateVirtualMFADevice"],
        &["iam", "ResetServiceSpecificCredential"],
        &["secretsmanager", "BatchGetSecretValue", "{}"],
        &["secretsmanager", "GetRandomPassword", "{}"],
        &["ec2", "CreateKeyPair"],
        &["ec2", "DescribeVpnConnections"],
        &["ec2", "GetVpnConnectionDeviceSampleConfiguration"],
        &["redshift", "GetClusterCredentialsWithIAM"],
        &["redshift", "GetIdentityCenterAuthToken"],
        &["acm", "ExportCertificate", "{}"],
        &["acm", "GetAcmeExternalAccountBindingCredentials", "{}"],
        &["kms", "Decrypt", "{}"],
        &["kms", "GenerateDataKeyPair", "{}"],
        &["kms", "DeriveSharedSecret", "{}"],
        &["kms", "Sign", "{}"],
        &["kms", "GenerateMac", "{}"],
        &["codepipeline", "PollForJobs", "{}"],
        &["codepipeline", "PollForThirdPartyJobs", "{}"],
        &["codebuild", "CreateWebhook", "{}"],
        &["cognito-idp", "InitiateAuth", "{}"],
        &["cognito-idp", "DescribeIdentityProvider", "{}"],
        &["ecs", "ExecuteCommand", "{}"],
        &["ssm", "StartSession", "{}"],
        &["ssm", "CreateActivation", "{}"],
        &["stepfunctions", "GetActivityTask", "{}"],
        &["wafv2", "ListAPIKeys", "{}"],
        &["glue", "GetJobUpgradeAnalysis", "{}"],
        &["ecr", "GetDownloadUrlForLayer", "{}"],
        &["apigatewayv2", "GET", "/apikeys/example?includeValue=true"],
        &["apigateway", "GET", "/apikeys?limit=1&includeValues=true"],
        &["apigateway", "POST", "/apikeys", "{}"],
        &["apigateway", "PATCH", "/apikeys/example", "{}"],
        &["apigateway", "GET", "/usageplans/example/keys"],
        &["apigatewayv2", "GET", "/usageplans/example/keys/example"],
        &[
            "apigateway",
            "GET",
            "/usageplans/example/usage?startDate=2025-01-01&endDate=2025-01-02",
        ],
        &[
            "apigatewayv2",
            "PATCH",
            "/usageplans/example/keys/example/usage",
        ],
        &["s3", "GET", "/example?session"],
        &["s3", "GET", "/example?session="],
        &["lambda", "GET", "/2015-03-31/functions/example"],
        &[
            "lambda",
            "GET",
            "/2018-10-31/layers?Arn=example&find=LayerVersion",
        ],
        &["athena", "GET", "/sessions/example/endpoint"],
        &[
            "efs",
            "POST",
            "/2015-02-01/file-systems/example/mount-sessions",
        ],
        &["sesv2", "GET", "/v2/email/export-jobs/example"],
    ] {
        assert_eq!(refused_before_http(args), CREDENTIALS, "{args:?}");
    }
}

#[test]
fn only_unambiguous_flags_can_exclude_secrets() {
    for args in [
        ["glue", "GetConnections", "{}"],
        ["glue", "GetConnection", r#"{"HidePassword":false}"#],
        ["ssm", "GetParameters", r#"{"WithDecryp\u0074ion":true}"#],
        ["ssm", "GetParameterHistory", r#"{"WithDecryption":true}"#],
        ["ssm", "GetParametersByPath", r#"{"WithDecryption":true}"#],
        ["stepfunctions", "TestState", r#"{"revealSecrets":true}"#],
        ["logs", "FilterLogEvents", r#"{"unmask":true}"#],
        [
            "cognito-idp",
            "CreateUserPoolClient",
            r#"{"GenerateSecret":true}"#,
        ],
    ] {
        assert_eq!(refused_before_http(&args), CREDENTIALS);
    }
    for body in [
        "{}",
        r#"{"definition":null}"#,
        r#"{"definition":{}}"#,
        r#"{"definition":""}"#,
        r#"{"definition":"{}"}"#,
        r#"{"definition":"{\"Type\":\"Task\",\"Type\":\"Pass\"}"}"#,
        r#"{"definition":"{\"Type\":\"Pass\"}{}"}"#,
        r#"{"definition":"{\"Type\":\"Parallel\"}"}"#,
        r#"{"definition":"{\"Type\":\"Map\"}"}"#,
        r#"{"definition":"{\"Type\":\"Pass\"}","stateName":"example"}"#,
        r#"{"definition":"{\"States\":{\"x\":{\"Type\":\"Task\"},\"x\":{\"Type\":\"Pass\"}}}","stateName":"x"}"#,
        r#"{"definition":"{\"Type\":\"Pass\"}","revealSecrets":true}"#,
    ] {
        refused_before_http(&["stepfunctions", "TestState", body]);
    }
    for body in [
        r#"{"WithDecryption":true,"WithDecryption":false}"#,
        r#"{"WithDecryption":false,"WithDecryp\u0074ion":true}"#,
        r#"{"WithDecryption":"false"}"#,
        r#"{"WithDecryption":null}"#,
        r#"{"WithDecryption":1}"#,
        r#"{"WithDecryption":{"WithDecryption":false}}"#,
        r#"{"withDecryption":true}"#,
        r#"{"WithDecryption":false,"WithDecryption\u0000":true}"#,
        r#"{"WithDecryption":"#,
        "null",
        "[]",
        "",
    ] {
        refused_before_http(&["ssm", "GetParameter", body]);
    }
}

#[test]
fn json_writes_have_one_target() {
    for args in [
        &[
            "dynamodb",
            "PutItem",
            r#"{"TableName":"example","Table\u004eame":"other"}"#,
        ][..],
        &[
            "backup",
            "PUT",
            "/backup-vaults/example",
            r#"{"BackupVaultName":"example","BackupVaultName":"other"}"#,
        ],
    ] {
        assert!(refused_before_http(args).contains("use each AWS field once"));
    }
}

#[test]
fn rest_query_maps_accept_individual_fields() {
    for (method, path) in [
        ("POST", "/restapis?mode=import&basepath=ignore"),
        ("PUT", "/restapis/example?mode=merge&ignore=documentation"),
        (
            "GET",
            "/restapis/example/stages/example/exports/oas30?extensions=integrations",
        ),
        (
            "GET",
            "/restapis/example/stages/example/sdks/swift?classPrefix=Example",
        ),
    ] {
        let out = exchange(
            &["apigateway", method, path],
            "apigateway.eu-central-1.amazonaws.com",
            Request::new(method, path).unwrap(),
            reply(200, "{}"),
        );
        assert_eq!(success(out), json!({}));
    }
    for path in [
        "/restapis?mode=import&mode=other",
        "/restapis?mode=import&%6dode=other",
        "/restapis?mode=import&basepath=ignore&basepath=split",
        "/restapis?basepath=ignore",
    ] {
        refused_before_http(&["apigateway", "POST", path]);
    }
}

#[test]
fn alternate_dispatch_and_unresolved_operations_stop_locally() {
    for args in [
        &["ecr", "getauthorizationtoken", "{}"][..],
        &["ecr", "DescribeRepositories.GetAuthorizationToken", "{}"],
        &["ecr", "DescribeRepositories\r\nx-amz-target: example", "{}"],
        &["sts", "AssumeRole "],
        &["sts", "GetCallerIdentity", "action=AssumeRole"],
        &["iam", "ListRoles", "Action=CreateAccessKey"],
        &["iam", "ListRoles", "Version=example"],
        &["iam", "ListRoles", "%41ction=CreateAccessKey"],
        &["iam", "ListRoles", "Marker=example", "marker=example"],
        &["iam", "ListRoles&Action=CreateAccessKey"],
        &["secretsmanager", "GetSecretValue\0", "{}"],
        &[
            "apigateway",
            "GET",
            "/apikeys/example",
            r#"{"includeValue":true}"#,
        ],
        &[
            "apigateway",
            "GET",
            "/apikeys/example?includeValue=false&includeValue=true",
        ],
        &["apigateway", "GET", "/apikeys/example?IncludeValue=true"],
        &["apigateway", "GET", "/apikeys/example?include%56alue=true"],
        &["apigateway", "GET", "/apikeys/example?includeValue=%74rue"],
        &["apigateway", "GET", "/apikeys/example?includeValue="],
        &["apigateway", "GET", "/apikeys?includeValues"],
        &["apigatewayv2", "GET", "/apikeys?includeValues=1"],
        &[
            "apigatewayv2",
            "GET",
            "/%61pikeys/example?includeValue=true",
        ],
        &[
            "apigateway",
            "GET",
            "/restapis/../apikeys?includeValues=true",
        ],
        &[
            "apigateway",
            "GET",
            "/restapis/%2e%2e/apikeys?includeValues=true",
        ],
        &["apigateway", "GET", "/apikeys//example?includeValue=true"],
        &["s3", "GET", "?session"],
        &["s3", "GET", "/example/?session"],
        &["s3", "GET", "/example?location&session"],
        &["s3", "GET", "/example?%73ession"],
        &["s3", "GET", "/example?prefix=x;session"],
        &[
            "lambda",
            "GET",
            "/2018-10-31/layers?find=LayerVersion&find=other",
        ],
        &["backup", "GET", "/"],
        &["backup", "POST", "/copy-jobs/"],
        &["sts", "UnknownOperation"],
        &["dynamodb", "UnknownOperation", "{}"],
    ] {
        refused_before_http(args);
    }
    assert_eq!(
        refused_before_http(&["s3", "GET", "/example/file"]),
        "AWS streams and file reads are unsupported. Request metadata instead.\n"
    );
}

#[test]
fn metadata_and_non_decrypting_calls_still_reach_the_broker() {
    for args in [
        &["iam", "ListAccessKeys"][..],
        &["iam", "GetCredentialReport"],
        &["sts", "GetCallerIdentity"],
        &["ec2", "DescribeKeyPairs"],
        &[
            "secretsmanager",
            "DescribeSecret",
            r#"{"SecretId":"example"}"#,
        ],
        &["secretsmanager", "ListSecrets", "{}"],
        &["kms", "GetPublicKey", "{}"],
        &["kms", "GenerateDataKeyWithoutPlaintext", "{}"],
        &["glue", "GetConnections", r#"{"HidePassword":true}"#],
        &[
            "ssm",
            "GetParameter",
            r#"{"Name":"example","WithDecryption":false}"#,
        ],
        &["ssm", "GetParametersByPath", r#"{"Path":"/example"}"#],
        &["cloudformation", "ListStacks"],
        &[
            "cloudfront",
            "GET",
            "/2020-05-31/distributionsByCachePolicyId/example",
        ],
        &["wafv2", "ListWebACLs", r#"{"Scope":"REGIONAL"}"#],
        &["sns", "ListTopics"],
        &[
            "config",
            "ListDiscoveredResources",
            r#"{"resourceType":"AWS::EC2::Instance"}"#,
        ],
        &["codepipeline", "ListPipelines", "{}"],
        &[
            "logs",
            "FilterLogEvents",
            r#"{"logGroupName":"example","unmask":false}"#,
        ],
        &[
            "stepfunctions",
            "ListExecutions",
            r#"{"stateMachineArn":"example"}"#,
        ],
        &[
            "stepfunctions",
            "TestState",
            r#"{"definition":"{\"Type\":\"Pass\",\"End\":true}","revealSecrets":false}"#,
        ],
        &[
            "cognito-idp",
            "CreateUserPoolClient",
            r#"{"GenerateSecret":true,"PublishSecretsInAWSSecretsManager":true}"#,
        ],
        &["apigateway", "GET", "/apikeys/example"],
        &[
            "apigatewayv2",
            "GET",
            "/apikeys?includeValues=false&limit=2",
        ],
        &["apigateway", "DELETE", "/apikeys/example"],
        &[
            "s3",
            "GET",
            "/example?list-type=2&continuation-token=page%2B2%3D",
        ],
        &["s3", "GET", "/example/two%20words/file?tagging"],
        &["lambda", "GET", "/2018-10-31/layers?Marker=example"],
    ] {
        let native = Native::<Aws>::new();
        let out = native.call("aws.call", &proposal(args).0.to_string());
        assert_eq!(native.requests().len(), 1, "{args:?}: {}", out.stderr);
        assert_eq!(out.stderr, "denied: no HTTP script\n");
    }
}

#[test]
fn repository_and_api_key_metadata_keep_their_wire_requests() {
    let out = exchange(
        &["ecr", "DescribeRepositories", "{}"],
        "api.ecr.eu-central-1.amazonaws.com",
        target(
            "1.1",
            "AmazonEC2ContainerRegistry_V20150921.DescribeRepositories",
            "{}",
        ),
        reply(200, r#"{"repositories":[]}"#),
    );
    assert_eq!(success(out), json!({"repositories":[]}));
    let path = "/apikeys/example?includeValue=false";
    let out = exchange(
        &["apigateway", "GET", path],
        "apigateway.eu-central-1.amazonaws.com",
        Request::new("GET", path).unwrap(),
        reply(200, r#"{"name":"example"}"#),
    );
    assert_eq!(success(out), json!({"name":"example"}));
}
