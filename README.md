# Bohrhammer
Bohrhammer is a program that was used in the Midnight Scavenger Mine to solve cryptographic challenges as efficiently as possible.
The Midnight Scavenger Mine was a 21-day event that formed the second phase of the NIGHT token distribution, following the Glacier Drop.
Participants could claim NIGHT tokens by dedicating computing power to solve cryptographic challenges using the AshMaize proof-of-work algorithm.
(https://github.com/input-output-hk/ce-ashmaize)

The Midnight Foundation deployed both a browser-based webpage and a direct API to participate.\
Bohrhammer communicated with the direct API and used a custom performance-oriented refactor of the ashmaize algorithm.

Bohrhammer first started operating 48 hours into the Scavenger Mine.\
It was refined continuously during the 21-day period. This repository contains the final iteration, including some minor cleanups that were done after the event was over.
It was closed-source during the event.

### How to run
Bohrhammer is still runnable thanks to a mock implementation of the original API.\
The mocked API mimics the behavior of the now-closed API.

1. Ensure you have a current Rust toolchain installed (ideally 1.90 or higher).
2. Build Bohrhammer with release optimizations:
```shell
cargo build --release
```
3. Run the binary using a given challenge difficulty:

macOS / Linux:
```shell
./target/release/bohrhammer --challenge-difficulty="00001FFF" --api-mode=mock
```

Windows:
```shell
.\target\release\bohrhammer.exe --challenge-difficulty="00001FFF" --api-mode=mock
```

### Optimizations
1. Parallelism over all cores:\
   In contrast to the browser-based webpage, Bohrhammer uses all CPU cores available in a system in parallel to solve the challenges.
2. Simple incrementing nonces:\
   Earlier in the Scavenger Mine, Bohrhammer used an RNG to pick a random number to use as a nonce.
   The RNG is costly and has no effect on the probability of finding a solution.
   Simply counting up an atomic number is cheaper and even prevents collisions by design (though collisions were very unlikely with the RNG as well).
3. SIMD-accelerated AshMaize:\
   The custom AshMaize implementation uses 4-lane SIMD for the BLAKE2b hash computations on AVX2-enabled systems.\
   This optimization required the most implementation effort but also resulted in the largest performance gain.
4. Fixed-size reusable buffers:\
   AshMaize was optimized further by using more fixed-size buffers that can be reused across hash computations.
5. Stripped blake2b_simd crate:\
   The blake2b_simd crate contained some overhead that could be stripped away in favor of an inflexible but specialized and more performant implementation.
   The specialized blake2b-custom crate is only used in the blake2b hprime function. 

(NOTE: many optimizations across the codebase are specialized to the parameters of the Midnight Scavenger Hunt and cannot be applied as-is elsewhere)

### Performance

| CPU                  | Cores | Threads | Hashes per Second |
|----------------------|-------|---------|-------------------|
| AMD EPYC 9654        | 96    | 192     | 290kH/s           |
| AMD EPYC 9554P       | 64    | 128     | 220kH/s           |
| Intel Core i7 12700K | 12    | 20      | 38kH/s            |
| Apple M4 Pro         | 12    | 12      | 21kH/s            |


### References
- [ce-ashmaize](https://github.com/input-output-hk/ce-ashmaize): The original implementation at the base of the ashmaize-custom crate.
- [blake2b_simd](https://github.com/oconnor663/blake2_simd): The core BLAKE2b simd implementation that enabled the most speed-up in AshMaize. The base of the blake2b-custom crate.

### Similar programs
Other community members built programs like Bohrhammer as well during the Midnight Scavenger Hunt.\
These projects were open-source even at the time of the event:
- disassembler/shadowharvester: https://github.com/disassembler/shadowharvester
- djeanql/MidnightMiner: https://github.com/djeanql/MidnightMiner
- mpizenberg/cli_hunt: https://github.com/mpizenberg/ce-ashmaize/tree/piz/cli_hunt
- SL13PNIR/night-miner: https://github.com/SL13PNIR/night-miner
- ADA-Markets/FetcherBot: https://github.com/ADA-Markets/FetcherBot