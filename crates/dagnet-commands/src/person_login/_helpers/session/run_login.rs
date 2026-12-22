//! Person login commands run before project discovery and never write credentials into a project.

use crate::person_login::_helpers::session::{credentials, flow, transport};

use crate::person_login::models::LoginHost;
use crate::person_login::models::{LoginAction, LoginOptions};
use dagnet_auth::credentials::models::SessionIdentity;
use dagnet_server::api::main::transport::parse_origin_with::parse_origin_with;

pub(crate) fn run_login(
    host: LoginHost,
    options: LoginOptions,
    report: impl Fn(&str),
) -> Result<Option<SessionIdentity>, std::io::Error> {
    let program = host.program;
    let product = host.product;
    let origin = parse_origin_with(&options.server, "CLI", false).map_err(std::io::Error::other)?;
    let (logout_credential, cleanup) = if options.action == LoginAction::Logout {
        report(&format!("Signing out of {product} CLI…\n"));
        let credential = credentials::load(host, &origin);
        let cleanup = host.credentials.remove(&origin);
        match credential {
            Ok(Some(credential)) => (Some(credential), cleanup),
            Ok(None) => {
                cleanup?;
                report(&format!("{product} CLI signed out successfully\n"));
                return Ok(None);
            }
            Err(error) => {
                cleanup?;
                return Err(error);
            }
        }
    } else {
        (None, Ok(()))
    };
    let client = crate::person_login::main::connect::connect(&origin, options.ca.as_deref())?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        if let Some(credential) = logout_credential {
            let remote = transport::revoke(&client, &credential).await;
            cleanup?;
            remote?;
            report(&format!("{product} CLI signed out successfully\n"));
            return Ok(None);
        }
        if options.action == LoginAction::Status {
            report(&format!("Checking {product} CLI session…\n"));
            let credential = credentials::load(host,&client.origin)?
                .ok_or_else(|| std::io::Error::other(format!("not signed in; run {program} login")))?;
            let identity = transport::current(program,&client, &credential).await?;
            report(&format!("{product} CLI session verified successfully\n"));
            return Ok(Some(identity));
        }
        report(&format!("Starting {product} CLI sign-in…\n"));
        let credential = flow::login(program,&client, options.no_browser, &report).await?;
        match credentials::save(host,&client.origin, &credential) {
            Ok(true) => (),
            Ok(false) => report("OS credential store unavailable; using an owner-only credential file in your user configuration directory.\n"),
            Err(error) => {
                let _ = transport::revoke(&client, &credential).await;
                return Err(error);
            }
        }
        if let Err(error) = transport::current(program,&client, &credential).await {
            let _ = transport::revoke(&client, &credential).await;
            host.credentials.remove(&client.origin)?;
            return Err(error);
        }
        report(&format!("{product} CLI signed in successfully\n"));
        Ok::<_, std::io::Error>(None)
    })
}
