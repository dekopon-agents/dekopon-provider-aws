use std::convert::Infallible;
use std::io::Write;

use dekopon_provider_sdk::provider::{Capability, Proposal, Provider, Stdout, Usage};
use dekopon_provider_sdk::{EffectKind, RiskLevel};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub struct Aws;

#[derive(clap::Parser)]
#[command(
    name = "aws",
    about = "Not built yet: this provider can't call AWS.",
    disable_help_subcommand = true
)]
pub struct Args {}

/// Holds the place of the first real capability, because a broker refuses a component with none.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Status {}

impl Provider for Aws {
    const ID: &'static str = "aws";
    const COMMAND_WORDS: &'static [&'static str] = &["aws"];
    const DESCRIPTION: &'static str = "Not built yet: this provider can't call AWS.";
    type Args = Args;
    type Capabilities = (Status,);

    fn propose(_: Args, _: bool) -> Result<Proposal<Self>, Usage> {
        Ok(Proposal::to::<Status>(Status {}))
    }
}

impl Capability for Status {
    type Provider = Aws;
    const NAME: &'static str = "status";
    const DESCRIPTION: &'static str = "Say that this provider can't call AWS yet.";
    const EFFECT: EffectKind = EffectKind::ReadOnly;
    const RISK: RiskLevel = RiskLevel::Low;
    type Input = Self;
    type Needs = ();
    type Error = Infallible;

    fn run(_: Self, (): (), out: &mut Stdout) -> Result<(), Infallible> {
        // A closed stdout only means that nobody is reading the answer.
        let _ = writeln!(out, "This provider can't call AWS yet.");
        Ok(())
    }
}

mod export {
    dekopon_provider_sdk::export!(super::Aws);
}
