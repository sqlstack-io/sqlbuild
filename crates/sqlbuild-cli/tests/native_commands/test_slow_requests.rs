//! A standalone server logs each API request that reaches its slow-request limit, with its route and person and without its query string.

use reqwest::{Client, StatusCode, header};
use serde_json::Value;

use crate::helpers::{api_ready, start_control_in};
use crate::test_types::SlowRequestTestCase;

#[test]
fn given_a_slow_request_limit_when_a_person_reads_then_each_request_at_the_limit_logs_one_line_without_its_query()
 {
    let test_cases = [
        SlowRequestTestCase {
            description: "a zero limit logs every request, beside a snapshot cache size",
            server_section: "[server]\nslow_request_ms = 0\nserver_request_threshold_ms = 0\nsnapshot_cache = \"1GiB\"\n\n[retention]\nserver_request_days = 7\n",
            expected_lines: 2,
        },
        SlowRequestTestCase {
            description: "the default one-second limit logs no quick request",
            server_section: "",
            expected_lines: 0,
        },
    ];
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    for test_case in test_cases {
        runtime.block_on(async {
            let directory = tempfile::tempdir().expect("server installation");
            let provisioned = std::process::Command::new(env!("CARGO_BIN_EXE_sqb"))
                .args(["admin", "create-principal", "orders-reader", "--json"])
                .current_dir(directory.path())
                .env("PATH", "")
                .env_remove("SQLBUILD_CONTROL_DATABASE_URL")
                .output()
                .expect("person provisioning");
            assert!(provisioned.status.success(), "{}", test_case.description);
            let person: Value = serde_json::from_slice(&provisioned.stdout).expect("person JSON");
            let principal = person["principal_id"].as_str().expect("person UUID");
            std::fs::write(
                directory.path().join("server.toml"),
                format!(
                    "{}\n[trusted_proxy]\norigin = \"https://control.example.com\"\ntrusted_peers = [\"127.0.0.1\"]\n\n[trusted_proxy.identities]\n\"orders-reader\" = \"{principal}\"\n",
                    test_case.server_section
                ),
            )
            .expect("server configuration");
            let mut control = start_control_in(
                directory,
                &[
                    "server",
                    "--host",
                    "127.0.0.1",
                    "--port",
                    "0",
                    "--no-scheduler",
                    "--config",
                    "server.toml",
                ],
            );
            let url = api_ready(&mut control).await;
            let client = Client::builder()
                .timeout(std::time::Duration::from_secs(5))
                .build()
                .expect("HTTP client");
            let location = uuid::Uuid::now_v7();
            let mut statuses = Vec::new();
            let mut request_ids = Vec::new();
            for _ in 0..2 {
                let response = client
                    .get(format!(
                        "{url}/api/control/locations/{location}/targets/development/runs?cursor=orders-query-token"
                    ))
                    .header(header::HOST, "control.example.com")
                    .header("x-sqb-user", "orders-reader")
                    .send()
                    .await
                    .expect("person read");
                statuses.push(response.status());
                request_ids.push(
                    response.headers()["x-request-id"]
                        .to_str()
                        .expect("request ID")
                        .to_owned(),
                );
            }
            let log = std::fs::read_to_string(&control.stderr).expect("server log");
            let route = "route=/api/control/locations/{location_id}/targets/{target}/runs ";
            let lines: Vec<&str> = log
                .lines()
                .filter(|line| line.starts_with("slow_request ") && line.contains(route))
                .collect();
            let described = lines
                .iter()
                .filter(|line| {
                    line.contains(&format!(
                        "method=GET {route}path=/api/control/locations/{location}/targets/development/runs status=400 "
                    )) && line.contains(&format!(" person={principal} "))
                        && request_ids
                            .iter()
                            .any(|id| line.contains(&format!(" request={id} ")))
                })
                .count();
            assert_eq!(
                (
                    statuses,
                    lines.len(),
                    described,
                    log.contains("orders-query-token")
                ),
                (
                    vec![StatusCode::BAD_REQUEST; 2],
                    test_case.expected_lines,
                    test_case.expected_lines,
                    false
                ),
                "{}: {log}",
                test_case.description
            );
            #[cfg(unix)]
            crate::helpers::terminate(&mut control).await;
        });
    }
}
