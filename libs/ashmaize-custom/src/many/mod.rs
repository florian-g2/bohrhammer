use crate::many::vm_base_many::VmBaseMany;
use crate::{Rom, INSTR_SIZE, N_LANES};

pub mod hprime;
pub mod vm_custom;
pub mod vm_many;
pub mod vm_base_many;

pub const REGS_BITS: usize = 5;
pub const NB_REGS: usize = 1 << REGS_BITS;
pub const NB_INSTRS: usize = 256;

pub const REGS_INDEX_MASK: u8 = NB_REGS as u8 - 1;

pub const DIGEST_INIT_SIZE: usize = 64;
pub const REGS_CONTENT_SIZE: usize = REGISTER_SIZE * NB_REGS;

pub type Register = u64;

pub const REGISTER_SIZE: usize = size_of::<Register>();


const NONCE_SIZE: usize = 16;
const ADDRESS_SIZE: usize = 103;
const CHALLENGE_ID_SIZE: usize = 8;
const DIFFICULTY_HEX_SIZE: usize = 8;
const NO_PRE_MINE_SIZE: usize = 64;
const NO_PRE_MINE_HOUR_SIZE: usize = 9;
const LATEST_SUBMISSION_SIZE: usize = 24;

pub const TOTAL_PRE_IMAGE_SIZE: usize = NONCE_SIZE + ADDRESS_SIZE + CHALLENGE_ID_SIZE + DIFFICULTY_HEX_SIZE + NO_PRE_MINE_SIZE + LATEST_SUBMISSION_SIZE + NO_PRE_MINE_HOUR_SIZE;

pub const INIT_BUFFER_INPUT_SIZE: usize = 64 + TOTAL_PRE_IMAGE_SIZE;
pub const INIT_BUFFER_SIZE: usize = REGS_CONTENT_SIZE + 3 * DIGEST_INIT_SIZE;

pub const INSTRUCTIONS_SIZE: usize = NB_INSTRS * INSTR_SIZE;
pub const SEED_SIZE: usize = 64;


pub fn hash_many(rom: &Rom, vm_base: &mut VmBaseMany, salts: [&[u8]; N_LANES]) -> [[u8; 64]; N_LANES] {
    let mut vm = vm_base.build_vms(salts);
    for _ in 0..8 {
        vm.execute(rom);
    }

    vm.finalize()
}

#[cfg(test)]
mod tests {
    use crate::many::vm_base_many::VmBaseMany;
    use crate::many::TOTAL_PRE_IMAGE_SIZE;
    use crate::{Rom, RomGenerationType, N_LANES};
    use std::hint::black_box;

    fn rom() -> Rom {
        let generation_type = RomGenerationType::TwoStep {
            pre_size: 16 * 1024,
            mixing_numbers: 4,
        };
        let size = 1024;

        let key = b"1234";
        Rom::new(key.as_slice(), generation_type, size)
    }

    #[test]
    pub fn hash_many_new() {
        let rom = rom();

        let mut salt = [0u8; TOTAL_PRE_IMAGE_SIZE];
        for i in 0..TOTAL_PRE_IMAGE_SIZE {
            salt[i] = i as u8;
        }

        let mut vm_many_base = VmBaseMany::new();
        vm_many_base.update_rom_digest(&rom.digest);

        let salts: [&[u8]; N_LANES] = std::array::from_fn(|_| salt.as_ref());

        let start = std::time::Instant::now();
        black_box(for _ in 0..1024 {
            let _ = super::hash_many(&rom, &mut vm_many_base, salts);
        });

        let micros = start.elapsed().as_micros();
        println!("(ours) Exec: {}us", micros / (1024 * N_LANES) as u128);
    }

    #[test]
    pub fn hash_many_compliant() {
        let rom = rom();

        let mut salts = [[0u8; TOTAL_PRE_IMAGE_SIZE]; N_LANES];
        for salt in &mut salts {
            rand::fill(salt);
        }

        let mut spec_hashes = [const { Option::<String>::None }; N_LANES];
        {
            let rom: &ashmaize_git::Rom = unsafe { std::mem::transmute(&rom) };
            for (i, salt) in salts.iter().enumerate() {
                let hash = ashmaize_git::hash(salt, rom, 8, 256);
                let hash_hex = hex::encode(hash);
                println!("(spec, lane {}) {}", i + 1, hash_hex);

                spec_hashes[i].replace(hash_hex);
            }
        }
        println!();

        {
            let mut vm_many_base = VmBaseMany::new();
            vm_many_base.update_rom_digest(&rom.digest);

            let salts: [&[u8]; N_LANES] = std::array::from_fn(|i| salts[i].as_ref());

            let hashes = super::hash_many(&rom, &mut vm_many_base, salts);

            for (lane, hash) in hashes.iter().enumerate() {
                let hash_hex = hex::encode(hash);
                println!("(ours, lane {}) {}", lane + 1, hash_hex);

                assert_eq!(&hash_hex, spec_hashes[lane].as_ref().unwrap());
            }
        }
    }
}