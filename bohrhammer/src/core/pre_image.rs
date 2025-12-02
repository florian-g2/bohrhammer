use crate::core::challenge::Challenge;

pub const NONCE_SIZE: usize = 16;
pub const ADDRESS_SIZE: usize = 103;
pub const CHALLENGE_ID_SIZE: usize = 8;
pub const DIFFICULTY_HEX_SIZE: usize = 8;
pub const NO_PRE_MINE_SIZE: usize = 64;
pub const NO_PRE_MINE_HOUR_SIZE: usize = 9;
pub const LATEST_SUBMISSION_SIZE: usize = 24;

pub const TOTAL_PRE_IMAGE_SIZE: usize = NONCE_SIZE + ADDRESS_SIZE + CHALLENGE_ID_SIZE + DIFFICULTY_HEX_SIZE + NO_PRE_MINE_SIZE + LATEST_SUBMISSION_SIZE + NO_PRE_MINE_HOUR_SIZE;


#[derive(Clone)]
pub struct PreImage(pub [u8; TOTAL_PRE_IMAGE_SIZE]);

impl PreImage {
    pub fn new(challenge: &Challenge, addr: &str) -> Self {
        let mut cursor = NONCE_SIZE;
        let mut memory = [0u8; TOTAL_PRE_IMAGE_SIZE];

        memory[cursor..cursor + ADDRESS_SIZE].copy_from_slice(addr.as_bytes());
        cursor += ADDRESS_SIZE;

        memory[cursor..cursor + CHALLENGE_ID_SIZE].copy_from_slice(challenge.id.as_bytes());
        cursor += CHALLENGE_ID_SIZE;

        memory[cursor..cursor + DIFFICULTY_HEX_SIZE].copy_from_slice(challenge.difficulty_hex.as_bytes());
        cursor += DIFFICULTY_HEX_SIZE;

        memory[cursor..cursor + NO_PRE_MINE_SIZE].copy_from_slice(challenge.no_pre_mine.as_bytes());
        cursor += NO_PRE_MINE_SIZE;

        memory[cursor..cursor + LATEST_SUBMISSION_SIZE].copy_from_slice(challenge.latest_submission.as_bytes());
        cursor += LATEST_SUBMISSION_SIZE;

        memory[cursor..cursor + NO_PRE_MINE_HOUR_SIZE].copy_from_slice(challenge.no_pre_mine_hour.as_bytes());
        cursor += NO_PRE_MINE_HOUR_SIZE;

        assert_eq!(cursor, TOTAL_PRE_IMAGE_SIZE);

        PreImage(memory)
    }

    #[inline(always)]
    pub fn write_nonce(&mut self, nonce: &[u8]) {
        self.0[0..NONCE_SIZE].copy_from_slice(nonce);
    }

    #[inline(always)]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    #[inline(always)]
    pub fn address(&self) -> &str {
        let start = NONCE_SIZE;
        let end = start + ADDRESS_SIZE;
        std::str::from_utf8(&self.0[start..end]).unwrap()
    }

    #[inline(always)]
    pub fn challenge_id(&self) -> &str {
        let start = NONCE_SIZE + ADDRESS_SIZE;
        let end = start + CHALLENGE_ID_SIZE;
        std::str::from_utf8(&self.0[start..end]).unwrap()
    }
}