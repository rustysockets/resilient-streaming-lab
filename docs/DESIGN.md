# Design notes

## Scope

This is a synthetic, deterministic laboratory. It exists to make the behaviour of
loss, reordering and bounded recovery observable and reproducible. It is not the
Patinas implementation, it is not a network emulator, and it does not model a
codec, congestion control or real timing.

## Model

- `transmit` drops a frame with `drop_percent` probability. Otherwise, with
  `reorder_percent` probability, the frame is delayed by a bounded, local amount
  between 1 and `reorder_depth` slots. Because no frame can be delayed by more
  than `reorder_depth`, a later frame can overtake an earlier one by at most
  `reorder_depth - 1` positions. Delays cannot accumulate into unbounded
  reordering.
- `ReorderBuffer` releases frames only in sequence order.
  - `window == 0`: only the next expected frame is accepted; earlier-arriving
    frames are counted as late and dropped.
  - `window > 0`: up to `window` out-of-order frames are buffered. If the buffer
    is exceeded, the receiver skips to the smallest buffered sequence and counts
    the skipped gap. A gap that never fills remains pending.
- `EventLog` rejects duplicate identifiers and non-increasing sequences, and
  exposes the accepted events in publication order for replay.

## Counters

- `received_out_of_order` counts genuine arrival inversions: a frame whose
  sequence is lower than one already received. Pure loss leaves arrival order
  monotonic, so it does not inflate this figure.
- `late_dropped` counts frames that arrived before the expected sequence and
  could not be buffered (always the case when `window == 0`).
- `skipped_gaps` counts sequence numbers abandoned when the reorder buffer is
  exceeded and the receiver jumps ahead.
- `pending_at_end` counts frames still buffered when the stream ends, typically
  because a lost sequence was never filled.

## Determinism

All randomness comes from a seeded xorshift64* generator. The same seed,
scenario and frame count produce identical output. Reports state the seed and
parameters so a result can be reproduced.

## Honest limits

- Dropped frames are unrecoverable in this model. There is no retransmission or
  forward error correction; the laboratory measures a bounded reorder buffer, not
  a full transport protocol.
- Reordering is local and synthetic. It does not represent measured network
  behaviour.
- The reorder window is a parameter, not a guarantee. The `no-window` scenario
  shows the loss caused by reordering when no buffer is available.
- Counts are deterministic for a seed but are not claims about any production
  system.
