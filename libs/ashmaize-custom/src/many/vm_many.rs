use crate::many::hprime::{HprimeMany, HprimePair, MutRef, MutRefOwned};
use crate::many::vm_custom::{DeferredHashInstruction, StepResult, VmCustom};
use crate::many::{INSTRUCTIONS_SIZE, NB_INSTRS, NB_REGS, REGISTER_SIZE, SEED_SIZE};
use crate::{Rom, N_LANES};
use arrayvec::ArrayVec;
use blake2b_simd::{Hash, Params, State};
use blake2b_simd_custom::many::JobNew;

pub const DEFERRED_INSTRUCTIONS_DEFAULT: [DeferredHashInstruction; 4] = [const { DeferredHashInstruction::default() }; 4];

pub struct VmMany<'a> {
    pub vms: [VmCustom<'a>; N_LANES],
    pub instructions_shuffle_primer: HprimeMany<SEED_SIZE, { SEED_SIZE + 4 }, INSTRUCTIONS_SIZE>,
    pub mixing_primer: HprimeMany<64, { 64 + 4 }, { NB_REGS * REGISTER_SIZE * 32 }>,

    pub deferred_instructions: &'a mut [DeferredHashInstruction; N_LANES]
}

pub fn update_finalize_many<const DATA: usize>(
    closure: impl Fn(usize) -> (State, [u8; DATA])
) -> [Hash; N_LANES] {
    let mut updates = std::array::from_fn::<_, N_LANES, _>(closure);
    let updates_ref = {
        let mut iter = updates.iter_mut();
        std::array::from_fn::<_, N_LANES, _>(|_| {
            let entry = iter.next().unwrap();
            (&mut entry.0, &entry.1)
        })
    };

    blake2b_simd::many::update_many(updates_ref);
    let hashes: [Hash; N_LANES] = std::array::from_fn(|i| updates[i].0.finalize());
    hashes
}


