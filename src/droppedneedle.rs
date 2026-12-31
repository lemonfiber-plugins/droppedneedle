//! DroppedNeedle, the music curator, asked through its own API with the key it made for the
//! administrator lemonfiber minted, on the first run this adapter makes.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use lemonfiber_adapter_kit::credential::Holding;
use lemonfiber_adapter_kit::endpoint::Endpoint;
use lemonfiber_adapter_kit::shared::{Shared, SharedName, Unshared};
use lemonfiber_ports::http::{Http, Method, Request, Response};
use lemonfiber_ports::service::Failure;
use lemonfiber_ports::time::Clock;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

mod clients;
mod collecting;
mod curating;
pub(crate) mod offering;
mod pulling;
mod tracing;
mod wire;

/// What every failure is blamed on.
pub const SERVICE: &str = "droppedneedle";

/// The name of the administrator the adapter makes DroppedNeedle's first run for.
pub const ACTING_AS: &str = "lemonfiber";

/// The file, in the adapter's configuration directory, the key DroppedNeedle made is kept in.
pub const KEPT_KEY: &str = "droppedneedle-key.json";

/// The mode the key is kept with: the adapter's alone.
const KEPT_MODE: u32 = 0o600;

const KEY_HEADER: &str = "X-Api-Key";

const AUTHORIZATION: &str = "Authorization";

const CONTENT_TYPE: &str = "Content-Type";

const JSON: &str = "application/json";

const HEALTH: &str = "/health";

const ME: &str = "/api/v3/me";

const SETUP_STATUS: &str = "/api/v3/auth/setup/status";

const SETUP: &str = "/api/v3/auth/setup";

const LOGIN: &str = "/api/v3/auth/login";

const API_KEYS: &str = "/api/v3/admin/api-keys";

/// The scope of the key the adapter makes: the only one that requests, follows and removes.
const FULL_ACCESS: &str = "full_access";

const NEVER: &str = "never";

const BEARER: &str = "bearer";

/// The variable naming the MusicBrainz mirror DroppedNeedle is pointed at on its first run,
/// which only a recording sets.
pub const MIRROR_SETTING: &str = "MUSICBRAINZ_MIRROR";

const MUSICBRAINZ: &str = "/api/v3/settings/musicbrainz";

const MIRROR: &str = "mirror";

const MIRROR_API: &str = "/ws/2";

const UNLIMITED: u32 = 0;

/// What DroppedNeedle answers a sign-in whose name or password it does not hold.
const REFUSED_SIGN_IN: u16 = 401;

const ASKS_FOR_A_CODE: &str = "DroppedNeedle asks for the setup code its log holds, as it does \
     where it keeps a backup from before version 3, so the adapter cannot make its first run";

const SIGNED_IN_ELSEWHERE: &str = "somebody else made DroppedNeedle's first run, and its \
     administrator is not the one lemonfiber minted";

#[derive(Deserialize)]
struct SetupStatus {
    #[serde(default)]
    setup_required: bool,
    #[serde(default)]
    code_required: bool,
}

#[derive(Deserialize)]
struct Session {
    #[serde(default)]
    token: Option<String>,
}

#[derive(Deserialize)]
struct Kept {
    #[serde(default)]
    key: String,
}

/// A client for one DroppedNeedle, presenting the key it made for the adapter's
/// administrator on every call.
pub struct DroppedNeedle {
    endpoint: Endpoint,
    held: Arc<dyn Holding>,
    kept: PathBuf,
    clock: Arc<dyn Clock>,
    mirror: Option<String>,
}

