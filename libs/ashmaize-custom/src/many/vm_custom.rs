use crate::many::{Register, DIGEST_INIT_SIZE, NB_INSTRS, NB_REGS, REGISTER_SIZE, REGS_BITS, REGS_INDEX_MASK};
use crate::rom::DATASET_ACCESS_SIZE;
use crate::{Instr, Op2, Op3, Operand, Rom, INSTR_SIZE};
use blake2b_simd::{Hash, State};
use std::cell::UnsafeCell;

pub struct Program {
    pub instructions: [u8; NB_INSTRS * INSTR_SIZE],
}

pub struct VmCustom<'a> {
    pub done: bool,
    pub waiting: bool,
    pub instr_idx: usize,

    pub program: Program,
    pub regs: &'a mut [Register; NB_REGS],

    pub prog_digest: State,
    pub prog_digest_cursor: usize,

    pub mem_digest: State,
    pub mem_digest_mem: &'a mut [u8; DIGEST_INIT_SIZE + DATASET_ACCESS_SIZE * NB_INSTRS],
    pub mem_digest_mem_cursor: usize,
    pub mem_digest_value_cached: Option<u64>,

    pub prog_seed: Hash,

    pub mixing_buffer: &'a mut [u8; NB_REGS * REGISTER_SIZE * 32],
    pub memory_counter: u32,
    pub loop_counter: u32,
}

pub enum StepResult {
    Continue,
    NeedsHash(DeferredHashInstruction)
}

impl VmCustom<'_> {
    pub fn sum_regs(&self) -> u64 {
        self.regs.iter().fold(0, |acc, r| acc.wrapping_add(*r))
    }

    pub fn step(&mut self, rom: &Rom, instr_idx: usize) -> StepResult {
        execute_one_instruction(self, rom, instr_idx)
    }
}

#[derive(Clone)]
pub struct Instruction {
    opcode: Instr,
    op1: Operand,
    op2: Operand,
    r1: u8,
    r2: u8,
    r3: u8,
    lit1: u64,
    lit2: u64,
}

#[inline(always)]
fn decode_instruction(instruction: &[u8; INSTR_SIZE]) -> Instruction {
    let opcode = Instr::from(instruction[0]);
    let op1 = Operand::from(instruction[1] >> 4);
    let op2 = Operand::from(instruction[1] & 0x0f);

    let rs = ((instruction[2] as u16) << 8) | (instruction[3] as u16);
    let r1 = ((rs >> (2 * REGS_BITS)) as u8) & REGS_INDEX_MASK;
    let r2 = ((rs >> REGS_BITS) as u8) & REGS_INDEX_MASK;
    let r3 = (rs as u8) & REGS_INDEX_MASK;

    let lit1 = unsafe { u64::from_le_bytes(*<&[u8; 8]>::try_from(&instruction[4..12]).unwrap_unchecked()) };
    let lit2 = unsafe { u64::from_le_bytes(*<&[u8; 8]>::try_from(&instruction[12..20]).unwrap_unchecked()) };

    Instruction {
        opcode,
        op1,
        op2,
        r1,
        r2,
        r3,
        lit1,
        lit2,
    }
}

pub struct DeferredHashInstruction {
    pub empty: UnsafeCell<bool>,
    pub hash_input: [u8; REGISTER_SIZE * 2],
    pub v: u8,
    pub r3: u8,
}

impl DeferredHashInstruction {
    #[inline(always)]
    pub fn from(src1: Register, src2: Register, v: u8, r3: u8) -> Self {
        let mut this = Self {
            empty: UnsafeCell::new(false),
            hash_input: [0u8; REGISTER_SIZE * 2],
            v,
            r3,
        };

        this.hash_input[0..8].copy_from_slice(&src1.to_le_bytes());
        this.hash_input[8..16].copy_from_slice(&src2.to_le_bytes());
        this
    }

    pub const fn default() -> Self {
        Self {
            empty: UnsafeCell::new(true),
            hash_input: [0u8; REGISTER_SIZE * 2],
            v: 0,
            r3: 0,
        }
    }
}

impl Default for DeferredHashInstruction {
    fn default() -> Self {
        Self::default()
    }
}

#[inline(always)]
fn special1_access64(vm: &mut VmCustom, instr_idx: usize) -> u64 {
    let up_to = instr_idx * INSTR_SIZE;
    vm.prog_digest.update(&vm.program.instructions[vm.prog_digest_cursor..up_to]);
    vm.prog_digest_cursor = up_to;

    let r = vm.prog_digest.clone().finalize();
    unsafe { u64::from_le_bytes(*<&[u8; 8]>::try_from(&r.as_bytes()[0..8]).unwrap_unchecked()) }
}

