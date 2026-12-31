//! Where the files of albums the library holds are. DroppedNeedle names a file's library folder
//! and its path in it in one place, the plan of what organizing the album would change, so that
//! plan is made for these albums, read and discarded, and never applied.

use std::time::Duration;

use lemonfiber_adapter_kit::endpoint::form_encoded;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::Failure;
use serde_json::json;

use super::super::wire::{Managed, Plan, Planned, Planning, Roots, READY, UNFINISHED};
use super::super::DroppedNeedle;
use super::{LIBRARY, NOT_SAID};

const MANAGEMENT: &str = "/api/v3/settings/library-management";

const PLANS: &str = "/api/v3/library/management/previews";

/// How many files one read of a plan asks for: DroppedNeedle's most.
const PLAN_PAGE: &str = "200";

/// How often a plan is looked at before the files are said not to be known.
const LOOKS: usize = 20;

/// How long one look waits for the next.
const BETWEEN_LOOKS: Duration = Duration::from_millis(400);

const TOO_SLOW: &str =
    "it did not say in time where the files of what it holds are; try again in a moment";

const NO_PLAN: &str = "where the files of what the library holds are could not be read";

impl DroppedNeedle {
    /// The path of each file of `albums`, each by DroppedNeedle's own id, as DroppedNeedle sees
    /// it.
    pub(super) async fn filed(&self, albums: &[String]) -> Result<Vec<String>, Failure> {
        let library: Roots = self
            .read(LIBRARY, "DroppedNeedle's library folders could not be read")
            .await?;
        let managed: Managed = self
            .read(
                MANAGEMENT,
                "how DroppedNeedle organizes its library could not be read",
            )
            .await?;
        let made: Planning = self
            .written(
                Method::Post,
                PLANS,
                &json!({
                    "selection": { "kind": "albums", "ids": albums },
                    "expected_settings_revision": managed.settings_revision,
                    "expected_policy_revision": library.policy_revision,
                    "include_organized": true,
                }),
                NO_PLAN,
            )
            .await?;
        let ready = self.planned(&made.job_id).await?;
        let files = self.named_in(&made.job_id, &library).await;
        let _ = self
            .write(
                Method::Post,
                &format!("{PLANS}/{}/discard", made.job_id),
                Some(&json!({ "expected_operation_row_revision": ready.operation_row_revision })),
            )
            .await;
        files
    }

    /// The plan `job` names once it is ready.
    async fn planned(&self, job: &str) -> Result<Planning, Failure> {
        for look in 1..=LOOKS {
            let plan: Planning = self.read(&format!("{PLANS}/{job}"), NO_PLAN).await?;
            if plan.phase == READY {
                return Ok(plan);
            }
            if !UNFINISHED.contains(&plan.state.as_str()) {
                return Err(self.endpoint.refused_itself(NOT_SAID));
            }
            if look < LOOKS {
                tokio::time::sleep(BETWEEN_LOOKS).await;
            }
        }
        Err(self.endpoint.refused_itself(TOO_SLOW))
    }

    /// Every file the plan `job` names, beneath its folder of `library`, or a refusal where it
    /// leaves one open or names none.
    async fn named_in(&self, job: &str, library: &Roots) -> Result<Vec<String>, Failure> {
        let mut files = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let mut query = vec![("limit", PLAN_PAGE)];
            if let Some(cursor) = &cursor {
                query.push(("cursor", cursor.as_str()));
            }
            let page: Plan = self
                .read(
                    &format!("{PLANS}/{job}/items?{}", form_encoded(&query)),
                    NO_PLAN,
                )
                .await?;
            for one in &page.items {
                files.push(
                    whole(one, library).ok_or_else(|| self.endpoint.refused_itself(NOT_SAID))?,
                );
            }
            match page.next_cursor {
                Some(next) if cursor.as_ref() != Some(&next) => cursor = Some(next),
                Some(_) => return Err(self.endpoint.refused_itself(NOT_SAID)),
                None => break,
            }
        }
        if files.is_empty() {
            return Err(self.endpoint.refused_itself(NOT_SAID));
        }
        Ok(files)
    }
}

/// The whole path of `file`, where its folder is one of `library` and its path stays in it.
fn whole(file: &Planned, library: &Roots) -> Option<String> {
    let folder = file.source_root_id.as_deref()?;
    let beneath = file.source_relative_path.as_deref()?;
    let root = library
        .library_roots
        .iter()
        .find(|root| root.id == folder)?;
    let stays = beneath
        .split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..");
    (stays && !root.path.is_empty())
        .then(|| format!("{}/{beneath}", root.path.trim_end_matches('/')))
}

#[cfg(test)]
mod tests;
