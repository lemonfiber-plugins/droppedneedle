//! DroppedNeedle, the music curator, asked through its own API with the key it made for the
//! administrator lemonfiber minted, on the first run this adapter makes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lemonfiber_adapter_kit::credential::Holding;
use lemonfiber_adapter_kit::endpoint::Endpoint;
use lemonfiber_adapter_kit::guarding::{own, Part};
use lemonfiber_adapter_kit::shared::{Shared, SharedName, Unshared};
use lemonfiber_adapter_kit::signing::{CountedBy, Judged, Limits, Rate, Session, Signing};
use lemonfiber_ports::digest::sha256;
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

/// What DroppedNeedle answers a sign-in beyond as many as it lets through.
const TOO_MANY: u16 = 429;

/// What DroppedNeedle answers a revocation of a key it does not hold.
const GONE: u16 = 404;

/// How often DroppedNeedle is signed in to. It counts no wrong password and shuts nobody out for
/// one: it lets five sign-ins through at once and two a second from then on, good ones counted
/// too.
const LIMITS: Limits = Limits {
    shuts_out_at: u32::MAX,
    counted_by: CountedBy::Account,
    counts_for: Some(Duration::from_secs(600)),
    forgets_once_taken: true,
    at_once: 1,
    shut_for: Duration::from_secs(3),
    rates: &[Rate {
        sign_ins: 5,
        within: Duration::from_secs(3),
    }],
};

const ASKS_FOR_A_CODE: &str = "DroppedNeedle asks for the setup code its log holds, as it does \
     where it keeps a backup from before version 3, so the adapter cannot make its first run";

const NO_PASSWORD: &str = "this adapter could not read the password of DroppedNeedle's \
     administrator in upstream.json";

const UNREAD: &str = "the key DroppedNeedle made for this adapter could not be read";

const MISWRITTEN: &str =
    "the key DroppedNeedle made for this adapter could not be read as the adapter wrote it";

const UNKEPT: &str = "the key DroppedNeedle made for this adapter could not be kept";

const SIGNED_IN_ELSEWHERE: &str = "somebody else made DroppedNeedle's first run, and its \
     administrator is not the one lemonfiber minted, or takes another password";

#[derive(Deserialize)]
struct SetupStatus {
    #[serde(default)]
    setup_required: bool,
    #[serde(default)]
    code_required: bool,
}

#[derive(Deserialize)]
struct SignedIn {
    #[serde(default)]
    token: Option<String>,
}

#[derive(Deserialize)]
struct Made {
    #[serde(default)]
    token: String,
    key: Listed,
}

#[derive(Deserialize)]
struct Keys {
    keys: Vec<Listed>,
}

/// A key as DroppedNeedle lists it.
#[derive(Deserialize)]
struct Listed {
    id: String,
    #[serde(default)]
    name: String,
    /// The name of the administrator it was made by.
    #[serde(default)]
    created_by: String,
}

impl Listed {
    /// Whether it was made for this adapter, by its administrator.
    fn is_ours(&self) -> bool {
        self.name == ACTING_AS && self.created_by == ACTING_AS
    }
}

#[derive(Deserialize)]
struct Kept {
    #[serde(default)]
    key: String,
    /// What stands for the password it was made with.
    #[serde(default)]
    made_with: String,
}

/// What DroppedNeedle's answer to a sign-in says of the password.
fn judged(answered: &Result<Response, Failure>) -> Judged {
    match answered {
        Ok(response) if response.is_success() => Judged::Taken,
        Ok(response) if response.status == REFUSED_SIGN_IN => Judged::Refused,
        Ok(response) if response.status == TOO_MANY => Judged::Shut,
        Ok(_) => Judged::Nothing,
        Err(_) => Judged::Away,
    }
}

/// What stands for `password` beside `key`, the key made with it, and tells neither.
fn made_with(key: &str, password: &str) -> String {
    sha256(&format!("{key}:{password}"))
}

