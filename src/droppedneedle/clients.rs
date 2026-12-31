//! DroppedNeedle's download clients: the one `SABnzbd` and the one `NZBGet` its settings
//! hold, each answering by the protocol it is spoken to in. New downloads go to `SABnzbd`
//! where it is set and on, else to `NZBGet`; DroppedNeedle downloads no torrents.

use lemonfiber_adapter_kit::presented;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{
    Category, ClientProbe, Credential, DownloadClient, Failure, RegisteredClient,
};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::{unsupported, DroppedNeedle};

const CLIENTS: &str = "/api/v3/settings/download-clients";

const TEST: &str = "test";

const URL: &str = "url";

const ENABLED: &str = "enabled";

const USERNAME: &str = "username";

/// The field DroppedNeedle reads a client's completed downloads from.
const DOWNLOADS_MOUNT: &str = "downloads_mount";

/// The field DroppedNeedle names a client's category by, the one field of a client it lets
/// be set alone.
const CATEGORY: &str = "category";

/// How a curator's own name for its category field ends.
const CATEGORY_SUFFIX: &str = "Category";

const HTTP: &str = "http://";

const HTTPS: &str = "https://";

const HTTP_PORT: u16 = 80;

const HTTPS_PORT: u16 = 443;

/// One of the two download clients DroppedNeedle's settings hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Sabnzbd,
    Nzbget,
}

const DOWNLOADS_THROUGH: &str =
    "DroppedNeedle downloads from Usenet alone, through SABnzbd or NZBGet";

const NOT_HANDED_THE_FOLDER: &str = "DroppedNeedle imports what a download client finished from \
     the folder its downloads complete into, which a newer lemonfiber hands it";

const NO_SUCH_CLIENT: &str = "DroppedNeedle holds no such download client";

const SETS_CATEGORY_ALONE: &str = "DroppedNeedle sets only the category of a download client";

impl Slot {
    const ALL: [Self; 2] = [Self::Sabnzbd, Self::Nzbget];

    const fn id(self) -> &'static str {
        match self {
            Self::Sabnzbd => "sabnzbd",
            Self::Nzbget => "nzbget",
        }
    }

    fn named(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.id() == id)
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Sabnzbd => "SABnzbd",
            Self::Nzbget => "NZBGet",
        }
    }

    const fn secret(self) -> &'static str {
        match self {
            Self::Sabnzbd => "api_key",
            Self::Nzbget => "password",
        }
    }

    /// What is said of a client handed over with another credential than it signs in with.
    const fn signs_in(self) -> &'static str {
        match self {
            Self::Sabnzbd => "DroppedNeedle signs in to SABnzbd with an API key alone",
            Self::Nzbget => "DroppedNeedle signs in to NZBGet with a username and password alone",
        }
    }

    /// The category DroppedNeedle files under where none is named.
    const fn unfiled(self) -> &'static str {
        match self {
            Self::Sabnzbd => "*",
            Self::Nzbget => "",
        }
    }

    fn settings(self) -> String {
        format!("{CLIENTS}/{}", self.id())
    }

    fn tested(self) -> String {
        format!("{}/{TEST}", self.settings())
    }
}

/// What DroppedNeedle answers a test of one client.
#[derive(Deserialize)]
struct Tested {
    #[serde(default)]
    valid: bool,
    #[serde(default)]
    message: String,
}

/// The host and port `url` reaches, its port the scheme's own where it names none. A URL
/// DroppedNeedle holds always starts with its scheme.
fn reached(url: &str) -> Option<(String, u16)> {
    let (rest, own) = url
        .strip_prefix(HTTPS)
        .map(|rest| (rest, HTTPS_PORT))
        .or_else(|| url.strip_prefix(HTTP).map(|rest| (rest, HTTP_PORT)))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let (host, port) = match authority
        .rsplit_once(':')
        .filter(|(_, port)| !port.ends_with(']'))
    {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (authority, own),
    };
    Some((host.to_owned(), port)).filter(|(host, _)| !host.is_empty())
}

fn text<'a>(settings: &'a Map<String, Value>, field: &str) -> &'a str {
    settings
        .get(field)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// The slot `client` is held in and the settings that hold it there.
fn told(client: &DownloadClient) -> Result<(Slot, Map<String, Value>), Failure> {
    let protocol = &client.protocol.0;
    let Some(slot) = Slot::named(protocol) else {
        return Err(unsupported(DOWNLOADS_THROUGH));
    };
    let mut told = Map::new();
    match (slot, &client.credential) {
        (Slot::Sabnzbd, Credential::ApiKey(key)) => {
            told.insert(slot.secret().to_owned(), json!(key));
        }
        (Slot::Nzbget, Credential::UserPass { username, password }) => {
            told.insert(USERNAME.to_owned(), json!(username));
            told.insert(slot.secret().to_owned(), json!(password));
        }
        _ => return Err(unsupported(slot.signs_in())),
    }
    told.insert(
        URL.to_owned(),
        json!(format!("{HTTP}{}:{}", client.host, client.port)),
    );
    let Some(completed) = client
        .completed
        .as_deref()
        .filter(|folder| !folder.is_empty())
    else {
        return Err(unsupported(NOT_HANDED_THE_FOLDER));
    };
    told.insert(CATEGORY.to_owned(), json!(client.category.value));
    told.insert(DOWNLOADS_MOUNT.to_owned(), json!(completed));
    told.insert(ENABLED.to_owned(), json!(true));
    Ok((slot, told))
}

