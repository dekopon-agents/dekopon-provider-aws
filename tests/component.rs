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
    assert!(stdout.contains("jq '") && stdout.contains("member and item"));
    assert!(stdout.contains("Extra headers, XML request bodies and raw file bytes"));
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
        ("rds", REGION, "List", vec!["bad"]),
        ("dynamodb", REGION, "List", vec!["[]"]),
        ("dynamodb", REGION, "List", vec!["{}", "{}"]),
        ("backup", REGION, "POST", vec!["/", "{"]),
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
    let out = native.call("aws.call", &proposal(&["backup", "GET", "/"]).0.to_string());
    assert_eq!(native.requests().len(), 1);
    assert_ne!(out.status, 0);
    assert_eq!(out.stderr, "denied: no HTTP script\n");
    assert!(out.stdout.is_empty());
}

#[test]
fn native_output_limit_applies_to_complete_json_after_conversion() {
    let input = proposal(&["backup", "GET", "/"]).0.to_string();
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
    let input = proposal(&["backup", "GET", "/"]).0.to_string();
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
