mod operation;
mod reply;
mod services;

use std::collections::BTreeSet;
use std::io::Write;

use dekopon_provider_sdk::provider::{
    Capability, Code, Failure, Header, Http, HttpBuildError, HttpError, Proposal, Provider,
    Request, Stdout, Usage, method,
};
use dekopon_provider_sdk::{EffectKind, RiskLevel, SecretDrn, SecretUseProposal};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use services::{Format, Service};

pub struct Aws;

#[derive(clap::Parser)]
#[command(
    name = "aws",
    about = Aws::DESCRIPTION,
    after_help = help(),
    override_usage = "aws <SERVICE> <OPERATION_OR_METHOD> [ARG]... [--region <REGION>] --secret <DRN>"
)]
pub struct Args {
    #[command(flatten)]
    call: Call,
    /// Required login. See the logins listed by aws --help.
    #[arg(long, value_name = "DRN")]
    secret: Option<SecretDrn>,
}

#[derive(clap::Args, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Call {
    /// Service from the list below.
    service: String,
    /// AWS operation name or REST method.
    #[arg(value_name = "OPERATION_OR_METHOD")]
    operation: String,
    /// Form fields, a JSON object or a REST path and optional body.
    #[arg(value_name = "ARG")]
    parameters: Vec<String>,
    /// Required for regional services. Global services (*) use their own signing region.
    #[arg(long)]
    region: Option<String>,
}

fn help() -> String {
    format!(
        r#"One request per command. Operations can change resources and incur AWS charges.
The grant and role control reads and writes. Before HTTP, aws refuses operations
that can return credentials, signing material or secret values. Unknown operations
and ambiguous requests also fail. Request metadata or omit decryption instead.
Form takes Key=value arguments with AWS dotted names for lists.
JSON takes one object (use {{}} for no parameters).
REST takes METHOD /path?query and an optional JSON body. Use /bucket/key for S3.
Extra headers, XML request bodies and raw file bytes are unsupported.
Use commercial regions. No streams, downloads or redirects. Only %20 can be
escaped in a path. Use the bucket's own region for S3.

aws rds DescribeDBClusters DBClusterIdentifier=example --region eu-central-1 --secret drn:secret:example/reader
aws dynamodb DescribeTable '{{"TableName":"example"}}' --region eu-central-1 --secret drn:secret:example/reader
aws backup GET '/copy-jobs/?state=FAILED' --region eu-central-1 --secret drn:secret:example/reader

Output is JSON (1 MiB maximum). Request the next page yourself with AWS's token.
XML text stays text. Repeated siblings, member and item are lists. Other single
elements keep their shape. To read one or many clusters, pipe the result to
jq '.DescribeDBClustersResponse.DescribeDBClustersResult.DBClusters.DBCluster | if type == "array" then .[] else . end'

{}"#,
        services::help()
    )
}

impl Provider for Aws {
    const ID: &'static str = "aws";
    const COMMAND_WORDS: &'static [&'static str] = &["aws"];
    const DESCRIPTION: &'static str = "Call one AWS operation with a broker-signed request.";
    type Args = Args;
    type Capabilities = (Call,);

    fn propose(args: Args, _: bool) -> Result<Proposal<Self>, Usage> {
        let secret = args
            .secret
            .ok_or_else(|| Usage::new("Add --secret <DRN>. Run aws --help to see your logins."))?;
        let usage = |error: Error| Usage::new(error.to_string());
        let service = Service::find(&args.call.service).map_err(usage)?;
        let region = service
            .region(args.call.region.as_deref())
            .map_err(usage)?
            .to_owned();
        Ok(
            Proposal::to::<Call>(args.call).with_secret_use(SecretUseProposal::AwsSigV4 {
                secret,
                service: service.signing.to_owned(),
                region,
            }),
        )
    }
}

impl Capability for Call {
    type Provider = Aws;
    const NAME: &'static str = "call";
    const DESCRIPTION: &'static str = Aws::DESCRIPTION;
    const EFFECT: EffectKind = EffectKind::ExternalWrite;
    const RISK: RiskLevel = RiskLevel::High;
    type Input = Self;
    type Needs = Http;
    type Error = Error;

    fn run(input: Self, http: Http, out: &mut Stdout) -> Result<(), Error> {
        let answer = reply::json(http.send(input.request()?)?)?;
        out.write_all(&answer)?;
        Ok(())
    }
}

