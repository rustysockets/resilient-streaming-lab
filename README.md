# resilient-streaming-lab

[![CI](https://github.com/rustysockets/resilient-streaming-lab/actions/workflows/ci.yml/badge.svg)](https://github.com/rustysockets/resilient-streaming-lab/actions/workflows/ci.yml)

A small, dependency-free Rust laboratory that makes the behaviour of packet loss,
reordering, bounded recovery and ordered event publication **observable and
reproducible from a seed**.

> **Scope:** this is a synthetic teaching and evidence tool. It is **not** the
> Patinas implementation, it is **not** a network emulator, and it makes **no
> claim about any deployed system**.

## Why it exists

Distributed media and event pipelines fail in ways that are hard to see in
application logs: a frame is lost, later frames overtake it, a bounded reorder
buffer eventually gives up, or an event is published twice. This lab isolates
those mechanics behind a deterministic model so the boundary between *recovered*,
*buffered* and *lost* is explicit and inspectable.

It demonstrates four engineering ideas in one place:

1. **Loss is permanent unless something repairs it.** There is no retransmission
   or forward error correction in this model; the counters show exactly what a
   receiver can and cannot recover.
2. **Bounded reordering is recoverable by a bounded buffer.** A frame delayed by
   at most `reorder_depth` can be put back in order by a window larger than that.
3. **A buffer with no window is the worst case.** The `no-window` scenario shows
   how much is discarded when reordering is never tolerated.
4. **Ordered event logs need duplicate and sequence gates.** Publication rejects
   duplicate identifiers and non-increasing sequences, and replay preserves the
   accepted order.

## Quickstart

No dependencies beyond a Rust toolchain. Everything is reproduced by a seed.

```sh
cargo run -- --scenario all --seed 7 --frames 64
```

Focused runs:

```sh
cargo run -- --scenario clean      --seed 7 --frames 64
cargo run -- --scenario lossy      --seed 7 --frames 64
cargo run -- --scenario reordered  --seed 7 --frames 64
cargo run -- --scenario recovery   --seed 7 --frames 64
cargo run -- --scenario no-window  --seed 7 --frames 64
cargo run -- --scenario events
```

Run the tests and lints:

```sh
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Scenarios

| Scenario | Impairment | Reorder window | What it shows |
|---|---|---:|---|
| `clean` | none | 8 | Baseline: lossless and ordered end to end. |
| `lossy` | 20% drop | 8 | Pure loss. Arrival order stays monotonic; the gap counter shows what the buffer skipped. |
| `reordered` | 30% reorder, depth 2 | 8 | Local reordering is fully recovered by the buffer. |
| `recovery` | 10% drop, 30% reorder, depth 3 | 8 | Mixed impairment: most frames are recovered, a trailing gap remains pending. |
| `no-window` | 100% reorder, depth 3 | 0 | Worst case: without a buffer, early-arriving frames are late and discarded. |
| `events` | — | — | Duplicate and out-of-order publication are rejected; replay is ordered. |

## Sample report

Output of `cargo run -- --scenario all --seed 7 --frames 64` (long missing-sequence
lists elided for brevity; run locally for the complete output):

```text
Synthetic laboratory; not the Patinas implementation.

scenario: clean
  impairment: drop=0% reorder=0% depth=0
  seed: 7; reorder window: 8; frames: 64
  sent: 64, received: 64, delivered: 64
  duplicates: 0, out-of-order received: 0, skipped gaps: 0, late dropped: 0, pending: 0
  missing sequence numbers: []

scenario: lossy
  impairment: drop=20% reorder=0% depth=0
  seed: 7; reorder window: 8; frames: 64
  sent: 64, received: 53, delivered: 53
  duplicates: 0, out-of-order received: 0, skipped gaps: 11, late dropped: 0, pending: 0
  missing sequence numbers: [5, 10, 13, 16, 18, 35, 36, 41, 42, 48, 54]

scenario: reordered
  impairment: drop=0% reorder=30% depth=2
  seed: 7; reorder window: 8; frames: 64
  sent: 64, received: 64, delivered: 64
  duplicates: 0, out-of-order received: 6, skipped gaps: 0, late dropped: 0, pending: 0
  missing sequence numbers: []

scenario: recovery
  impairment: drop=10% reorder=30% depth=3
  seed: 7; reorder window: 8; frames: 64
  sent: 64, received: 58, delivered: 52
  duplicates: 0, out-of-order received: 5, skipped gaps: 5, late dropped: 0, pending: 6
  missing sequence numbers: [7, 35, 40, 50, 53, 57, 58, 59, 60, 61, 62, 63]

scenario: no-window
  impairment: drop=0% reorder=100% depth=3
  seed: 7; reorder window: 0; frames: 64
  sent: 64, received: 64, delivered: 6
  duplicates: 0, out-of-order received: 9, skipped gaps: 0, late dropped: 58, pending: 0
  missing sequence numbers: [6, 7, 8, … 61, 62, 63]  (58 sequences elided)

scenario: events
  accepted: 4
  duplicate publication: Err(DuplicateId)
  out-of-order publication: Err(OutOfOrder { expected_after: 3 })
  replay order:
    evt-0 sequence=0 kind=observation
    evt-1 sequence=1 kind=observation
    evt-2 sequence=2 kind=observation
    evt-3 sequence=3 kind=observation
```

The interesting reading is in the differences. Pure loss leaves `out-of-order
received` at zero and simply reduces delivery. Reordering with a window costs
nothing. The same reordering without a window discards almost everything. Mixed
impairment recovers most frames but leaves stragglers `pending` behind a gap that
never fills.

## Model and counters

The implementation is a few hundred lines of dependency-free `std` Rust in
`src/lib.rs`:

- `transmit` drops frames with `drop_percent` probability, otherwise delays them
  by a bounded, local amount (1..=`reorder_depth`). Delays cannot accumulate into
  unbounded reordering.
- `ReorderBuffer` releases only in sequence order. With `window == 0` it accepts
  only the next expected frame; with `window > 0` it buffers out-of-order frames
  and, if exceeded, skips ahead and counts the gap.
- `EventLog` rejects duplicate identifiers and non-increasing sequences and
  exposes accepted events in publication order.

Counter semantics are documented in [`docs/DESIGN.md`](docs/DESIGN.md).

## Honest limits

- Dropped frames are unrecoverable here; there is no retransmission or FEC.
- Reordering is local and synthetic; it is not measured network behaviour.
- The reorder window is a parameter, not a guarantee.
- Counts are deterministic for a seed but are **not** claims about any production
  system, and this is **not** a benchmark.

## Tests and CI

- `tests/lab.rs` covers losslessness, deterministic drops, recovery within the
  window, reported loss beyond it, and the event-log gates.
- `.github/workflows/ci.yml` runs `fmt --check`, `clippy -D warnings`, the full
  test suite, and the `recovery` scenario on every push.

## Licence

Copyright © 2026 Scott Gemmell. All rights reserved.

This repository is published for inspection and demonstration. It is not open
source: no permission is granted to copy, modify, distribute, sublicense or use
it except with prior written consent. See [`LICENSE`](LICENSE). The licence may
change.