#[inline(always)]
fn special2_value64(vm: &mut VmCustom) -> u64 {
    if vm.mem_digest_mem_cursor != 0 || vm.mem_digest_value_cached.is_none() {
        vm.mem_digest.update(&vm.mem_digest_mem[..vm.mem_digest_mem_cursor]);
        vm.mem_digest_mem_cursor = 0;

        let r = vm.mem_digest.clone().finalize();
        unsafe { vm.mem_digest_value_cached = Some(u64::from_le_bytes(*<&[u8; 8]>::try_from(&r.as_bytes()[0..8]).unwrap_unchecked())); }
    }

    unsafe { vm.mem_digest_value_cached.unwrap_unchecked() }
}

#[inline(always)]
fn mem_access64(vm: &mut VmCustom, rom: &Rom, addr: u64) -> u64 {
    let mem = rom.at(addr as usize);

    vm.mem_digest_mem[vm.mem_digest_mem_cursor..vm.mem_digest_mem_cursor + DATASET_ACCESS_SIZE].copy_from_slice(mem);
    vm.mem_digest_mem_cursor += DATASET_ACCESS_SIZE;

    //vm.mem_digest.update(mem);
    vm.memory_counter = vm.memory_counter.wrapping_add(1);

    // divide memory access into 8 chunks of 8 bytes
    let idx = (vm.memory_counter & 7) as usize * 8;
    unsafe { u64::from_le_bytes(*<&[u8; 8]>::try_from(&mem[idx..idx + 8]).unwrap_unchecked()) }
}

#[inline(always)]
fn execute_one_instruction(vm: &mut VmCustom, rom: &Rom, instr_idx: usize) -> StepResult {
    let start = instr_idx * INSTR_SIZE;
    let prog_chunk = unsafe { <&[u8; INSTR_SIZE]>::try_from(&vm.program.instructions[start..start + INSTR_SIZE]).unwrap_unchecked() };

    let Instruction {
        opcode,
        op1,
        op2,
        r1,
        r2,
        r3,
        lit1,
        lit2,
    } = decode_instruction(&prog_chunk);

    let mut special1_value64 = Option::<u64>::None;
    let src1 = match op1 {
        Operand::Reg => vm.regs[r1 as usize],
        Operand::Memory => mem_access64(vm, rom, lit1),
        Operand::Literal => lit1,
        Operand::Special1 => {
            special1_value64 = Some(special1_access64(vm, instr_idx));
            unsafe { special1_value64.unwrap_unchecked() }
        },
        Operand::Special2 => special2_value64(vm)
    };

    match opcode {
        Instr::Op3(operator) => {
            let src2 = match op2 {
                Operand::Reg => vm.regs[r2 as usize],
                Operand::Memory => mem_access64(vm, rom, lit2),
                Operand::Literal => lit2,
                Operand::Special1 => *special1_value64.get_or_insert_with(|| special1_access64(vm, instr_idx)),
                Operand::Special2 => special2_value64(vm)
            };

            let result = match operator {
                Op3::Add => src1.wrapping_add(src2),
                Op3::Mul => src1.wrapping_mul(src2),
                Op3::MulH => ((src1 as u128 * src2 as u128) >> 64) as u64,
                Op3::Xor => src1 ^ src2,
                Op3::Div => {
                    if src2 == 0 {
                        *special1_value64.get_or_insert_with(|| special1_access64(vm, instr_idx))
                    } else {
                        src1 / src2
                    }
                }
                Op3::Mod => {
                    if src2 == 0 {
                        *special1_value64.get_or_insert_with(|| special1_access64(vm, instr_idx))
                    } else {
                        src1 / src2
                    }
                }
                Op3::And => src1 & src2,
                Op3::Hash(v) => {
                    return StepResult::NeedsHash(DeferredHashInstruction::from(src1, src2, v, r3));
                }
            };

            vm.regs[r3 as usize] = result;
        }
        Instr::Op2(operator) => {
            let result = match operator {
                Op2::Neg => !src1,
                Op2::RotL => src1.rotate_left(r1 as u32),
                Op2::RotR => src1.rotate_right(r1 as u32),
                Op2::ISqrt => src1.isqrt(),
                Op2::BitRev => src1.reverse_bits(),
            };

            vm.regs[r3 as usize] = result;
        }
    }

    StepResult::Continue
}