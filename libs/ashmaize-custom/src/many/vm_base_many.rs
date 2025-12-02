use crate::many::hprime::{HprimeMany, HprimePair};
use crate::many::vm_custom::{DeferredHashInstruction, Program, VmCustom};
use crate::many::{Register, DIGEST_INIT_SIZE, NB_INSTRS, NB_REGS, REGISTER_SIZE, REGS_CONTENT_SIZE, TOTAL_PRE_IMAGE_SIZE};
use crate::many::{INIT_BUFFER_INPUT_SIZE, INIT_BUFFER_SIZE};
use crate::rom::{RomDigest, DATASET_ACCESS_SIZE};
use crate::{INSTR_SIZE, N_LANES};
use blake2b_simd::{Hash, Params};
use crate::many::vm_many::VmMany;

pub struct VmBase {
    pub init_buffer: [u8; REGS_CONTENT_SIZE + 3 * DIGEST_INIT_SIZE],
    pub init_buffer_input: [u8; 64 + TOTAL_PRE_IMAGE_SIZE], // rom digest + salt
    pub regs: [Register; NB_REGS],
    pub mixing_buffer: [u8; NB_REGS * REGISTER_SIZE * 32],
    pub mem_digest_mem: [u8; DIGEST_INIT_SIZE + DATASET_ACCESS_SIZE * NB_INSTRS],
}

impl VmBase {
    pub fn new() -> VmBase {
        Self {
            init_buffer: [0; REGS_CONTENT_SIZE + 3 * DIGEST_INIT_SIZE],
            init_buffer_input: [0; 64 + TOTAL_PRE_IMAGE_SIZE],
            regs: [0; NB_REGS],
            mixing_buffer: [0; NB_REGS * REGISTER_SIZE * 32],
            mem_digest_mem: [0; DIGEST_INIT_SIZE + DATASET_ACCESS_SIZE * NB_INSTRS],
        }
    }
}

pub struct VmBaseMany {
    bases: [VmBase; N_LANES],
    init_buffer_primer: HprimeMany<INIT_BUFFER_INPUT_SIZE, { INIT_BUFFER_INPUT_SIZE + 4 }, INIT_BUFFER_SIZE>,
    deferred_instructions: [DeferredHashInstruction; N_LANES]
}

impl VmBaseMany {
    pub fn new() -> Self {
        Self {
            bases: core::array::from_fn(|_| VmBase::new()),
            init_buffer_primer: HprimeMany::new(),

            deferred_instructions: [const { DeferredHashInstruction::default() }; N_LANES]
        }
    }

    pub fn update_rom_digest(&mut self, rom_digest: &RomDigest) {
        for base in self.bases.iter_mut() {
            base.init_buffer_input[0..64].copy_from_slice(&rom_digest.0);
        }
    }

    pub fn build_vms(&'_ mut self, salt: [&[u8]; N_LANES]) -> VmMany<'_> {
        for (base, salt) in self.bases.iter_mut().zip(salt.into_iter()) {
            base.init_buffer_input[64..].copy_from_slice(salt);
        }

        let pairs: [HprimePair<'_, INIT_BUFFER_INPUT_SIZE, INIT_BUFFER_SIZE>; N_LANES] = {
            let mut iterator = self.bases.iter_mut(); // yields N disjoint &mut VmBase
            core::array::from_fn(|_| {
                let base = unsafe { iterator.next().unwrap_unchecked() }; // exactly N times, so this is safe
                HprimePair {
                    input:  &base.init_buffer_input,
                    output: &mut base.init_buffer,
                }
            })
        };

        self.init_buffer_primer.run(pairs);

        let mut params = Params::new();
        params.hash_length(64);

        let vms: [VmCustom; N_LANES] = {
            let mut iterator = self.bases.iter_mut();
            core::array::from_fn(|_| {
                let base = unsafe { iterator.next().unwrap_unchecked() };
                let (init_buffer_regs, init_buffer_digests) = unsafe { base.init_buffer.split_at_unchecked(REGS_CONTENT_SIZE) };

                for (reg, reg_bytes) in base.regs.iter_mut().zip(init_buffer_regs.chunks(REGISTER_SIZE)) {
                    *reg = unsafe { u64::from_le_bytes(*<&[u8; 8]>::try_from(reg_bytes).unwrap_unchecked()) };
                }

                let mut digests = init_buffer_digests.chunks(DIGEST_INIT_SIZE);

                let mut prog_digest = params.to_state();
                unsafe { prog_digest.update(digests.next().unwrap_unchecked()); }

                let mem_digest = params.to_state();
                unsafe { base.mem_digest_mem[..DIGEST_INIT_SIZE].copy_from_slice(digests.next().unwrap_unchecked()) };

                let prog_seed = unsafe { Hash::from(*<&[u8; 64]>::try_from(digests.next().unwrap_unchecked()).unwrap_unchecked()) };
                let program = Program { instructions: [0; NB_INSTRS * INSTR_SIZE] };

                VmCustom {
                    instr_idx: 0,
                    done: false,
                    waiting: false,

                    program,
                    regs: &mut base.regs,

                    prog_digest,
                    prog_digest_cursor: 0,

                    mem_digest,
                    mem_digest_mem: &mut base.mem_digest_mem,
                    mem_digest_mem_cursor: DIGEST_INIT_SIZE,
                    mem_digest_value_cached: None,

                    prog_seed,
                    mixing_buffer: &mut base.mixing_buffer,
                    // ip: 0,
                    loop_counter: 0,
                    memory_counter: 0,
                }
            })
        };

        let vm_many = VmMany {
            vms,
            instructions_shuffle_primer: HprimeMany::new(),
            mixing_primer: HprimeMany::new(),
            deferred_instructions: &mut self.deferred_instructions,
        };

        vm_many
    }
}