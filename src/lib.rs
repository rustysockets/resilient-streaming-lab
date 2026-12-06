//! A synthetic, deterministic laboratory for resilient streaming and ordered events.
//!
//! This crate is intentionally small and dependency-free so that every result is
//! reproducible from a seed. It models packet loss and reordering, a bounded
//! reorder buffer, and an ordered event log with duplicate and out-of-order
//! rejection.
//!
//! It is a teaching and evidence tool. It is not the Patinas implementation, it is
//! not a network emulator, and it makes no claim about any deployed system.

use std::collections::{BTreeMap, HashSet};

/// A short, honest statement of scope, repeated in reports.
pub const SCOPE: &str = "Synthetic laboratory; not the Patinas implementation.";

/// Deterministic xorshift64* generator.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn percent(&mut self, percent: u8) -> bool {
        percent > 0 && (self.next_u64() % 100) < u64::from(percent.min(100))
    }

    pub fn index(&mut self, bound: usize) -> usize {
        if bound == 0 {
            0
        } else {
            (self.next_u64() as usize) % bound
        }
    }
}

/// Synthetic channel impairment. All values are percentages except the depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Impairment {
    pub drop_percent: u8,
    pub reorder_percent: u8,
    pub reorder_depth: usize,
}

impl Impairment {
    pub const CLEAN: Self = Self {
        drop_percent: 0,
        reorder_percent: 0,
        reorder_depth: 0,
    };
}

/// A sequenced frame. The payload is a diagnostic label, not media.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub seq: u64,
    pub label: String,
}

impl Frame {
    pub fn new(seq: u64) -> Self {
        Self {
            seq,
            label: format!("frame-{seq:04}"),
        }
    }
}

/// Transmit frames through a deterministic impaired channel.
///
/// A dropped frame is absent from the output. A reordered frame is delayed by a
/// bounded, local amount: it is scheduled between 1 and `reorder_depth` slots
/// later than its natural position, so a later frame can overtake it by at most
/// `reorder_depth - 1` positions. Delays cannot accumulate into unbounded
/// reordering, which keeps the model faithful to its documentation.
pub fn transmit(frames: &[Frame], impairment: Impairment, seed: u64) -> Vec<Frame> {
    let mut rng = Rng::new(seed);
    let mut scheduled: Vec<(usize, Frame)> = Vec::with_capacity(frames.len());
    for (index, frame) in frames.iter().enumerate() {
        if rng.percent(impairment.drop_percent) {
            continue;
        }
        let delay = if impairment.reorder_depth > 0 && rng.percent(impairment.reorder_percent) {
            1 + rng.index(impairment.reorder_depth)
        } else {
            0
        };
        scheduled.push((index + delay, frame.clone()));
    }
    scheduled.sort_by_key(|(release_slot, _)| *release_slot);
    scheduled.into_iter().map(|(_, frame)| frame).collect()
}

/// Counters produced while delivering frames.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DeliveryStats {
    pub sent: usize,
    pub received: usize,
    pub delivered: usize,
    pub duplicates: usize,
    pub received_out_of_order: usize,
    pub skipped_gaps: usize,
    pub late_dropped: usize,
    pub pending_at_end: usize,
}

/// The ordered frames produced by a receiver, plus its counters.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Delivery {
    pub frames: Vec<Frame>,
    pub stats: DeliveryStats,
}

/// A bounded reorder buffer.
///
/// With `window == 0` the receiver only accepts the next expected frame; any
/// later frame is dropped as late. With `window > 0` the receiver buffers up to
/// `window` out-of-order frames, releases contiguous runs, and skips to the
/// smallest buffered sequence if the window is exceeded.
#[derive(Debug, Default)]
pub struct ReorderBuffer {
    next_expected: u64,
    window: usize,
    pending: BTreeMap<u64, Frame>,
}

impl ReorderBuffer {
    pub fn new(window: usize) -> Self {
        Self {
            next_expected: 0,
            window,
            pending: BTreeMap::new(),
        }
    }

