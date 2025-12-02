use crate::core::challenge::Challenge;

pub fn create_rom(challenge: &Challenge) -> ashmaize::Rom {
    const MB: usize = 1024 * 1024;

    let key = challenge.no_pre_mine.as_bytes();
    let generation_type = ashmaize::RomGenerationType::TwoStep {
        pre_size: 16 * MB,
        mixing_numbers: 4,
    };
    let size = 1024 * MB;

    ashmaize::Rom::new(key, generation_type, size)
}