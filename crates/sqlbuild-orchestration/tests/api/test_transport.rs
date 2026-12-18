//! The HTTP client names the failed step without including the request URL or body.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::api::errors::ClientError;
use crate::api::tests::test_types::TransportTestCase;
use crate::store::tests::store_helpers::run;
use crate::tls::main::client_builder::client_builder;

#[test]
fn given_unreadable_responses_when_reported_then_the_client_names_the_cause_without_private_data() {
    let test_cases = [
        TransportTestCase {
            description: "the deadline expires after headers",
            body: "{",
            length: 2,
            stall: true,
            expected_reason: "timed out reading the response body",
        },
        TransportTestCase {
            description: "the connection closes before the declared length",
            body: "{",
            length: 2,
            stall: false,
            expected_reason: "could not read the complete response body",
        },
        TransportTestCase {
            description: "the whole body arrives but the number ends after its sign",
            body: "-",
            length: 1,
            stall: false,
            expected_reason: "incomplete JSON response",
        },
        TransportTestCase {
            description: "the response is not JSON",
            body: "private",
            length: 7,
            stall: false,
            expected_reason: "invalid JSON response",
        },
        TransportTestCase {
            description: "a JSON string is not a number",
            body: "\"private\"",
            length: 9,
            stall: false,
            expected_reason: "JSON response did not match the expected format",
        },
    ];
    run(async {
        let client = client_builder().no_proxy().build().expect("client");
        for test_case in test_cases {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("socket");
            let address = listener.local_addr().expect("address");
            let server = tokio::spawn(async move {
                let (socket, _) = listener.accept().await.expect("request");
                let (mut reader, mut writer) = socket.into_split();
                let mut request = [0; 4096];
                assert_ne!(reader.read(&mut request).await.expect("request bytes"), 0);
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
                    test_case.length, test_case.body
                );
                writer.write_all(reply.as_bytes()).await.expect("reply");
                (reader, test_case.stall.then_some(writer))
            });
            let response = client
                .get(format!("http://{address}/?token=private"))
                .timeout(Duration::from_secs(1))
                .send()
                .await
                .expect("response headers");
            let error = response.json::<u64>().await.expect_err("invalid response");
            drop(server.await.expect("server"));
            assert_eq!(
                ClientError::from(error).to_string(),
                format!("API request failed: {}", test_case.expected_reason),
                "{}",
                test_case.description
            );
        }
    });
}
