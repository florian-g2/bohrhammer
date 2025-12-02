pub mod rom;
pub mod many;
pub use self::rom::{Rom, RomGenerationType};

#[cfg(target_feature = "avx2")]
const N_LANES: usize = 4;

#[cfg(not(target_feature = "avx2"))]
const N_LANES: usize = 1;

// 1 byte operator
// 3 bytes operands (src1, src2, dst)
// 28 bytes data
const INSTR_SIZE: usize = 20;


#[derive(Clone, Copy)]
enum Instr {
    Op3(Op3),
    Op2(Op2),
}

#[derive(Clone, Copy)]
enum Op3 {
    Add,
    Mul,
    MulH,
    Xor,
    Div,
    Mod,
    And,
    Hash(u8),
}

#[derive(Clone, Copy)]
enum Op2 {
    ISqrt,
    Neg,
    BitRev,
    RotL,
    RotR,
}

// special encoding

impl From<u8> for Instr {
    fn from(value: u8) -> Self {
        match value {
            0..40 => Instr::Op3(Op3::Add),                   // 40
            40..80 => Instr::Op3(Op3::Mul),                  // 40
            80..96 => Instr::Op3(Op3::MulH),                 // 16
            96..112 => Instr::Op3(Op3::Div),                 // 16
            112..128 => Instr::Op3(Op3::Mod),                // 16
            128..138 => Instr::Op2(Op2::ISqrt),              // 10
            138..148 => Instr::Op2(Op2::BitRev),             // 10
            148..188 => Instr::Op3(Op3::Xor),                // 40
            188..204 => Instr::Op2(Op2::RotL),               // 16
            204..220 => Instr::Op2(Op2::RotR),               // 16
            220..240 => Instr::Op2(Op2::Neg),                // 20
            240..248 => Instr::Op3(Op3::And),                // 8
            248..=255 => Instr::Op3(Op3::Hash(value - 248)), // 8
        }
    }
}

#[derive(Clone, Copy)]
enum Operand {
    Reg,
    Memory,
    Literal,
    Special1,
    Special2,
}

impl From<u8> for Operand {
    fn from(value: u8) -> Self {
        debug_assert!(value <= 0x0f);
        match value {
            0..5 => Self::Reg,
            5..9 => Self::Memory,
            9..13 => Self::Literal,
            13..14 => Self::Special1,
            14.. => Self::Special2,
        }
    }
}