impl Call {
    fn request(self) -> Result<Request, Error> {
        let service = Service::find(&self.service)?;
        let origin = service.origin(self.region.as_deref())?;
        let op = self.operation;
        let args = self.parameters;
        match service.format {
            Format::Form(version) => {
                operation::named(&self.service, &op, None)?;
                let mut keys = BTreeSet::from(["action".to_owned(), "version".to_owned()]);
                let mut form = form_urlencoded::Serializer::new(String::new());
                form.append_pair("Action", &op)
                    .append_pair("Version", version);
                for field in &args {
                    let (key, value) = field.split_once('=').ok_or(Error::Field)?;
                    if key.is_empty()
                        || !key
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                        || !keys.insert(key.to_ascii_lowercase())
                    {
                        return Err(Error::Field);
                    }
                    form.append_pair(key, value);
                }
                Ok(Request::new(method::POST, format!("{origin}/"))?
                    .with_header(Header::text(
                        "content-type",
                        "application/x-www-form-urlencoded",
                    )?)
                    .with_body(form.finish()))
            }
            Format::Json(version, target) => {
                let [body] = args.as_slice() else {
                    return Err(Error::Object);
                };
                let body = serde_json::from_str::<&RawValue>(body)
                    .map_err(Error::InputJson)?
                    .get();
                if !body.starts_with('{') {
                    return Err(Error::Object);
                }
                operation::named(&self.service, &op, Some(body))?;
                Ok(Request::new(method::POST, format!("{origin}/"))?
                    .with_header(Header::text(
                        "content-type",
                        format!("application/x-amz-json-{version}"),
                    )?)
                    .with_header(Header::text("x-amz-target", format!("{target}.{op}"))?)
                    .with_body(body))
            }
            Format::RestJson | Format::RestXml => {
                let (path, body) = args.split_first().ok_or(Error::Path)?;
                if !path.starts_with(['/', '?'])
                    || path.starts_with("//")
                    || path.contains(['\\', '#'])
                    || path.chars().any(char::is_control)
                {
                    return Err(Error::Path);
                }
                let path = format!("/{}", path.strip_prefix('/').unwrap_or(path));
                operation::rest(service, &op, &path, body)?;
                let req = Request::new(op, format!("{origin}{path}"))?;
                match body {
                    [] => Ok(req),
                    [json] if service.format == Format::RestJson => {
                        let body =
                            serde_json::from_str::<&RawValue>(json).map_err(Error::InputJson)?;
                        Ok(req
                            .with_header(Header::text("content-type", "application/json")?)
                            .with_body(body.get()))
                    }
                    _ => Err(Error::RestBody),
                }
            }
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Unknown AWS service. Try {0} or run aws --help.")]
    UnknownService(String),
    #[error("Add --region <REGION> for this service.")]
    MissingRegion,
    #[error("Use lowercase letters, digits and hyphens in --region.")]
    InvalidRegion,
    #[error(
        "AWS can return credentials, signing material or secret values. Request metadata instead."
    )]
    Credentials,
    #[error(
        "Cannot determine the AWS operation or credential exposure. Check the AWS operation, route and flags. Run aws --help for formats."
    )]
    Unresolved,
    #[error("AWS streams and file reads are unsupported. Request metadata instead.")]
    Stream,
    #[error(
        "Use distinct Key=value fields with AWS dotted names. The command supplies Action and Version."
    )]
    Field,
    #[error("Pass one JSON object. Use {{}} for no parameters.")]
    Object,
    #[error("Invalid JSON argument: {0}")]
    InputJson(serde_json::Error),
    #[error(
        "Use a REST path starting with / and an optional query. Omit the host, dot segments and fragment. Only %20 escapes are supported in the path."
    )]
    Path,
    #[error("Pass at most one JSON body. REST services with XML replies accept only a path.")]
    RestBody,
    #[error(transparent)]
    Request(#[from] HttpBuildError),
    #[error(transparent)]
    Broker(#[from] HttpError),
    #[error("AWS HTTP {status}{details}")]
    Aws { status: u16, details: String },
    #[error("Invalid AWS JSON reply: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Invalid AWS XML reply: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("Invalid UTF-8 in AWS reply: {0}")]
    Encoding(#[from] std::str::Utf8Error),
    #[error("AWS XML reply exceeds 128 levels of nesting.")]
    Depth,
    #[error(
        "AWS JSON exceeds 1 MiB. Request a smaller page with MaxResults, MaxRecords, MaxItems or Limit, then pass NextToken, Marker or ExclusiveStartKey."
    )]
    TooLarge,
    #[error("Cannot write AWS reply: {0}")]
    Output(#[from] std::io::Error),
}

impl Failure for Error {
    fn code(&self) -> Code {
        match self {
            Self::UnknownService(_)
            | Self::MissingRegion
            | Self::InvalidRegion
            | Self::Credentials
            | Self::Unresolved
            | Self::Stream
            | Self::Field
            | Self::Object
            | Self::InputJson(_)
            | Self::Path
            | Self::RestBody
            | Self::Request(_) => Code::USAGE,
            Self::Broker(err) => Code::new(err.code.as_str()),
            Self::Aws {
                status: 429 | 500..=599,
                ..
            } => Code::new("aws-transient"),
            Self::Aws { .. } => Code::new("aws-error"),
            Self::Json(_) | Self::Xml(_) | Self::Encoding(_) | Self::Depth => {
                Code::new("invalid-reply")
            }
            Self::TooLarge => Code::new("answer-too-large"),
            Self::Output(_) => Code::new("output-failed"),
        }
    }
}

mod export {
    dekopon_provider_sdk::export!(super::Aws);
}