impl DroppedNeedle {
    async fn slot_settings(&self, slot: Slot) -> Result<Map<String, Value>, Failure> {
        let settings: Map<String, Value> = self
            .read(
                &slot.settings(),
                &format!("DroppedNeedle's {} settings could not be read", slot.name()),
            )
            .await?;
        presented(text(&settings, slot.secret()));
        Ok(settings)
    }

    /// `slot`'s settings, where DroppedNeedle holds a client there.
    async fn held_in(&self, slot: Slot) -> Result<Option<Map<String, Value>>, Failure> {
        let settings = self.slot_settings(slot).await?;
        Ok(Some(settings).filter(|settings| !text(settings, URL).is_empty()))
    }

    async fn save(&self, slot: Slot, settings: Map<String, Value>) -> Result<(), Failure> {
        self.write(
            Method::Put,
            &slot.settings(),
            Some(&Value::Object(settings)),
        )
        .await
    }

    /// `slot`'s settings, with each of `changed` set over what it held.
    async fn changed(&self, slot: Slot, changed: Map<String, Value>) -> Result<(), Failure> {
        let mut settings = self.slot_settings(slot).await?;
        settings.extend(changed);
        self.save(slot, settings).await
    }

    fn slot(&self, id: &str) -> Result<Slot, Failure> {
        Slot::named(id).ok_or_else(|| self.endpoint.refused_itself(NO_SUCH_CLIENT))
    }

    pub(super) async fn register(&self, client: &DownloadClient) -> Result<(), Failure> {
        let (slot, told) = told(client)?;
        self.changed(slot, told).await
    }

    pub(super) async fn update(&self, id: &str, client: &DownloadClient) -> Result<(), Failure> {
        let held = self.slot(id)?;
        let (slot, told) = told(client)?;
        if slot != held {
            return Err(self.endpoint.refused_in_parts(&[
                "DroppedNeedle holds its ",
                slot.name(),
                " client as ",
                slot.id(),
                " alone",
            ]));
        }
        self.changed(slot, told).await
    }

    pub(super) async fn set_field(
        &self,
        id: &str,
        field: &str,
        value: Option<&str>,
    ) -> Result<(), Failure> {
        let slot = self.slot(id)?;
        if field != CATEGORY && !field.ends_with(CATEGORY_SUFFIX) {
            return Err(unsupported(SETS_CATEGORY_ALONE));
        }
        let Some(mut settings) = self.held_in(slot).await? else {
            return Err(self.endpoint.refused_in_parts(&[
                "DroppedNeedle holds no ",
                slot.name(),
                " to set the category of",
            ]));
        };
        settings.insert(CATEGORY.to_owned(), json!(value.unwrap_or(slot.unfiled())));
        self.save(slot, settings).await
    }

    pub(super) async fn forget(&self, id: &str) -> Result<(), Failure> {
        let Some(slot) = Slot::named(id) else {
            return Ok(());
        };
        self.changed(
            slot,
            Map::from_iter([
                (URL.to_owned(), json!("")),
                (slot.secret().to_owned(), json!("")),
                (ENABLED.to_owned(), json!(false)),
            ]),
        )
        .await
    }

    pub(super) async fn held_clients(&self) -> Result<Vec<RegisteredClient>, Failure> {
        let mut held = Vec::new();
        for slot in Slot::ALL {
            let Some(settings) = self.held_in(slot).await? else {
                continue;
            };
            if let Some((host, port)) = reached(text(&settings, URL)) {
                held.push(RegisteredClient {
                    id: slot.id().to_owned(),
                    host,
                    port,
                    category: Some(Category {
                        field: CATEGORY.to_owned(),
                        value: text(&settings, CATEGORY).to_owned(),
                    }),
                    completed: Some(text(&settings, DOWNLOADS_MOUNT))
                        .filter(|folder| !folder.is_empty())
                        .map(str::to_owned),
                });
            }
        }
        Ok(held)
    }

    pub(super) async fn test_clients(&self) -> Result<Vec<ClientProbe>, Failure> {
        let mut probes = Vec::new();
        for slot in Slot::ALL {
            let Some(settings) = self.held_in(slot).await? else {
                continue;
            };
            let tested: Tested = self
                .written(
                    Method::Post,
                    &slot.tested(),
                    &Value::Object(settings),
                    &format!(
                        "DroppedNeedle's test of its {} could not be read",
                        slot.name()
                    ),
                )
                .await?;
            let said = tested.message.trim();
            probes.push(ClientProbe {
                id: slot.id().to_owned(),
                reachable: tested.valid,
                detail: (!tested.valid && !said.is_empty())
                    .then(|| lemonfiber_error::withheld::withheld_text(said)),
            });
        }
        Ok(probes)
    }
}

#[cfg(test)]
mod tests;
