use crate::debug_report::main::debug_provider_lines::debug_provider_lines;
use crate::debug_report::tests::helpers::provider;
use crate::debug_report::tests::test_types::ProviderLinesTestCase;
#[test]
fn given_providers_with_and_without_secrets_when_listing_then_missing_secrets_lead_and_verbose_lists_all()
 {
    let providers = vec![
        provider("slack_alerts", &[("SLACK_WEBHOOK_URL", false)]),
        provider(
            "partner_sftp",
            &[("PARTNER_SFTP_PASSWORD", true), ("PARTNER_SFTP_KEY", false)],
        ),
        provider("storefront_api", &[]),
    ];
    let test_cases = [
        ProviderLinesTestCase {
            description: "default lists only the missing secrets, then a hint",
            providers: providers.clone(),
            verbose: false,
            expected_lines: vec![
                ("providers", "1 of 3 ready", Some("missing secrets")),
                ("slack_alerts", "SLACK_WEBHOOK_URL", Some("missing")),
                ("partner_sftp", "PARTNER_SFTP_KEY", Some("missing")),
                ("more", "dgn debug --verbose lists every provider", None),
            ],
        },
        ProviderLinesTestCase {
            description: "verbose lists every provider and secret",
            providers,
            verbose: true,
            expected_lines: vec![
                ("providers", "1 of 3 ready", Some("missing secrets")),
                ("slack_alerts", "SLACK_WEBHOOK_URL", Some("missing")),
                ("partner_sftp", "PARTNER_SFTP_PASSWORD", Some("set")),
                ("partner_sftp", "PARTNER_SFTP_KEY", Some("missing")),
                ("storefront_api", "(no secrets)", Some("ok")),
            ],
        },
        ProviderLinesTestCase {
            description: "every secret set prints one line",
            providers: vec![provider("partner_sftp", &[("PARTNER_SFTP_PASSWORD", true)])],
            verbose: false,
            expected_lines: vec![("providers", "1 of 1 ready", Some("secrets set"))],
        },
    ];
    for test_case in test_cases {
        let lines = debug_provider_lines(&test_case.providers, test_case.verbose, "dgn");

        assert_eq!(
            lines
                .iter()
                .map(|line| (
                    line.label.as_str(),
                    line.message.as_str(),
                    line.status_message.as_deref()
                ))
                .collect::<Vec<_>>(),
            test_case.expected_lines,
            "{}",
            test_case.description
        );
    }
}
