use anyhow::{bail, Error};
use chrono::{DateTime, TimeZone, Utc};
use rand::Rng;
use serde::Serialize;
use std::fmt::Display;
use std::sync::LazyLock;
use crate::core::pre_image::{NO_PRE_MINE_SIZE};

static SCAVENGER_MINE_START: LazyLock<DateTime<Utc>> = LazyLock::new(|| {
    Utc.with_ymd_and_hms(2025, 10, 29, 0, 0, 0).unwrap()
});

#[derive(Hash, PartialEq, Eq, Clone)]
pub struct ChallengeId {
    pub day: i64,
    pub hour: i64,
}

impl ChallengeId {
    pub fn current() -> Self {
        let now = Utc::now();
        let elapsed = now.signed_duration_since(*SCAVENGER_MINE_START);

        let days = elapsed.num_days();
        let hours = elapsed.num_hours() % 24;

        ChallengeId { day: days, hour: hours }
    }

    pub fn date_time(&self) -> DateTime<Utc> {
        *SCAVENGER_MINE_START + chrono::Duration::days(self.day) + chrono::Duration::hours(self.hour)
    }
}

impl Display for ChallengeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "**D{}C{}", self.day, self.hour)
    }
}

impl Serialize for ChallengeId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&format!("{}", self))
    }
}

#[derive(Serialize, Clone)]
pub struct ChallengeDifficulty(pub String);

impl ChallengeDifficulty {
    pub fn from_hex(difficulty_hex: String) -> Result<ChallengeDifficulty, Error> {
        if difficulty_hex.len() != 8 {
            bail!("Challenge difficulty hex must be 8 characters long, got {}", difficulty_hex.len());
        }

        let _ = hex::decode(&difficulty_hex)?;
        Ok(ChallengeDifficulty(difficulty_hex))
    }
}

#[derive(Serialize)]
pub struct MockChallenge {
    pub challenge_id: ChallengeId,
    pub difficulty: ChallengeDifficulty,
    pub no_pre_mine: String,
    pub no_pre_mine_hour: String,
    pub latest_submission: String,
}

impl MockChallenge {
    pub fn new(rng: &mut impl Rng, challenge_id: ChallengeId, difficulty: ChallengeDifficulty) -> Self {
        let mut no_pre_mine_bytes = [0u8; NO_PRE_MINE_SIZE / 2];
        rng.fill(&mut no_pre_mine_bytes);

        let no_pre_mine = hex::encode(&no_pre_mine_bytes);
        let no_pre_mine_hour = "123456789".to_string();

        let latest_submission = (challenge_id.date_time() + chrono::Duration::hours(24))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);

        MockChallenge {
            challenge_id,
            difficulty,
            no_pre_mine,
            no_pre_mine_hour,
            latest_submission
        }
    }
}