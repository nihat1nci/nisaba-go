// Adapted for Nisaba v2 from NEE tests/contracts.rs at f1b786ca (Apache-2.0).
use nisaba_core::{Config, Error};
#[test]
fn strict_configuration_requires_named_sections() {
    for input in ["execution=[2000,4096,3]", "security=['deny',true]"] {
        assert!(Config::parse(input.as_bytes()).is_err());
    }
}

#[test]
fn config_types_ranges_and_offline_defaults() {
    assert_eq!(
        Config::parse(include_bytes!("../config.example.toml")).unwrap(),
        Config::default()
    );
    for bad in [
        "[execution]\nmax_turns=65",
        "[execution]\nmax_agents=true",
        "[provider]\nname='openai'",
        "[security]\nnetwork='codex'",
        "[telemetry]\nlocal_only=false",
        "[unknown]",
        "[context]\ninclude_log=1",
        "[execution]\ntimeout_seconds=0",
        "[memory]\nretention_days=366",
        "[budget]\nmax_input_tokens=0",
    ] {
        assert!(Config::parse(bad.as_bytes()).is_err(), "{bad}");
    }
    assert_eq!(Config::parse(&[0; 4097]), Err(Error::Limit));
    assert_eq!(Config::parse(&[255]), Err(Error::Invalid));
}
