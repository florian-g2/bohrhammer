use blake2b_simd_custom::many::JobNew;
use blake2b_simd_custom::Params;
use crate::N_LANES;

pub struct MutRef<'a, T: ?Sized>(pub &'a mut T);
impl <'a, T: ?Sized> AsRef<T> for MutRef<'a, T> {
    #[inline(always)]
    fn as_ref(&self) -> &T {
        self.0
    }
}

impl <'a, T: ?Sized> AsMut<T> for MutRef<'a, T> {
    #[inline(always)]
    fn as_mut(&mut self) -> &mut T {
        self.0
    }
}

pub struct MutRefOwned<T>(pub T);
impl <T> AsRef<T> for MutRefOwned<T> {
    #[inline(always)]
    fn as_ref(&self) -> &T {
        &self.0
    }
}

impl <T> AsMut<T> for MutRefOwned<T> {
    #[inline(always)]
    fn as_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

pub struct HprimePair<'a, const IN: usize, const OUT: usize> {
    pub input: &'a [u8; IN],
    pub output: &'a mut [u8; OUT],
}

pub struct HprimeMany<const IN: usize, const IN_PLUS_4: usize, const OUT: usize> {
    input_buffers: [[u8; IN_PLUS_4]; N_LANES],
    chunk_iterations: usize
}

impl <const IN: usize, const IN_PLUS_4: usize, const OUT: usize> HprimeMany<IN, IN_PLUS_4, OUT> {
    pub fn new() -> Self {
        let mut input_buffers = [[0u8; IN_PLUS_4]; N_LANES];
        for i in 0..N_LANES {
            input_buffers[i][0..4].copy_from_slice(&(OUT as u32).to_le_bytes());
        }

        let full_chunks = (OUT - 32) / 32;
        let chunk_iterations = full_chunks.saturating_sub(2);

        if (OUT - 32) % 32 != 0 {
            panic!("Output buffers must be aligned to 32-byte boundaries");
        }

        Self {
            input_buffers,
            chunk_iterations,
        }
    }

    #[inline(always)]
    pub fn run(&mut self, pairs: [HprimePair<IN, OUT>; N_LANES]) {
        let mut params = Params::new();
        params.hash_length(64);

        for vm_idx in 0..N_LANES {
            unsafe {
                std::ptr::copy_nonoverlapping(
                    pairs[vm_idx].input.as_ptr(),
                    self.input_buffers[vm_idx].as_mut_ptr().add(4),
                    IN
                );
            }
        }

        let mut prev_bytes = [[0u8; 64]; 4];
        let mut prev_bytes_iter = prev_bytes.iter_mut();
        let mut jobs = std::array::from_fn(|i| {
            let bytes = unsafe { prev_bytes_iter.next().unwrap_unchecked() };
            JobNew::new(&self.input_buffers[i], MutRef(bytes))
        });

        blake2b_simd_custom::many::hash_many(&params, &mut jobs);

        for vm_idx in 0..N_LANES {
            unsafe {
                std::ptr::copy_nonoverlapping(jobs[vm_idx].output.as_bytes().as_ptr(), pairs[vm_idx].output.as_mut_ptr(), 32);
            }
        }

        let mut jobs = std::array::from_fn(|i| {
            JobNew::new(&prev_bytes[i], MutRefOwned([0u8; 64]))
        });

        for chunk_idx in 0..self.chunk_iterations {
            blake2b_simd_custom::many::hash_many(&params, &mut jobs);

            for vm_idx in 0..N_LANES {
                let prev_bytes_mut_ptr = &prev_bytes[vm_idx] as *const [u8; 64] as *mut [u8; 64] as *mut u8;
                unsafe {
                    std::ptr::copy_nonoverlapping(jobs[vm_idx].output.as_bytes().as_ptr(), prev_bytes_mut_ptr, 64);
                    std::ptr::copy_nonoverlapping(jobs[vm_idx].output.as_bytes().as_ptr(), pairs[vm_idx].output.as_mut_ptr().add((chunk_idx + 1) * 32), 32);
                }
            }
        }

        blake2b_simd_custom::many::hash_many(&params, &mut jobs);
        for vm_idx in 0..N_LANES {
            unsafe {
                std::ptr::copy_nonoverlapping(jobs[vm_idx].output.as_bytes().as_ptr(), pairs[vm_idx].output.as_mut_ptr().add(OUT - 64), 64);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::many::hprime::{HprimeMany, HprimePair};
    use std::hint::black_box;

    const IN: usize = 64;
    const OUT: usize = 5120;

    #[test]
    fn hprime_consistency() {
        let mut input = [0u8; IN];
        for i in 0..IN {
            input[i] = i as u8;
        }

        let spec_hash = {
            let mut output = [0u8; OUT];
            cryptoxide::kdf::argon2::hprime(&mut output, &input);

            let hash_hex = hex::encode(output);
            println!("(spec) {}", hash_hex);

            hash_hex
        };

        {
            let mut output = [0u8; OUT];

            let mut hprime_many = HprimeMany::<IN, { IN + 4 }, OUT>::new();
            hprime_many.run([HprimePair {
                input: &input,
                output: &mut output,
            }]);

            let hash_hex = hex::encode(output);
            println!("(ours) {}", hash_hex);

            assert_eq!(hash_hex, spec_hash);
        }
    }

    #[test]
    fn hprime_bench() {
        let mut input = [0u8; IN];
        rand::fill(&mut input);

        let start = std::time::Instant::now();
        black_box(for _ in 0..1024 / crate::N_LANES {
            let mut buffers: [[u8; OUT]; crate::N_LANES] = std::array::from_fn(|_| [0u8; OUT]);
            let mut buffers_iter = buffers.iter_mut();
            let pairs = std::array::from_fn(|_| HprimePair {
                input: &input,
                output: buffers_iter.next().unwrap(),
            });

            let mut hprime_many = HprimeMany::<IN, { IN + 4 }, OUT>::new();
            hprime_many.run(pairs);
        });
        let total_elapsed = start.elapsed().as_micros();
        println!("(ours) Exec: {}us", total_elapsed / 1024);
    }
}