impl DroppedNeedle {
    /// The DroppedNeedle reached at `base` over `http`, its administrator's password the one
    /// `held` supplies, the key it makes kept in `kept`, and the day read from `clock`.
    #[must_use]
    pub fn new(
        http: Arc<dyn Http>,
        base: impl Into<String>,
        held: Arc<dyn Holding>,
        kept: &Path,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            endpoint: Endpoint::new(http, base, SERVICE),
            held,
            kept: kept.to_path_buf(),
            clock,
            mirror: None,
        }
    }

    /// The same DroppedNeedle, pointed on its first run at the MusicBrainz mirror at
    /// `mirror`, an address `<scheme>://<host>:<port>`, where there is one.
    #[must_use]
    pub fn mirrored(self, mirror: Option<String>) -> Self {
        Self {
            mirror: mirror.filter(|mirror| !mirror.is_empty()),
            ..self
        }
    }

    /// Whether DroppedNeedle answers its health check and its API answers the key the
    /// adapter holds, making its first run where nobody has.
    pub async fn answers(&self) -> bool {
        let health = Request {
            method: Method::Get,
            url: self.endpoint.url(HEALTH),
            headers: Vec::new(),
            body: None,
            pinned: None,
            deadline: None,
        };
        if !self
            .endpoint
            .send(&health)
            .await
            .is_ok_and(|response| response.is_success())
        {
            return false;
        }
        match self.call(Method::Get, ME, None).await {
            Ok(response) => response.is_success(),
            Err(_) => false,
        }
    }

    fn unkept(&self, step: &str, why: impl std::fmt::Display) -> Failure {
        self.endpoint.refused(&format!(
            "the key DroppedNeedle made for this adapter could not be {step}: {why}"
        ))
    }

    async fn kept_key(&self) -> Result<Option<String>, Failure> {
        let read = async {
            let name = SharedName::new(KEPT_KEY)?;
            Shared::at(&self.kept).read(&name).await
        }
        .await
        .map_err(|why: Unshared| self.unkept("read", why))?;
        let Some(read) = read else {
            return Ok(None);
        };
        let kept: Kept = serde_json::from_slice(&read)
            .map_err(|why| self.unkept("read as the adapter wrote it", why))?;
        if kept.key.is_empty() {
            return Err(self.unkept("read as the adapter wrote it", "it holds no key"));
        }
        Ok(Some(kept.key))
    }

    async fn keep(&self, key: &str) -> Result<(), Failure> {
        let written = json!({ "key": key }).to_string().into_bytes();
        async {
            let name = SharedName::new(KEPT_KEY)?;
            Shared::at(&self.kept)
                .write(&name, written, KEPT_MODE)
                .await
        }
        .await
        .map_err(|why: Unshared| self.unkept("kept", why))
    }

    async fn unkeyed(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Response, Failure> {
        self.endpoint
            .send(&Self::asked(&self.endpoint, method, path, body, Vec::new()))
            .await
    }

    fn asked(
        endpoint: &Endpoint,
        method: Method,
        path: &str,
        body: Option<&Value>,
        mut headers: Vec<(String, String)>,
    ) -> Request {
        if body.is_some() {
            headers.push((CONTENT_TYPE.to_owned(), JSON.to_owned()));
        }
        Request {
            method,
            url: endpoint.url(path),
            headers,
            body: body.map(Value::to_string),
            pinned: None,
            deadline: None,
        }
    }

    /// Make DroppedNeedle's first run as the adapter's administrator where nobody has, or
    /// sign in as it, have DroppedNeedle make a key with full access, point it at the
    /// MusicBrainz mirror where the adapter was given one, and keep that key.
    async fn established(&self) -> Result<String, Failure> {
        let password = self.held.key().map_err(|why| {
            self.endpoint.refused(&format!(
                "this adapter holds no password for DroppedNeedle's administrator: {why}"
            ))
        })?;
        let status: SetupStatus = {
            let response = self.unkeyed(Method::Get, SETUP_STATUS, None).await?;
            self.endpoint
                .decode(&response, "DroppedNeedle's first run could not be read")?
        };
        let signing = json!({
            "username": ACTING_AS,
            "password": password,
            "transport": BEARER,
        });
        let response = if status.setup_required {
            if status.code_required {
                return Err(self.endpoint.refused(ASKS_FOR_A_CODE));
            }
            self.unkeyed(Method::Post, SETUP, Some(&signing)).await?
        } else {
            let response = self.unkeyed(Method::Post, LOGIN, Some(&signing)).await?;
            if response.status == REFUSED_SIGN_IN {
                return Err(self.endpoint.refused(SIGNED_IN_ELSEWHERE));
            }
            response
        };
        let session: Session = self
            .endpoint
            .decode(&response, "DroppedNeedle's session could not be read")?;
        let Some(session) = session.token.filter(|token| !token.is_empty()) else {
            return Err(self.endpoint.refused("DroppedNeedle gave no session"));
        };
        let bearer = (AUTHORIZATION.to_owned(), format!("Bearer {session}"));
        let made = self
            .endpoint
            .send(&Self::asked(
                &self.endpoint,
                Method::Post,
                API_KEYS,
                Some(&json!({ "name": ACTING_AS, "scope": FULL_ACCESS, "expiry": NEVER })),
                vec![bearer.clone()],
            ))
            .await?;
        let made: Session = self
            .endpoint
            .decode(&made, "the key DroppedNeedle made could not be read")?;
        let Some(key) = made.token.filter(|token| !token.is_empty()) else {
            return Err(self.endpoint.refused("DroppedNeedle made no key"));
        };
        if let Some(mirror) = &self.mirror {
            let pointed = self
                .endpoint
                .send(&Self::asked(
                    &self.endpoint,
                    Method::Put,
                    MUSICBRAINZ,
                    Some(&json!({
                        "source_mode": MIRROR,
                        "api_url": format!("{}{MIRROR_API}", mirror.trim_end_matches('/')),
                        "rate_limit": UNLIMITED,
                        "community_acknowledged": false,
                    })),
                    vec![bearer],
                ))
                .await?;
            self.endpoint.expect_success(&pointed)?;
        }
        self.keep(&key).await?;
        Ok(key)
    }

    async fn key(&self) -> Result<String, Failure> {
        match self.kept_key().await? {
            Some(key) => Ok(key),
            None => self.established().await,
        }
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Response, Failure> {
        let key = self.key().await?;
        self.endpoint
            .send(&Self::asked(
                &self.endpoint,
                method,
                path,
                body,
                vec![(KEY_HEADER.to_owned(), key)],
            ))
            .await
    }

    async fn read<T: DeserializeOwned>(&self, path: &str, what: &str) -> Result<T, Failure> {
        let response = self.call(Method::Get, path, None).await?;
        self.endpoint.decode(&response, what)
    }

    async fn written<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: &Value,
        what: &str,
    ) -> Result<T, Failure> {
        let response = self.call(method, path, Some(body)).await?;
        self.endpoint.decode(&response, what)
    }

    async fn write(&self, method: Method, path: &str, body: Option<&Value>) -> Result<(), Failure> {
        let response = self.call(method, path, body).await?;
        self.endpoint.expect_success(&response)
    }

    /// What `path` answers, or none where DroppedNeedle holds nothing it names.
    async fn found<T: DeserializeOwned>(
        &self,
        path: &str,
        what: &str,
    ) -> Result<Option<T>, Failure> {
        let response = self.call(Method::Get, path, None).await?;
        if wire::NAMES_NOTHING.contains(&response.status) {
            return Ok(None);
        }
        self.endpoint.decode(&response, what).map(Some)
    }

    /// The day it is, as `YYYY-MM-DD`.
    fn today(&self) -> String {
        lemonfiber_ports::instant::Instant::of(self.clock.now())
            .day()
            .map(|day| day.to_string())
            .unwrap_or_default()
    }
}

fn unsupported(detail: &str) -> Failure {
    Failure::Unsupported {
        service: SERVICE.to_owned(),
        detail: detail.to_owned(),
        behind: None,
    }
}

#[cfg(test)]
pub(crate) mod testing;

#[cfg(test)]
mod tests;
