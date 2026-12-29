use dekopon_aws_provider::Aws;
use dekopon_provider_sdk::{CommandRunOutcome, provider};
use dekopon_provider_sdk_testkit::{Harness, conformance};
use std::path::PathBuf;

fn component() -> PathBuf {
    std::env::var_os("DEKOPON_PROVIDER_COMPONENT")
        .expect("build and set DEKOPON_PROVIDER_COMPONENT")
        .into()
}

#[test]
fn the_component_loads_and_says_it_is_not_built_yet() {
    conformance::<Aws>(component()).unwrap();
    let CommandRunOutcome::Proposed {
        capability,
        input,
        secret_use: None,
        ..
    } = provider::command::<Aws>(&[], false)
    else {
        panic!("no proposal")
    };
    let output = Harness::<Aws>::get(component())
        .call(&capability.to_string(), input)
        .unwrap();
    assert_eq!(output.status, 0, "{}", output.stderr);
    assert_eq!(output.stdout, b"This provider can't call AWS yet.\n");
    assert!(output.http_calls.is_empty());
}
