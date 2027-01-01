"""Generate the guest's operation catalog from the pinned botocore wheel."""

import gzip
import hashlib
import json
from pathlib import Path
import sys
import zipfile

WHEEL_SHA256 = "dba4c1df6fc3ee5e4f718332628146c87f1897877ddfcb733a9de0670ece6973"

# Reviewed output shapes and members, including values carried by maps, links and opaque blobs.
# Sensitivity also covers personal data and pagination, and misses bearer credentials.
# PendingModifiedValues reports a pending password change, not the database password.
SECRET = {
    "acm": "ExportCertificateResponse.PrivateKey GetAcmeExternalAccountBindingCredentialsResponse.MacKey",
    # Usage.items is indexed by API key value.
    "apigateway": "ApiKey.value UsagePlanKey.value Usage.items TestInvokeMethodResponse.body",
    "athena": """CreatePresignedNotebookUrlResponse.AuthToken GetSessionEndpointResponse.AuthToken
        GetResourceDashboardResponse.Url""",
    "bedrock": "TrustedAccessProgramProviderHandoff.applicationToken",
    # A WaitConditionHandle's physical ID is a presigned signaling URL.
    "cloudformation": "PhysicalResourceId",
    "cloudfront": "OriginCustomHeader.HeaderValue",
    "codebuild": "Webhook.secret SSMSession.tokenValue",
    # Parallel pipelines use the external execution ID as the approval token.
    "codepipeline": """AWSSessionCredentials.secretAccessKey WebhookAuthConfiguration.SecretToken
        ActionExecution.token RuleExecution.token ActionExecutionResult.externalExecutionId""",
    "cognito-idp": """AuthenticationResultType.AccessToken ClientAuthenticationResultType.AccessToken
        GetDerivedTokenResponse.IssuedToken ClientSecretDescriptorType.ClientSecretValue
        UserPoolClientType.ClientSecret IdentityProviderType.ProviderDetails
        AssociateSoftwareTokenResponse.SecretCode VerifySoftwareTokenResponse.Session
        SignUpResponse.Session ConfirmSignUpResponse.Session UserImportJobType.PreSignedUrl""",
    # Recorded settings can also appear in query results, with no assurance of masking.
    "config": "BaseConfigurationItem.configuration ConfigurationItem.configuration Results",
    "datasync": "FsxProtocolSmb.Password",
    "ec2": """KeyPair.KeyMaterial GetPasswordDataResult.PasswordData S3Storage.UploadPolicySignature
        TunnelOption.PreSharedKey VpnConnection.CustomerGatewayConfiguration
        GetVpnConnectionDeviceSampleConfigurationResult.VpnConnectionDeviceSampleConfiguration
        OidcOptions.ClientSecret VerifiedAccessInstanceUserTrustProviderClientConfiguration.ClientSecret
        IpamExternalResourceVerificationToken.TokenValue DiskImageDescription.ImportManifestUrl
        SnapshotDetail.Url SnapshotTaskDetail.Url""",
    "ecr": "AuthorizationData.authorizationToken GetDownloadUrlForLayerResponse.downloadUrl",
    "ecs": "Session.tokenValue",
    "efs": "MountSessionEndpoint.MountToken",
    "eks": "ConnectorConfigResponse.activationCode License.token",
    "elbv2": """AuthenticateOidcActionConfig.ClientSecret GetTrustStoreCaCertificatesBundleOutput.Location
        GetTrustStoreRevocationContentOutput.Location""",
    "emr": """KerberosAttributes.KdcAdminPassword UsernamePassword.Password
        GetOnClusterAppUIPresignedURLOutput.PresignedURL GetPersistentAppUIPresignedURLOutput.PresignedURL
        GetSessionEndpointOutput.AuthToken""",
    "events": "ConnectionHeaderParameter.Value ConnectionQueryStringParameter.Value ConnectionBodyParameter.Value",
    "firehose": "SplunkDestinationDescription.HECToken",
    "glue": """Connection.ConnectionProperties SourceControlDetails.AuthToken SessionEndpoint.AuthToken
        GetDashboardUrlResponse.Url GetJobUpgradeAnalysisResponse.autoUpgradeEvaluationSummary
        GetSystemLogsForJobRunResponse.SystemLogsUrl GetSystemLogsForSessionResponse.SystemLogsUrl""",
    "iam": """AccessKey.SecretAccessKey ServiceSpecificCredential.ServicePassword
        ServiceSpecificCredential.ServiceCredentialSecret VirtualMFADevice.Base32StringSeed VirtualMFADevice.QRCodePNG""",
    "inspector2": """GetCisScanReportResponse.url CreateCodeSecurityIntegrationResponse.authorizationUrl
        GetCodeSecurityIntegrationResponse.authorizationUrl""",
    "kms": """CreateGrantResponse.GrantToken DecapsulateResponse.SharedSecret DeriveSharedSecretResponse.SharedSecret
        EncapsulateResponse.SharedSecret DecryptResponse.Plaintext GenerateDataKeyResponse.Plaintext
        GenerateDataKeyPairResponse.PrivateKeyPlaintext GenerateRandomResponse.Plaintext
        GenerateMacResponse.Mac SignResponse.Signature GetParametersForImportResponse.ImportToken""",
    "lambda": """FunctionCodeLocation.Location LayerVersionContentOutput.Location
        CallbackDetails.CallbackId CallbackStartedDetails.CallbackId""",
    # A query ID alone cannot establish whether the query unmasks protected data.
    "logs": "GetQueryResultsResponse.results",
    "redshift": """ClusterCredentials.DbPassword ClusterExtendedCredentials.DbPassword
        GetIdentityCenterAuthTokenResponse.Token""",
    "s3": "SessionCredentials.SecretAccessKey",
    # Worker templates can render signed S3 links, and job definitions can embed plaintext container settings.
    "sagemaker": """AuthorizedUrl.Url CreatePartnerAppPresignedUrlResponse.Url
        CreatePresignedDomainUrlResponse.AuthorizedUrl CreatePresignedMlflowAppUrlResponse.AuthorizedUrl
        CreatePresignedMlflowTrackingServerUrlResponse.AuthorizedUrl CreatePresignedNotebookInstanceUrlOutput.AuthorizedUrl
        StartSessionResponse.TokenValue CallbackStepMetadata.CallbackToken DescribeEdgePackagingJobResponse.ModelSignature
        RenderUiTemplateResponse.RenderedContent UiTemplateInfo.Url
        EnvironmentMap TrainingEnvironmentMap TransformEnvironmentMap ProcessingEnvironmentMap MonitoringEnvironmentMap
        CustomImageContainerEnvironmentVariables HyperParameterTrainingJobEnvironmentMap OptimizationJobEnvironmentVariables
        EnvironmentParameterRanges EnvironmentParameter.Value HyperParameters TrialComponentParameters
        HubContentDocument ModelCardContent
        DescribeJobResponse.JobConfigDocument PipelineDefinition Parameter.Value
        NotebookInstanceLifecycleConfigContent StudioLifecycleConfigContent
        CfnStackParameter.Value ProvisioningParameter.Value GitConfig.RepositoryUrl CodeRepositoryNameOrUrl
        LeaderboardEvaluationResult.SourceUrl LeaderboardEvaluationResult.References
        SourceUri VertexSource.SourceUri MetadataProperties.Repository
        RStudioServerProDomainSettings.RStudioConnectUrl RStudioServerProDomainSettings.RStudioPackageManagerUrl
        OidcConfigForResponse.AuthenticationRequestExtraParams PartnerAppArguments""",
    "secretsmanager": """SecretValueEntry.SecretString SecretValueEntry.SecretBinary
        GetSecretValueResponse.SecretString GetSecretValueResponse.SecretBinary GetRandomPasswordResponse.RandomPassword""",
    "securityhub": """AwsEc2VpnConnectionOptionsTunnelOptionsDetails.PreSharedKey
        AwsOpenSearchServiceDomainMasterUserOptionsDetails.MasterUserPassword
        CreateConnectorV2Response.AuthUrl JiraCloudDetail.AuthUrl""",
    "sesv2": "CreateDnsSetupUrlResponse.SetupUrl ExportDestination.S3Url FailureInfo.FailedRecordsS3Url",
    # Endpoint attributes can include device tokens, and subscription URLs can include passwords.
    "sns": """Endpoint.Attributes GetEndpointAttributesResponse.Attributes
        GetSubscriptionAttributesResponse.Attributes""",
    "ssm": """CreateActivationResult.ActivationCode Credentials.SecretAccessKey
        StartSessionResponse.TokenValue ResumeSessionResponse.TokenValue Parameter.Value ParameterHistory.Value
        GetDeployablePatchSnapshotForInstanceResult.SnapshotDownloadUrl AttachmentContent.Url
        AutomationExecution.TargetLocationsURL AutomationExecutionMetadata.TargetLocationsURL StepExecution.Outputs""",
    # AWS integrations can return a credential directly as task or execution output.
    "stepfunctions": """GetActivityTaskOutput.taskToken TestStateOutput.inspectionData TestStateOutput.output
        StartSyncExecutionOutput.output DescribeExecutionOutput.output TaskSucceededEventDetails.output""",
    "sts": """Credentials.SecretAccessKey GetWebIdentityTokenResponse.WebIdentityToken
        GetCertificateResponse.Certificate ProvidedContext.ContextAssertion""",
    "support": "DownloadUrl.url UploadUrl.url",
    # A header secret can appear in both a sampled request and the rule that matches it.
    "wafv2": """CreateAPIKeyResponse.APIKey APIKeySummary.APIKey GenerateMobileSdkReleaseUrlResponse.Url
        HTTPRequest.Headers ByteMatchStatement.SearchString""",
}