    pub fn push(&mut self, frame: Frame, stats: &mut DeliveryStats) -> Vec<Frame> {
        if self.window == 0 {
            if frame.seq == self.next_expected {
                self.next_expected += 1;
                return vec![frame];
            }
            if frame.seq < self.next_expected {
                stats.duplicates += 1;
            } else {
                stats.late_dropped += 1;
            }
            return Vec::new();
        }

        if frame.seq < self.next_expected {
            stats.duplicates += 1;
            return Vec::new();
        }

        if self.pending.insert(frame.seq, frame).is_some() {
            stats.duplicates += 1;
        }

        let mut delivered = Vec::new();
        while let Some(next) = self.pending.remove(&self.next_expected) {
            self.next_expected += 1;
            delivered.push(next);
        }

        if self.pending.len() > self.window {
            if let Some(&smallest) = self.pending.keys().next() {
                stats.skipped_gaps += (smallest - self.next_expected) as usize;
                self.next_expected = smallest;
                while let Some(next) = self.pending.remove(&self.next_expected) {
                    self.next_expected += 1;
                    delivered.push(next);
                }
            }
        }

        delivered
    }

    pub fn finish(&mut self, stats: &mut DeliveryStats) -> Vec<Frame> {
        let mut delivered = Vec::new();
        while let Some(next) = self.pending.remove(&self.next_expected) {
            self.next_expected += 1;
            delivered.push(next);
        }
        stats.pending_at_end = self.pending.len();
        delivered
    }
}

/// Run a receive buffer over the received frames.
pub fn playout(sent: &[Frame], received: &[Frame], window: usize) -> Delivery {
    let mut stats = DeliveryStats {
        sent: sent.len(),
        received: received.len(),
        ..DeliveryStats::default()
    };
    let mut buffer = ReorderBuffer::new(window);
    let mut frames = Vec::new();
    let mut highest_seen: Option<u64> = None;
    for frame in received {
        // Count a genuine arrival inversion only when this frame's sequence is
        // lower than one already received. Pure loss leaves arrival order
        // monotonic, so it does not inflate this counter.
        if let Some(highest) = highest_seen {
            if frame.seq < highest {
                stats.received_out_of_order += 1;
            } else {
                highest_seen = Some(frame.seq);
            }
        } else {
            highest_seen = Some(frame.seq);
        }
        frames.extend(buffer.push(frame.clone(), &mut stats));
    }
    frames.extend(buffer.finish(&mut stats));
    stats.delivered = frames.len();
    Delivery { frames, stats }
}

/// Sequence numbers absent from the delivered output.
pub fn missing(sent: u64, delivered: &[Frame]) -> Vec<u64> {
    let present: HashSet<u64> = delivered.iter().map(|frame| frame.seq).collect();
    (0..sent).filter(|seq| !present.contains(seq)).collect()
}

/// A published event with a caller-assigned identifier and monotonic sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub sequence: u64,
    pub kind: String,
}

impl Event {
    pub fn new(id: impl Into<String>, sequence: u64, kind: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            sequence,
            kind: kind.into(),
        }
    }
}

/// Why an event was not appended to the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishError {
    DuplicateId,
    OutOfOrder { expected_after: u64 },
}

/// An append-only event log with duplicate and out-of-order rejection.
#[derive(Debug, Default)]
pub struct EventLog {
    events: Vec<Event>,
    seen: HashSet<String>,
    last_sequence: Option<u64>,
}

impl EventLog {
    pub fn publish(&mut self, event: Event) -> Result<(), PublishError> {
        if self.seen.contains(&event.id) {
            return Err(PublishError::DuplicateId);
        }
        if let Some(last) = self.last_sequence {
            if event.sequence <= last {
                return Err(PublishError::OutOfOrder {
                    expected_after: last,
                });
            }
        }
        self.seen.insert(event.id.clone());
        self.last_sequence = Some(event.sequence);
        self.events.push(event);
        Ok(())
    }

    pub fn replay(&self) -> &[Event] {
        &self.events
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}
