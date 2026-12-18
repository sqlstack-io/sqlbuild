//! The privileged role talks to a local Docker daemon; workers never receive its socket.

use std::path::Path;

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use sqlbuild_orchestration::declarations::main::jobs::job_resources::job_resources;
use sqlbuild_orchestration::declarations::models::RunResources;
use sqlbuild_orchestration::runs::models::{RunClaim, RunKind};
use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_orchestration::store::models::ControlStore;

use crate::workers::_helpers::invocation::{arguments, environment, excluded};
use crate::workers::constants::IMAGE_ID_HEX_LENGTH;
use crate::workers::models::{
    DockerLauncher, DockerWorker, LaunchFailure, Launcher, RunDefaults, WorkerExit,
};
use sqlbuild_orchestration::tls::main::client_builder::client_builder;

impl DockerWorker {
    pub(in crate::workers) fn prepare(
        location: &DockerLauncher,
        claim: &RunClaim,
    ) -> Result<Self, ControlError> {
        let image_id = claim.request.image_id.as_deref().unwrap_or_default();
        match image_id.strip_prefix("sha256:") {
            Some(digest)
                if digest.len() == IMAGE_ID_HEX_LENGTH
                    && digest.as_bytes().iter().all(u8::is_ascii_hexdigit) => {}
            _ => {
                return Err(ControlError::Invalid(
                    "Docker workers require a snapshot pinned to a full sha256 image ID".into(),
                ));
            }
        }
        Ok(Self {
            client: docker_client(&location.socket)?,
            name: format!(
                "sqlbuild-{}-{}",
                claim.request.location_id, claim.request.run_id
            ),
            claim_id: claim.claim_id,
            image_id: image_id.into(),
        })
    }

    /// Create and start the worker's container. A container API that didn't answer, timed out or failed with a 5xx is unavailable and may answer a later attempt; a create that answers 409 found the container an earlier attempt created, so a run's container never runs twice: one that started is left to monitoring, which waits for its exit, and one that never started is removed and created again, because its environment holds the credential of the launch that created it, which a later launch revokes. A container that starts before its removal answers 409 to it and is left to monitoring too.
    pub(in crate::workers) async fn launch(
        &self,
        (store, location): (&ControlStore, &DockerLauncher),
        claim: &RunClaim,
        bearer: &str,
        control_variable: &str,
    ) -> Result<(), LaunchFailure> {
        let resources = match (&claim.request.kind, &claim.request.job_key) {
            (RunKind::Job, Some(job_key)) => {
                job_resources(store, (claim.request.snapshot_id, job_key))
                    .await
                    .map_err(LaunchFailure::Failed)?
            }
            _ => None,
        };
        let parent: Value = self
            .api(
                Method::GET,
                &format!("containers/{}/json", location.location_container),
                None,
            )
            .await?
            .json()
            .await
            .map_err(launch_failure)?;
        let project = parent["Config"]["WorkingDir"]
            .as_str()
            .filter(|path| path.starts_with('/'))
            .ok_or_else(|| {
                LaunchFailure::Failed(ControlError::Invalid(
                    "location container requires an absolute working directory".into(),
                ))
            })?;
        let mut command = arguments(&Launcher::Docker(location).scope(), claim);
        command.push(project.into());
        command.extend(["--image-id".into(), self.image_id.clone()]);
        let mut variables: Vec<String> = parent["Config"]["Env"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|entry| !excluded(entry.split('=').next().unwrap_or(entry), control_variable))
            .map(str::to_owned)
            .collect();
        variables.extend(
            environment(claim, bearer)
                .into_iter()
                .map(|(key, value)| format!("{key}={value}")),
        );
        let body = json!({
            "Image": self.image_id, "Entrypoint": [location.executable], "Cmd": command,
            "WorkingDir": project, "User": parent["Config"]["User"], "Env": variables,
            "Labels": {"io.sqlbuild.claim-id": self.claim_id.to_string()},
            "HostConfig": host_config(&parent, location, resources.unwrap_or_default()),
        });
        let create = format!("containers/create?name={}", self.name);
        let created = self
            .request(Method::POST, &create, Some(&body))
            .await
            .map_err(|error| LaunchFailure::Unavailable(error.to_string()))?;
        if created.status() != StatusCode::CONFLICT {
            checked(created)?;
        } else if self.ever_started().await? {
            return Ok(());
        } else {
            let removed = self
                .request(Method::DELETE, &format!("containers/{}", self.name), None)
                .await
                .map_err(|error| LaunchFailure::Unavailable(error.to_string()))?;
            match removed.status() {
                StatusCode::CONFLICT => return Ok(()),
                StatusCode::NOT_FOUND => {}
                _ => drop(checked(removed)?),
            }
            self.api(Method::POST, &create, Some(&body)).await?;
        }
        self.api(
            Method::POST,
            &format!("containers/{}/start", self.name),
            None,
        )
        .await?;
        Ok(())
    }