/// A client for one DroppedNeedle, presenting the key it made for the adapter's
/// administrator on every call.
pub struct DroppedNeedle {
    endpoint: Endpoint,
    held: Arc<dyn Holding>,
    kept: PathBuf,
    clock: Arc<dyn Clock>,
    mirror: Option<String>,
    signed: Session<String>,
    signing: Signing,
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
            signed: Session::default(),
            signing: Signing::new(LIMITS),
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
            self.signing.away();
            return false;
        }
        match self.call(Method::Get, ME, None).await {
            Ok(response) => response.is_success(),
            Err(_) => false,
        }
    }

    fn unkept(&self, what: &'static str, why: &Unshared) -> Failure {
        self.endpoint.refused_saying(&[
            Part::Own(what),
            Part::Own(": "),
            Part::Unshared(KEPT_KEY, why),
        ])
    }

    async fn kept(&self) -> Result<Option<Kept>, Failure> {
        let read = async {
            let name = SharedName::new(KEPT_KEY)?;
            Shared::at(&self.kept).read(&name).await
        }
        .await
        .map_err(|why: Unshared| self.unkept(UNREAD, &why))?;
        let Some(read) = read else {
            return Ok(None);
        };
        serde_json::from_slice::<Kept>(&read)
            .ok()
            .filter(|kept| !kept.key.is_empty())
            .map(Some)
            .ok_or_else(|| self.endpoint.refused_itself(MISWRITTEN))
    }

    async fn keep(&self, kept: &Kept) -> Result<(), Failure> {
        let written = json!({ "key": kept.key, "made_with": kept.made_with });
        async {
            let name = SharedName::new(KEPT_KEY)?;
            Shared::at(&self.kept)
                .write(&name, written.to_string().into_bytes(), KEPT_MODE)
                .await
        }
        .await
        .map_err(|why: Unshared| self.unkept(UNKEPT, &why))
    }

    async fn unkeyed(&self, path: &str) -> Result<Response, Failure> {
        self.endpoint
            .send(&Self::asked(
                &self.endpoint,
                Method::Get,
                path,
                None,
                Vec::new(),
            ))
            .await
    }

    async fn handed(&self, path: &str, account: &Value) -> Result<Response, Failure> {
        self.endpoint
            .hand(&Self::asked(
                &self.endpoint,
                Method::Post,
                path,
                Some(account),
                Vec::new(),
            ))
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

    /// Make DroppedNeedle's first run as the adapter's administrator with `password` where
    /// nobody has, or sign in as it, point DroppedNeedle at the MusicBrainz mirror where the
    /// adapter was given one, have it make a key with full access, keep that key, and have
    /// each other key made for this adapter revoked.
    async fn established(&self, password: &str) -> Result<String, Failure> {
        let status: SetupStatus = {
            let response = self.unkeyed(SETUP_STATUS).await?;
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
                return Err(self.endpoint.refused_itself(ASKS_FOR_A_CODE));
            }
            let response = self.handed(SETUP, &signing).await?;
            if response.is_success() {
                self.signing.given(&[ACTING_AS, password]);
            }
            response
        } else {
            let response = self
                .signing
                .presenting(&[ACTING_AS, password], self.handed(LOGIN, &signing), judged)
                .await
                .unwrap_or_else(|held| Err(self.endpoint.held(held)))?;
            if response.status == REFUSED_SIGN_IN {
                return Err(self.endpoint.refused_itself(SIGNED_IN_ELSEWHERE));
            }
            response
        };
        let session: SignedIn = self
            .endpoint
            .decode(&response, "DroppedNeedle's session could not be read")?;
        let Some(session) = session.token.filter(|token| !token.is_empty()) else {
            return Err(self
                .endpoint
                .refused_itself("DroppedNeedle gave no session"));
        };
        let bearer = (AUTHORIZATION.to_owned(), format!("Bearer {session}"));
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
                    vec![bearer.clone()],
                ))
                .await?;
            self.endpoint.expect_success(&pointed)?;
        }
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
        let made: Made = self
            .endpoint
            .decode(&made, "the key DroppedNeedle made could not be read")?;
        if made.token.is_empty() {
            return Err(self.endpoint.refused_itself("DroppedNeedle made no key"));
        }
        let kept = Kept {
            made_with: made_with(&made.token, password),
            key: made.token,
        };
        self.keep(&kept).await?;
        self.revoked_but(&made.key.id, &bearer).await?;
        Ok(kept.key)
    }

    /// Have DroppedNeedle revoke each key made for this adapter but the one `id` names.
    async fn revoked_but(&self, id: &str, bearer: &(String, String)) -> Result<(), Failure> {
        let listed = self
            .endpoint
            .send(&Self::asked(
                &self.endpoint,
                Method::Get,
                API_KEYS,
                None,
                vec![bearer.clone()],
            ))
            .await?;
        let listed: Keys = self
            .endpoint
            .decode(&listed, "the keys DroppedNeedle holds could not be read")?;
        for stale in listed
            .keys
            .iter()
            .filter(|key| key.is_ours() && key.id != id)
        {
            let revoked = self
                .endpoint
                .send(&Self::asked(
                    &self.endpoint,
                    Method::Delete,
                    &format!("{API_KEYS}/{}", stale.id),
                    None,
                    vec![bearer.clone()],
                ))
                .await?;
            if revoked.status != GONE {
                self.endpoint.expect_success(&revoked)?;
            }
        }
        Ok(())
    }

    /// The key made with the password held now, made where none was.
    async fn key(&self) -> Result<String, Failure> {
        let password = self
            .held
            .key()
            .map_err(|_| self.endpoint.refused_itself(NO_PASSWORD))?;
        self.signed
            .open(&[ACTING_AS, &password], None, async {
                match self.kept().await? {
                    Some(kept) if kept.made_with == made_with(&kept.key, &password) => Ok(kept.key),
                    _ => self.established(&password).await,
                }
            })
            .await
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

fn unsupported(detail: &'static str) -> Failure {
    Failure::Unsupported {
        service: SERVICE.to_owned(),
        detail: own(detail),
        behind: None,
    }
}

#[cfg(test)]
pub(crate) mod testing;

#[cfg(test)]
mod tests;
