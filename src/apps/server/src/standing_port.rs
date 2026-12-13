//! Wires a member's gamification standing into the port website owns (ADR 0050).
//!
//! Points are rows of `score` and badges are rows of `goal_award`. Website
//! does not read those tables. This host answers the port once, when it
//! mounts the modules, and a second answer is ignored.

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;

use xlarge_module_website::standing::{Standing, StandingBook};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

struct Gamification;

fn text(row: &serde_json::Value, field: &str) -> Option<String> {
    match row.get(field) {
        Some(serde_json::Value::String(text)) => Some(text.clone()),
        Some(serde_json::Value::Null) | None => None,
        Some(other) => Some(other.to_string()),
    }
}

fn whole(value: &serde_json::Value) -> i64 {
    match value {
        serde_json::Value::Number(number) => number.as_i64().unwrap_or(0),
        serde_json::Value::String(text) => text.parse().unwrap_or(0),
        _ => 0,
    }
}

impl StandingBook for Gamification {
    fn of<'a>(
        &'a self,
        handle: &'a Handle,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Standing>> + Send + 'a>> {
        Box::pin(async move {
            let person = id.to_string();
            let mut joined = handle
                .conn()
                .query(
                    "SELECT type::string(created_at) AS created_at
                     FROM type::record('app_user', $id)",
                )
                .bind(("id", person.clone()))
                .await
                .map_err(AppError::from)?;
            let row: Option<serde_json::Value> = joined.take(0).map_err(AppError::from)?;
            let joined = row
                .and_then(|row| text(&row, "created_at"))
                .unwrap_or_default();
            let mut scores = handle
                .conn()
                .query(
                    "SELECT VALUE value FROM score
                     WHERE person = type::record('app_user', $id)",
                )
                .bind(("id", person.clone()))
                .await
                .map_err(AppError::from)?;
            let scores: Vec<serde_json::Value> = scores.take(0).map_err(AppError::from)?;
            let points = scores.iter().map(whole).sum();
            let mut awards = handle
                .conn()
                .query(
                    "SELECT VALUE name FROM goal_award
                     WHERE person = type::record('app_user', $id)",
                )
                .bind(("id", person))
                .await
                .map_err(AppError::from)?;
            let awards: Vec<serde_json::Value> = awards.take(0).map_err(AppError::from)?;
            let badges: Vec<String> = awards
                .iter()
                .filter_map(|row| match row {
                    serde_json::Value::String(text) => Some(text.clone()),
                    _ => None,
                })
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            Ok(Standing {
                joined,
                points,
                badges,
            })
        })
    }
}

static BOOK: Gamification = Gamification;

/// The host calls this from `registry`, once, when it mounts the modules.
pub fn wire() {
    xlarge_module_website::standing::wire(&BOOK);
}

#[cfg(test)]
mod tests {
    use xlarge_module_website::profile::{self, ProfileSet};
    use xlarge_platform::clock::Clock;
    use xlarge_platform::db::{Db, TenantId};
    use xlarge_platform::identity::{self, NewUser, Role};
    use xlarge_platform::tenant;

    #[tokio::test]
    async fn points_are_the_scores_and_badges_are_the_awards() {
        super::wire();
        let db = Db::in_memory()
            .await
            .expect("a database")
            .with_clock(Clock::fixed("2026-03-01T09:00:00Z").expect("an instant"));
        tenant::create(
            &db,
            tenant::NewTenant {
                key: "acme".into(),
                name: "Acme".into(),
                timezone: None,
                base_currency: None,
                state: None,
            },
        )
        .await
        .expect("a tenant");
        let handle = db
            .tenant(&TenantId::parse("acme").expect("acme"))
            .await
            .expect("a handle");
        identity::migrate(&handle).await.expect("identity");
        xlarge_module_website::migrate(&handle)
            .await
            .expect("website");
        let user = identity::create_user(
            &handle,
            NewUser {
                email: "ada@example.com".into(),
                name: "Ada".into(),
                role: Role::Owner,
                password: Some("a long enough password".into()),
            },
        )
        .await
        .expect("a member")
        .id;
        let goal = xlarge_platform::ids::new_id();
        let badge = xlarge_platform::ids::new_id();
        let first = xlarge_platform::ids::new_id();
        let second = xlarge_platform::ids::new_id();
        handle
            .conn()
            .query(
                "CREATE type::record('goal', $goal) SET
                     name = 'Answers', model = 'forum_answer', measure = 'count',
                     who_field = 'author', target = 1;
                 CREATE type::record('goal_badge', $badge) SET name = 'Helper';
                 CREATE type::record('challenge', $first) SET
                     name = 'Spring', goal = type::record('goal', $goal),
                     starts = '2026-01-01', ends = '2026-06-30',
                     earned = type::record('goal_badge', $badge);
                 CREATE type::record('challenge', $second) SET
                     name = 'Autumn', goal = type::record('goal', $goal),
                     starts = '2026-07-01', ends = '2026-12-31',
                     earned = type::record('goal_badge', $badge);
                 CREATE score SET
                     challenge = type::record('challenge', $first),
                     person = type::record('app_user', $user), value = 12;
                 CREATE score SET
                     challenge = type::record('challenge', $second),
                     person = type::record('app_user', $user), value = 5;
                 CREATE goal_award SET
                     earned = type::record('goal_badge', $badge), name = 'Helper',
                     person = type::record('app_user', $user),
                     challenge = type::record('challenge', $first), at = time::now();
                 CREATE goal_award SET
                     earned = type::record('goal_badge', $badge), name = 'Guide',
                     person = type::record('app_user', $user),
                     challenge = type::record('challenge', $second), at = time::now();",
            )
            .bind(("goal", goal))
            .bind(("badge", badge))
            .bind(("first", first))
            .bind(("second", second))
            .bind(("user", user.clone()))
            .await
            .expect("standing rows")
            .check()
            .expect("standing rows hold");
        let standing = xlarge_module_website::standing::of(&handle, &user)
            .await
            .expect("standing");
        assert_eq!(standing.points, 17);
        assert_eq!(
            standing.badges,
            vec!["Guide".to_string(), "Helper".to_string()]
        );
        assert!(standing.joined.len() >= 11, "{}", standing.joined);
        profile::set(
            &handle,
            &user,
            ProfileSet {
                published: false,
                picture: None,
                version: None,
            },
        )
        .await
        .expect("off");
        assert!(profile::open(&handle, &user).await.expect("read").is_none());
        profile::set(
            &handle,
            &user,
            ProfileSet {
                published: true,
                picture: None,
                version: Some(1),
            },
        )
        .await
        .expect("on");
        let shown = profile::open(&handle, &user)
            .await
            .expect("read")
            .expect("on");
        assert_eq!(shown.name, "Ada");
        assert_eq!(shown.points, 17);
        assert_eq!(shown.joined, standing.joined[..10]);
    }
}