    /// Whether the worker's existing container runs or ever ran: it is running, or the API records when it started, which it gives as the zero time for one only created.
    async fn ever_started(&self) -> Result<bool, LaunchFailure> {
        let container: Value = self
            .api(Method::GET, &format!("containers/{}/json", self.name), None)
            .await?
            .json()
            .await
            .map_err(launch_failure)?;
        Ok(container["State"]["Running"].as_bool() == Some(true)
            || container["State"]["StartedAt"]
                .as_str()
                .is_some_and(|started| !started.is_empty() && !started.starts_with("0001-01-01")))
    }

    /// A container API request whose failure says whether a later attempt may succeed.
    async fn api(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<reqwest::Response, LaunchFailure> {
        let response = self
            .request(method, path, body)
            .await
            .map_err(|error| LaunchFailure::Unavailable(error.to_string()))?;
        checked(response)
    }

    pub(in crate::workers) async fn try_wait(&self) -> Result<Option<WorkerExit>, ControlError> {
        let response = self
            .request(Method::GET, &format!("containers/{}/json", self.name), None)
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(Some(WorkerExit::Absent));
        }
        let container: Value = response
            .error_for_status()
            .map_err(docker_error)?
            .json()
            .await
            .map_err(docker_error)?;
        if container["Config"]["Labels"]["io.sqlbuild.claim-id"] != self.claim_id.to_string()
            || container["Image"] != self.image_id
        {
            return Err(ControlError::Invalid(
                "Docker container does not belong to the retained claim and image".into(),
            ));
        }
        if container["State"]["Running"].as_bool() == Some(true) {
            return Ok(None);
        }
        if container["State"]["Status"].as_str() == Some("created") {
            return Ok(Some(WorkerExit::Absent));
        }
        let code = container["State"]["ExitCode"]
            .as_i64()
            .ok_or_else(|| ControlError::Invalid("Docker container has no exit evidence".into()))?;
        Ok(Some(WorkerExit::Code(code)))
    }

    pub(in crate::workers) async fn signal(&self, signal: &str) -> Result<(), ControlError> {
        if self.try_wait().await?.is_some() {
            return Ok(());
        }
        let response = self
            .request(
                Method::POST,
                &format!("containers/{}/kill?signal={signal}", self.name),
                None,
            )
            .await?;
        if !matches!(
            response.status(),
            StatusCode::NOT_FOUND | StatusCode::CONFLICT
        ) {
            response.error_for_status().map_err(docker_error)?;
        }
        Ok(())
    }

    async fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<reqwest::Response, ControlError> {
        let request = self
            .client
            .request(method, format!("http://localhost/{path}"));
        match body {
            Some(body) => request.json(body),
            None => request,
        }
        .send()
        .await
        .map_err(docker_error)
    }
}

impl DockerLauncher {
    /// Fails while the Docker or Podman API doesn't answer, so the scheduler never claims a run it can't start.
    pub(in crate::workers) async fn reachable(&self) -> Result<(), ControlError> {
        docker_client(&self.socket)?
            .get("http://localhost/_ping")
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(docker_error)?;
        Ok(())
    }
}

