use crate::core::orchestrator::WorkPackage;
use crate::core::solution::Solution;
use ashmaize::many::vm_base_many::VmBaseMany;
use std::sync::atomic::Ordering;
use crate::metrics::Metrics;
use crate::N_SIMD_LANES;

const NONCE_BATCH_SIZE: u64 = 1024 * 2;

pub fn mine<'a>(
    vm_base: &mut VmBaseMany,
    work_package: &'a mut WorkPackage,
    metrics: &Metrics,
) -> Option<Solution<'a>> {
    let mut nonce_hex = [[0u8; 16]; N_SIMD_LANES];

    let (pre_image, nonce_hex) = 'outer: loop {
        let batch_start_nonce = work_package.nonce.fetch_add(NONCE_BATCH_SIZE, Ordering::Relaxed);
        if work_package.cancellation_token.is_cancelled() {
            return None;
        }

        let range = (batch_start_nonce..batch_start_nonce + NONCE_BATCH_SIZE).step_by(N_SIMD_LANES);
        for nonce in range {
            for i in 0..N_SIMD_LANES {
                let nonce = nonce + i as u64;
                let nonce_hex = &mut nonce_hex[i];
                unsafe { hex::encode_to_slice(nonce.to_be_bytes(), nonce_hex).unwrap_unchecked() };
                work_package.pre_images[i].write_nonce(nonce_hex);
            }

            let salts = std::array::from_fn(|i| work_package.pre_images[i].as_bytes());
            let hashes = ashmaize::many::hash_many(&work_package.rom, vm_base, salts);

            for i in 0..N_SIMD_LANES {
                let [b0, b1, b2, b3, ..] = hashes[i];
                let hash_value = u32::from_be_bytes([b0, b1, b2, b3]);

                if (hash_value | work_package.difficulty_value) == work_package.difficulty_value {
                    metrics.current_attempts.fetch_add(nonce - batch_start_nonce, Ordering::Relaxed);
                    break 'outer (&work_package.pre_images[i], nonce_hex[i]);
                }
            }
        }

        metrics.current_attempts.fetch_add(NONCE_BATCH_SIZE, Ordering::Relaxed);
    };

    let nonce_hex = std::str::from_utf8(&nonce_hex).unwrap().to_string();
    Some(Solution { pre_image, nonce_hex })
}