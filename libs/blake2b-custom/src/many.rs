use crate::{Params, N_LANES};
use crate::Word;

#[repr(align(8))]
pub struct Output<OUTPUT: AsRef<[u8; 64]> + AsMut<[u8; 64]>>(OUTPUT);

impl <OUTPUT: AsRef<[u8; 64]> + AsMut<[u8; 64]>> Output<OUTPUT> {
    #[inline(always)]
    pub fn as_bytes(&self) -> &[u8; 64] {
        self.0.as_ref()
    }

    #[inline(always)]
    pub fn as_bytes_mut(&mut self) -> &mut [u8; 64] {
        self.0.as_mut()
    }

    #[inline(always)]
    pub fn as_words(&self) -> &[Word; 8] {
        unsafe { core::mem::transmute(self.0.as_ref()) }
    }

    #[inline(always)]
    pub fn as_words_mut(&mut self) -> &mut [Word; 8] {
        unsafe { core::mem::transmute(self.0.as_mut()) }
    }
}

pub struct JobNew<INPUT: AsRef<[u8]>, OUTPUT: AsRef<[u8; 64]> + AsMut<[u8; 64]>> {
    pub input: INPUT,
    pub output: Output<OUTPUT>
}

impl <INPUT: AsRef<[u8]>, OUTPUT: AsRef<[u8; 64]> + AsMut<[u8; 64]>> JobNew<INPUT, OUTPUT> {
    pub fn new(input: INPUT, output: OUTPUT) -> Self {
        Self {
            input,
            output: Output(output)
        }
    }
}

pub fn hash_many<INPUT: AsRef<[u8]>, OUTPUT: AsRef<[u8; 64]> + AsMut<[u8; 64]>>(
    params: &Params,
    jobs: &mut [JobNew<INPUT, OUTPUT>; N_LANES],
) {

    let words = params.to_words();
    let src = words.as_ptr() as *const u8;

    for lane in 0..N_LANES {
        unsafe {
            core::ptr::copy_nonoverlapping(src, jobs[lane].output.as_bytes_mut().as_mut_ptr(), 64);
        }
    }


    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    unsafe { crate::avx2::compress4_loop(jobs) }

    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    crate::portable::compress1_loop(&mut jobs[0]);
}