/// The job's resources, then launcher run defaults, then the location container's limits. A job never exceeds `max_memory`, or without it the location container's limits. Only positive limits are sent because Podman applies a zero; the container's unlimited `-1` passes through.
fn host_config(container: &Value, location: &DockerLauncher, job: RunResources) -> Value {
    let parent = &container["HostConfig"];
    let RunDefaults {
        memory,
        cpus,
        pids,
        cgroup_parent,
        max_memory,
    } = &location.run;
    let inherited = |key: &str| parent[key].as_u64().filter(|limit| *limit > 0);
    let unlimited_or_inherited = |key: &str| parent[key].as_i64().filter(|limit| *limit != 0);
    let nanos = |cpus: f64| Some((cpus * 1e9).round() as u64).filter(|nanos| *nanos > 0);
    let own_memory = inherited("Memory");
    let max_memory = max_memory.map(|size| size.0);
    let memory = job
        .memory
        .map(|size| at_most(size.0, max_memory.or(own_memory)))
        .or(memory.map(|size| size.0))
        .or(own_memory
            .or(max_memory)
            .map(|bytes| at_most(bytes, max_memory)));
    let swap = if memory == own_memory {
        unlimited_or_inherited("MemorySwap").map(Value::from)
    } else {
        memory.map(Value::from)
    };
    let own_cpus = inherited("NanoCpus");
    let nano_cpus = job
        .cpus
        .and_then(nanos)
        .map(|nanos| at_most(nanos, own_cpus))
        .or_else(|| cpus.and_then(nanos))
        .or(own_cpus);
    let pids_limit = job
        .pids
        .filter(|limit| *limit > 0)
        .map(|limit| at_most(limit, inherited("PidsLimit")))
        .or(*pids)
        .map(Value::from)
        .or_else(|| unlimited_or_inherited("PidsLimit").map(Value::from));
    json!({
        "NetworkMode": network_mode(container),
        "VolumesFrom": [location.location_container],
        "Memory": memory, "MemorySwap": swap, "NanoCpus": nano_cpus, "PidsLimit": pids_limit,
        "CgroupParent": cgroup_parent.as_deref().or_else(|| parent["CgroupParent"].as_str()).filter(|path| !path.is_empty()),
        "ReadonlyRootfs": parent["ReadonlyRootfs"],
        "CapDrop": parent["CapDrop"], "SecurityOpt": parent["SecurityOpt"],
    })
}

fn at_most(value: u64, ceiling: Option<u64>) -> u64 {
    ceiling.map_or(value, |ceiling| value.min(ceiling))
}

/// The location's network; Podman reports a container on a named network as `bridge`, so take the network's name instead.
fn network_mode(container: &Value) -> Value {
    let mode = &container["HostConfig"]["NetworkMode"];
    if !matches!(mode.as_str(), Some("bridge" | "default")) {
        return mode.clone();
    }
    let named: Vec<&String> = container["NetworkSettings"]["Networks"]
        .as_object()
        .into_iter()
        .flat_map(serde_json::Map::keys)
        .filter(|name| !matches!(name.as_str(), "bridge" | "podman"))
        .collect();
    match named.as_slice() {
        [name] => json!(name),
        _ => mode.clone(),
    }
}

/// A response that failed with a 5xx, which a later attempt may not, or with any other error status, which it would repeat.
fn checked(response: reqwest::Response) -> Result<reqwest::Response, LaunchFailure> {
    let server_error = response.status().is_server_error();
    response.error_for_status().map_err(|error| {
        if server_error {
            LaunchFailure::Unavailable(docker_error(error).to_string())
        } else {
            LaunchFailure::Failed(docker_error(error))
        }
    })
}

/// A response body that couldn't be read: the connection dropped or timed out, which a later attempt may not, or the body is malformed.
fn launch_failure(error: reqwest::Error) -> LaunchFailure {
    if error.is_timeout() || error.is_body() || error.is_request() || error.is_connect() {
        LaunchFailure::Unavailable(docker_error(error).to_string())
    } else {
        LaunchFailure::Failed(docker_error(error))
    }
}

/// A request the Docker or Podman API failed, refused or didn't answer: the launcher is degraded, never the control plane's data.
fn docker_error(error: reqwest::Error) -> ControlError {
    ControlError::Launcher(format!("the Docker API request failed: {error}"))
}

#[cfg(unix)]
fn docker_client(socket: &Path) -> Result<reqwest::Client, ControlError> {
    client_builder()
        .no_proxy()
        .unix_socket(socket)
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(docker_error)
}

#[cfg(not(unix))]
fn docker_client(_socket: &Path) -> Result<reqwest::Client, ControlError> {
    Err(ControlError::Invalid(
        "Docker launchers require a Unix socket".into(),
    ))
}
