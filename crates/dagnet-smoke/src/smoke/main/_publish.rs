//! Publish a validated schedule and the plan it points to in one writer turn.

use std::error::Error;

use chrono::Utc;
use dagnet_control::scheduler::main::next_schedule_time::next_schedule_time;
use dagnet_control::scheduler::models::Schedule;
use dagnet_store::store::main::open_store_with::open_store_with;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::{ControlStore, Parameter};
use serde_json::{Value, json};

use crate::smoke::constants::{ASSET, HOST};
use crate::smoke::models::Job;

pub(super) async fn publish(plan: Value) -> Result<ControlStore, Box<dyn Error>> {
    let job: Job = toml::from_str(&std::fs::read_to_string("job.toml")?)?;
    if plan["kinds"][&job.asset] != ASSET {
        return Err(format!("unknown job asset: {}", job.asset).into());
    }
    let schedule = Schedule::Cron {
        expression: job.cron.clone(),
        timezone: job.timezone.clone(),
    };
    let due = next_schedule_time(&schedule, Utc::now())?;
    let snapshot = json!({
        "plan": plan,
        "job": {"name": job.name, "asset": job.asset},
        "schedule": {"cron": job.cron, "timezone": job.timezone, "next": due}
    });
    let store = open_store_with(".dagnet/control.sqlite3", HOST).await?;
    write(&store, |transaction| async move {
        let (transaction, _) = query(transaction,
            "CREATE TABLE IF NOT EXISTS {prefix}snapshots (id INTEGER PRIMARY KEY, snapshot JSON NOT NULL)",
            vec![]).await?;
        query(transaction, "INSERT INTO {prefix}snapshots (snapshot) VALUES ($1)",
            vec![Parameter::Json(snapshot)]).await
    }).await?;
    Ok(store)
}
