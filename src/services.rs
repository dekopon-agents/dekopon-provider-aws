use super::Error;

#[derive(PartialEq)]
enum Address {
    Regional(&'static str),
    Global(&'static str, &'static str),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Format {
    Form(&'static str),
    Json(&'static str, &'static str),
    RestJson,
    RestXml,
}

use Address::*;
use Format::*;

pub(crate) struct Service {
    name: &'static str,
    address: Address,
    pub signing: &'static str,
    pub format: Format,
}

const fn service(
    name: &'static str,
    address: Address,
    signing: &'static str,
    format: Format,
) -> Service {
    Service {
        name,
        address,
        signing,
        format,
    }
}

#[rustfmt::skip]
const SERVICES: &[Service] = &[
    service("acm", Regional("acm"), "acm", Json("1.1", "CertificateManager")),
    service("apigateway", Regional("apigateway"), "apigateway", RestJson),
    service("apigatewayv2", Regional("apigateway"), "apigateway", RestJson),
    service("athena", Regional("athena"), "athena", RestJson),
    service("autoscaling", Regional("autoscaling"), "autoscaling", Form("2011-01-01")),
    service("backup", Regional("backup"), "backup", RestJson),
    service("batch", Regional("batch"), "batch", RestJson),
    service("bedrock", Regional("bedrock"), "bedrock", RestJson),
    service("bedrock-runtime", Regional("bedrock-runtime"), "bedrock", RestJson),
    service("budgets", Global("budgets", "us-east-1"), "budgets", Json("1.1", "AWSBudgetServiceGateway")),
    service("ce", Global("ce.us-east-1", "us-east-1"), "ce", Json("1.1", "AWSInsightsIndexService")),
    service("cloudformation", Regional("cloudformation"), "cloudformation", Form("2010-05-15")),
    service("cloudfront", Global("cloudfront", "us-east-1"), "cloudfront", RestXml),
    service("cloudtrail", Regional("cloudtrail"), "cloudtrail", Json("1.1", "com.amazonaws.cloudtrail.v20131101.CloudTrail_20131101")),
    service("cloudwatch", Regional("monitoring"), "monitoring", Json("1.0", "GraniteServiceVersion20100801")),
    service("codebuild", Regional("codebuild"), "codebuild", Json("1.1", "CodeBuild_20161006")),
    service("codepipeline", Regional("codepipeline"), "codepipeline", Json("1.1", "CodePipeline_20150709")),
    service("cognito-idp", Regional("cognito-idp"), "cognito-idp", Json("1.1", "AWSCognitoIdentityProviderService")),
    service("config", Regional("config"), "config", Json("1.1", "StarlingDoveService")),
    service("datasync", Regional("datasync"), "datasync", Json("1.1", "FmrsService")),
    service("docdb", Regional("rds"), "rds", Form("2014-10-31")),
    service("dynamodb", Regional("dynamodb"), "dynamodb", Json("1.0", "DynamoDB_20120810")),
    service("dynamodbstreams", Regional("streams.dynamodb"), "dynamodb", Json("1.0", "DynamoDBStreams_20120810")),
    service("ec2", Regional("ec2"), "ec2", Form("2016-11-15")),
    service("ecr", Regional("api.ecr"), "ecr", Json("1.1", "AmazonEC2ContainerRegistry_V20150921")),
    service("ecs", Regional("ecs"), "ecs", Json("1.1", "AmazonEC2ContainerServiceV20141113")),
    service("efs", Regional("elasticfilesystem"), "elasticfilesystem", RestJson),
    service("eks", Regional("eks"), "eks", RestJson),
    service("elasticache", Regional("elasticache"), "elasticache", Form("2015-02-02")),
    service("elb", Regional("elasticloadbalancing"), "elasticloadbalancing", Form("2012-06-01")),
    service("elbv2", Regional("elasticloadbalancing"), "elasticloadbalancing", Form("2015-12-01")),
    service("emr", Regional("elasticmapreduce"), "elasticmapreduce", Json("1.1", "ElasticMapReduce")),
    service("events", Regional("events"), "events", Json("1.1", "AWSEvents")),
    service("firehose", Regional("firehose"), "firehose", Json("1.1", "Firehose_20150804")),
    service("glue", Regional("glue"), "glue", Json("1.1", "AWSGlue")),
    service("guardduty", Regional("guardduty"), "guardduty", RestJson),
    service("health", Global("global.health", "us-east-1"), "health", Json("1.1", "AWSHealth_20160804")),
    service("iam", Global("iam", "us-east-1"), "iam", Form("2010-05-08")),
    service("inspector2", Regional("inspector2"), "inspector2", RestJson),
    service("kinesis", Regional("kinesis"), "kinesis", Json("1.1", "Kinesis_20131202")),
    service("kms", Regional("kms"), "kms", Json("1.1", "TrentService")),
    service("lambda", Regional("lambda"), "lambda", RestJson),
    service("logs", Regional("logs"), "logs", Json("1.1", "Logs_20140328")),
    service("organizations", Global("organizations.us-east-1", "us-east-1"), "organizations", Json("1.1", "AWSOrganizationsV20161128")),
    service("pi", Regional("pi"), "pi", Json("1.1", "PerformanceInsightsv20180227")),
    service("rds", Regional("rds"), "rds", Form("2014-10-31")),
    service("rds-data", Regional("rds-data"), "rds-data", RestJson),
    service("redshift", Regional("redshift"), "redshift", Form("2012-12-01")),
    service("redshift-data", Regional("redshift-data"), "redshift-data", Json("1.1", "RedshiftData")),
    service("resourcegroupstaggingapi", Regional("tagging"), "tagging", Json("1.1", "ResourceGroupsTaggingAPI_20170126")),
    service("route53", Global("route53", "us-east-1"), "route53", RestXml),
    service("route53resolver", Regional("route53resolver"), "route53resolver", Json("1.1", "Route53Resolver")),
    service("s3", Regional("s3"), "s3", RestXml),
    service("sagemaker", Regional("api.sagemaker"), "sagemaker", Json("1.1", "SageMaker")),
    service("scheduler", Regional("scheduler"), "scheduler", RestJson),
    service("secretsmanager", Regional("secretsmanager"), "secretsmanager", Json("1.1", "secretsmanager")),
    service("securityhub", Regional("securityhub"), "securityhub", RestJson),
    service("service-quotas", Regional("servicequotas"), "servicequotas", Json("1.1", "ServiceQuotasV20190624")),
    service("ses", Regional("email"), "ses", Form("2010-12-01")),
    service("sesv2", Regional("email"), "ses", RestJson),
    service("sns", Regional("sns"), "sns", Form("2010-03-31")),
    service("sqs", Regional("sqs"), "sqs", Json("1.0", "AmazonSQS")),
    service("ssm", Regional("ssm"), "ssm", Json("1.1", "AmazonSSM")),
    service("sso-admin", Regional("sso"), "sso", Json("1.1", "SWBExternalService")),
    service("stepfunctions", Regional("states"), "states", Json("1.0", "AWSStepFunctions")),
    service("sts", Regional("sts"), "sts", Form("2011-06-15")),
    service("support", Global("support.us-east-1", "us-east-1"), "support", Json("1.1", "AWSSupport_20130415")),
    service("wafv2", Regional("wafv2"), "wafv2", Json("1.1", "AWSWAF_20190729")),
    service("xray", Regional("xray"), "xray", RestJson),
];

impl Service {
    pub fn find(name: &str) -> Result<&'static Self, Error> {
        SERVICES.iter().find(|s| s.name == name).ok_or_else(|| {
            let mut names: Vec<_> = SERVICES.iter().map(|s| s.name).collect();
            names.sort_by_cached_key(|candidate| strsim::levenshtein(name, candidate));
            Error::UnknownService(names.into_iter().take(3).collect::<Vec<_>>().join(", "))
        })
    }

    pub fn shares_endpoint(&self, name: &str) -> bool {
        SERVICES
            .iter()
            .any(|other| other.name == name && other.address == self.address)
    }

    pub fn region<'a>(&self, region: Option<&'a str>) -> Result<&'a str, Error> {
        match self.address {
            Global(_, region) => Ok(region),
            Regional(_) => {
                let region = region.ok_or(Error::MissingRegion)?;
                if region.is_empty()
                    || !region
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                {
                    return Err(Error::InvalidRegion);
                }
                Ok(region)
            }
        }
    }