# The operation contract qualifies the shared shape, or describes output it omits.
RULES = {
    "apigateway": {
        "GetApiKey": 'QueryFlag("includeValue")',
        "GetApiKeys": 'QueryFlag("includeValues")',
    },
    "codepipeline": {"PollForThirdPartyJobs": "Secret"},
    "cognito-idp": {
        "CreateUserPoolClient": "ClientSecret",
        # ClientSecretValue is returned only at creation.
        "ListUserPoolClientSecrets": "Safe",
    },
    "glue": {name: 'Require("HidePassword")' for name in ("GetConnection", "GetConnections")},
    "logs": {
        **{name: 'Forbid("unmask")' for name in ("GetLogEvents", "FilterLogEvents", "GetLogRecord")},
        "StartQuery": "Secret",
    },
    "ssm": {name: 'Forbid("WithDecryption")' for name in (
        "GetParameter", "GetParameterHistory", "GetParameters", "GetParametersByPath"
    )},
    "stepfunctions": {"TestState": "TestState"},
    "wafv2": {"GetDecryptedAPIKey": "Secret"},
}


# These share the same method and URI with operations on the ordinary S3 endpoint.
# Copy needs a source header, directory listing uses s3express-control, and
# the deprecated aliases have identical wire requests to their replacements.
UNREACHABLE = {
    "s3": {"CopyObject", "UploadPartCopy", "ListDirectoryBuckets", "GetBucketLifecycle",
           "GetBucketNotification", "PutBucketLifecycle", "PutBucketNotification"},
}