impl VmMany<'_> {
    pub fn shuffle_programs(&mut self) {
        let pairs = {
            let mut iterator = self.vms.iter_mut(); // yields N disjoint &mut VmBase
            core::array::from_fn(|_| {
                let vm = unsafe { iterator.next().unwrap_unchecked() }; // exactly N times, so this is safe
                HprimePair {
                    input:  vm.prog_seed.as_array(),
                    output: &mut vm.program.instructions,
                }
            })
        };

        self.instructions_shuffle_primer.run(pairs);
    }

    pub fn post_instructions(&mut self) {
        // flush digests from memory buffers
        let mut digest_flush = ArrayVec::<(&mut State, &[u8]), { N_LANES * 2 }>::new();
        let mut vms = self.vms.iter_mut();
        for _ in 0..N_LANES {
            let vm = unsafe { vms.next().unwrap_unchecked() };

            let buffer = &vm.program.instructions[vm.prog_digest_cursor..];
            vm.prog_digest_cursor = 0;
            unsafe { digest_flush.push_unchecked((&mut vm.prog_digest, buffer)); }

            let buffer = &vm.mem_digest_mem[..vm.mem_digest_mem_cursor];
            vm.mem_digest_mem_cursor = 0;
            vm.mem_digest_value_cached = None;
            unsafe { digest_flush.push_unchecked((&mut vm.mem_digest, buffer)); }
        }

        blake2b_simd::many::update_many(digest_flush);

        // finalize digests with sum of registers
        let mut digest_value_updates = ArrayVec::<(State, [u8; 8]), { N_LANES * 2 }>::new();
        for i in 0..N_LANES {
            let vm = &self.vms[i];
            let sum_regs = vm.sum_regs().to_le_bytes();
            unsafe { digest_value_updates.push_unchecked((vm.prog_digest.clone(), sum_regs.clone())); }
            unsafe { digest_value_updates.push_unchecked((vm.mem_digest.clone(), sum_regs)); }
        }

        let digest_value_updates_ref = {
            let mut iter = digest_value_updates.iter_mut();
            std::array::from_fn::<_, { N_LANES * 2 }, _>(|_| {
                let entry = unsafe { iter.next().unwrap_unchecked() };
                (&mut entry.0, &entry.1)
            })
        };

        blake2b_simd::many::update_many(digest_value_updates_ref);
        let digest_values: [Hash; N_LANES * 2] = std::array::from_fn(|i| digest_value_updates[i].0.finalize());


        const MIXING_INPUT_SIZE: usize = 64 + 64 + 4;

        let mut mixing_jobs = std::array::from_fn(|i| {
            let loops = self.vms[i].loop_counter;
            let mut buffer = [0u8; MIXING_INPUT_SIZE];
            buffer[0..64].copy_from_slice(digest_values[i * 2].as_array());
            buffer[64..128].copy_from_slice(digest_values[i * 2 + 1].as_array());
            buffer[128..132].copy_from_slice(&loops.to_le_bytes());

            JobNew::new(buffer, MutRefOwned([0u8; 64]))
        });

        let mut params = blake2b_simd_custom::Params::new();
        params.hash_length(64);

        blake2b_simd_custom::many::hash_many(&params, &mut mixing_jobs);

        let mixing_pairs = {
            let mut vms = self.vms.iter_mut();
            let mut mixing_jobs = mixing_jobs.iter();
            core::array::from_fn(|_| {
                let vm = unsafe { vms.next().unwrap_unchecked() };
                let mixing_job = unsafe { mixing_jobs.next().unwrap_unchecked() };

                HprimePair {
                    input: mixing_job.output.as_bytes(),
                    output: &mut vm.mixing_buffer,
                }
            })
        };

        self.mixing_primer.run(mixing_pairs);

        let mut digest_values = digest_values.into_iter();
        for i in 0..N_LANES {
            let vm = &mut self.vms[i];
            for mem_chunks in vm.mixing_buffer.chunks(NB_REGS * REGISTER_SIZE) {
                for (reg, reg_chunk) in vm.regs.iter_mut().zip(mem_chunks.chunks(8)) {
                    *reg ^= unsafe { u64::from_le_bytes(*<&[u8; 8]>::try_from(reg_chunk).unwrap_unchecked()) };
                }
            }

            vm.prog_seed = unsafe { digest_values.next().unwrap_unchecked() };
            let _ = digest_values.next();

            vm.loop_counter = vm.loop_counter.wrapping_add(1);
            vm.instr_idx = 0;
            vm.done = false;
            vm.waiting = false;
        }
    }

    pub fn execute(&mut self, rom: &Rom) {
        self.shuffle_programs();

        let mut params = blake2b_simd_custom::Params::new();
        params.hash_length(64);

        let mut params_regular = Params::new();
        params_regular.hash_length(64);

        let mut deferred_instructions_filled = 0;
        loop {
            let mut vms = self.vms.iter_mut();
            'vm_loop: for vm_idx in 0..N_LANES  {
                let vm = unsafe { vms.next().unwrap_unchecked() };
                if vm.waiting || vm.done {
                    continue;
                }

                for instr_idx in vm.instr_idx..NB_INSTRS {
                    let result = vm.step(rom, instr_idx);

                    match result {
                        StepResult::Continue => continue,
                        StepResult::NeedsHash(instr) => {
                            self.deferred_instructions[vm_idx] = instr;
                            deferred_instructions_filled += 1;

                            vm.instr_idx = instr_idx + 1;
                            if vm.instr_idx == NB_INSTRS {
                                vm.done = true;
                            }

                            vm.waiting = true;
                            continue 'vm_loop;
                        }
                    }
                }

                vm.done = true;
            }

            if deferred_instructions_filled == 0 {
                break;
            }

            // let instrs = std::mem::take(self.deferred_instructions);
            if deferred_instructions_filled != N_LANES {
                let vms = self.vms.iter_mut();
                let instrs = self.deferred_instructions.iter();

                for (vm, instr) in vms.zip(instrs) {
                    let empty = unsafe { *instr.empty.get() };
                    if empty {
                        continue;
                    }

                    let out = params_regular.to_state()
                        .update(&instr.hash_input)
                        .finalize();

                    let chunk = unsafe { out.as_bytes().chunks(8).nth(instr.v as usize).unwrap_unchecked() };
                    let bytes = unsafe { *<&[u8; 8]>::try_from(chunk).unwrap_unchecked() };

                    let value = u64::from_le_bytes(bytes);

                    vm.regs[instr.r3 as usize] = value;
                    vm.waiting = false;

                    unsafe { *instr.empty.get() = true };
                }

                deferred_instructions_filled = 0;
                continue;
            }

            let instrs = &self.deferred_instructions;
            let mut jobs = std::array::from_fn::<_, N_LANES, _>(|vm_idx| {
                JobNew::new(&instrs[vm_idx].hash_input, MutRefOwned([0u8; 64]))
            });

            blake2b_simd_custom::many::hash_many(&params, &mut jobs);

            let mut vms = self.vms.iter_mut();
            for vm_idx in 0..N_LANES {
                let vm = unsafe { vms.next().unwrap_unchecked() };
                let instr = &instrs[vm_idx];

                let chunk = unsafe { jobs[vm_idx].output.as_bytes().chunks(8).nth(instr.v as usize).unwrap_unchecked() };
                let bytes = unsafe { *<&[u8; 8]>::try_from(chunk).unwrap_unchecked() };

                let value = u64::from_le_bytes(bytes);

                vm.regs[instr.r3 as usize] = value;
                vm.waiting = false;
                unsafe { *instr.empty.get() = true };
            }

            deferred_instructions_filled = 0;
        }

        self.post_instructions()
    }

    pub fn finalize(self) -> [[u8; 64]; N_LANES] {
        let prog_digests: [Hash; N_LANES] = std::array::from_fn(|i| self.vms[i].prog_digest.finalize());
        let mem_digests: [Hash; N_LANES] = std::array::from_fn(|i| self.vms[i].mem_digest.finalize());

        let mut final_hashes = [[0u8; 64]; N_LANES];
        let mut final_hashes_iter = final_hashes.iter_mut();
        let mut final_jobs = std::array::from_fn::<_, N_LANES, _>(|i| {
            let vm = &self.vms[i];

            let mut buffer = [0u8; 64 + 64 + 4 + NB_REGS * 8];
            buffer[0..64].copy_from_slice(prog_digests[i].as_array());
            buffer[64..128].copy_from_slice(mem_digests[i].as_array());
            buffer[128..132].copy_from_slice(&vm.memory_counter.to_le_bytes());

            for (reg_idx, reg) in self.vms[i].regs.iter().enumerate() {
                let start = 132 + reg_idx * 8;
                buffer[start..start + 8].copy_from_slice(&reg.to_le_bytes());
            }

            let hash = unsafe { final_hashes_iter.next().unwrap_unchecked() };
            JobNew::new(buffer, MutRef(hash))
        });

        let mut params = blake2b_simd_custom::Params::new();
        params.hash_length(64);

        blake2b_simd_custom::many::hash_many(&params, &mut final_jobs);
        final_hashes
    }
}