    pub fn origin(&self, region: Option<&str>) -> Result<String, Error> {
        let host = match self.address {
            Global(prefix, _) => prefix.to_owned(),
            Regional(prefix) => format!("{prefix}.{}", self.region(region)?),
        };
        Ok(format!("https://{host}.amazonaws.com"))
    }
}

pub fn help() -> String {
    let [mut form, mut json, mut rest, mut xml] = [vec![], vec![], vec![], vec![]];
    for service in SERVICES {
        let names = match service.format {
            Form(_) => &mut form,
            Json(_, _) => &mut json,
            RestJson => &mut rest,
            RestXml => &mut xml,
        };
        names.push(match service.address {
            Regional(_) => service.name.to_owned(),
            Global(_, _) => format!("{}*", service.name),
        });
    }
    format!(
        "Form   {}\nJSON   {}\nREST   {}\nREST (XML replies)   {}",
        form.join(" "),
        json.join(" "),
        rest.join(" "),
        xml.join(" ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn every_service_matches_botocore() {
        let metadata: Value =
            serde_json::from_str(include_str!("../tests/botocore-1.45.9.json")).unwrap();
        assert_eq!(metadata.as_object().unwrap().len(), SERVICES.len());
        for (name, model) in metadata.as_object().unwrap() {
            let service = Service::find(name).unwrap();
            let prefix = model["endpointPrefix"].as_str().unwrap();
            assert_eq!(
                service.signing,
                model["signingName"].as_str().unwrap_or(prefix),
                "{name}"
            );
            let global = &model["aws-global"];
            if global.is_null() {
                assert_eq!(
                    service.origin(Some("eu-central-1")).unwrap(),
                    format!("https://{prefix}.eu-central-1.amazonaws.com"),
                    "{name}"
                );
            } else {
                assert_eq!(
                    service.origin(None).unwrap(),
                    format!("https://{}", global["hostname"].as_str().unwrap()),
                    "{name}"
                );
                assert_eq!(
                    service.region(Some("eu-central-1")).unwrap(),
                    global["credentialScope"]["region"],
                    "{name}"
                );
            }
            let protocol = model["protocol"].as_str().unwrap();
            match service.format {
                Form(version) => {
                    assert!(matches!(protocol, "query" | "ec2"), "{name}");
                    assert_eq!(version, model["apiVersion"], "{name}");
                }
                RestJson => assert_eq!(protocol, "rest-json", "{name}"),
                RestXml => assert_eq!(protocol, "rest-xml", "{name}"),
                Json(version, target) => {
                    assert!(
                        model["protocols"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|p| p == "json"),
                        "{name}"
                    );
                    assert_eq!(version, model["jsonVersion"], "{name}");
                    assert_eq!(target, model["targetPrefix"], "{name}");
                }
            }
        }
    }
}