def outputs(shapes, ref, visited):
    if not ref or ref["shape"] in visited:
        return
    name = ref["shape"]
    visited.add(name)
    yield name
    shape = shapes[name]
    for key, child in shape.get("members", {}).items():
        yield f"{name}.{key}"
        yield from outputs(shapes, child, visited)
    for key in ("member", "key", "value"):
        yield from outputs(shapes, shape.get(key), visited)


def generate(wheel):
    metadata = json.loads(Path("tests/botocore-1.45.9.json").read_text())
    assert (SECRET.keys() | RULES.keys()) <= metadata.keys()
    yield "// Generated by tests/operations.py from botocore 1.45.9."
    yield "#[rustfmt::skip]"
    yield "const MODELS: &[(&str, Model)] = &["
    for service, pinned in metadata.items():
        path = f'botocore/data/{service}/{pinned["apiVersion"]}/service-2.json.gz'
        model = json.loads(gzip.decompress(wheel.read(path)))
        assert all(model["metadata"][k] == v for k, v in pinned.items() if k != "aws-global")
        shapes = model["shapes"]
        secret = set(SECRET.get(service, "").split())
        rules = RULES.get(service, {})
        assert rules.keys() <= model["operations"].keys()
        unreachable = UNREACHABLE.get(service, set())
        assert unreachable <= model["operations"].keys()
        seen = set()
        rest = pinned["protocol"].startswith("rest-")
        kind = "Rest" if rest else "Named"
        yield f'    ("{service}", Model::{kind}(&['
        for name, op in sorted(model["operations"].items()):
            fields = set(outputs(shapes, op.get("output"), set()))
            seen.update(fields)
            rule = rules.get(name, "Secret" if fields & secret else "Safe")
            output = shapes[op["output"]["shape"]] if "output" in op else {}
            if any(r.get("streaming") or shapes[r["shape"]].get("eventstream")
                   or shapes[r["shape"]].get("streaming") for r in output.get("members", {}).values()):
                rule = "Stream"
            inputs = shapes[op["input"]["shape"]] if "input" in op else {}
            members = inputs.get("members", {})
            if name in unreachable:
                assert rule == "Safe"
                continue
            if rest:
                http = op["http"]
                query = []
                for key, ref in members.items():
                    if ref.get("location") == "querystring":
                        wire = ref.get("locationName", key)
                        shape = shapes[ref["shape"]]
                        if shape["type"] == "map":
                            assert key not in inputs.get("required", [])
                            assert shapes[shape["value"]["shape"]]["type"] == "string"
                            query.append("StringMap")
                            continue
                        if shape["type"] == "list":
                            kind = "Repeated"
                        elif key in inputs.get("required", []):
                            kind = "Required"
                        else:
                            kind = "Optional"
                        query.append(f'{kind}("{wire}")')
                yield (f'        route("{http["method"]}", "{http["requestUri"]}", '
                       f'&[{", ".join(query)}], {rule}), // {name}')
            else:
                if rule not in ("Safe", "Secret", "Stream"):
                    rule = f'Conditional({rule}, "{" ".join(members)}")'
                yield f'        ("{name}", {rule}),'
        assert secret <= seen, (service, secret - seen)
        yield "    ])),"
    yield "];"


if __name__ == "__main__":
    path = Path(sys.argv[1])
    if hashlib.sha256(path.read_bytes()).hexdigest() != WHEEL_SHA256:
        sys.exit("Expected the pinned botocore 1.45.9 wheel")
    with zipfile.ZipFile(path) as wheel:
        print("\n".join(generate(wheel)))
