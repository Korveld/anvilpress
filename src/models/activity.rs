use std::net::IpAddr;

use laravel::auth::policy;
use laravel::model::model;
use laravel::time::Timestamp;

use crate::models::User;

/// One entry of the activity log (`support::activity`): who did what to which thing, and from where. `user_id` is
/// empty for the system (scheduled publishing, emptying the trash, console commands) and for failed sign-ins...
#[model(table = "activity_log")]
pub struct Activity {
    pub id: u64,
    pub user_id: Option<u64>,
    pub user_name: Option<String>,
    /// `{subject}.{verb}`, such as `post.published` or `login.failed`...
    pub action: String,
    pub subject_type: Option<String>,
    pub subject_id: Option<u64>,
    #[default]
    pub subject_label: String,
    /// What else the entry needs, such as the fields that changed or a role before and after; never content or secrets...
    #[default]
    pub details: serde_json::Value,
    pub ip: Option<IpAddr>,
    pub user_agent: Option<String>,
    #[default]
    pub created_at: Timestamp,
}

/// The log shows every user's sign-ins and changes to accounts, so only admins read it...
pub struct ActivityPolicy;

#[policy]
impl ActivityPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin()
    }
}
