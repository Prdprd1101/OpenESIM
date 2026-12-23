//! Event Queue (`BinaryHeap`) for Hybrid-Step / Switch-Interpolation time stepping (Phase 2).

use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;

#[derive(Debug, Clone, Copy)]
struct OrderedTime(f64);

impl PartialEq for OrderedTime {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for OrderedTime {}

impl PartialOrd for OrderedTime {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OrderedTime {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// Min-heap event queue tracking upcoming discrete switching times (PWM edges).
#[derive(Debug, Default)]
pub struct EventQueue {
    heap: BinaryHeap<Reverse<OrderedTime>>,
}

impl EventQueue {
    pub fn new() -> Self {
        Self {
            heap: BinaryHeap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.heap.clear();
    }

    pub fn push(&mut self, t: f64) {
        if t.is_finite() {
            self.heap.push(Reverse(OrderedTime(t)));
        }
    }

    pub fn peek(&self) -> Option<f64> {
        self.heap.peek().map(|r| r.0 .0)
    }

    /// Discard all events at or before `t_now + eps`.
    pub fn pop_up_to(&mut self, t_now: f64, eps: f64) {
        while let Some(t) = self.peek() {
            if t <= t_now + eps {
                self.heap.pop();
            } else {
                break;
            }
        }
    }

    /// Compute the next step size `dt` in `(0, dt_max]` snapping cleanly to any
    /// queued switching event strictly inside `(current_time, current_time + dt_max]`
    /// and never overshooting `t_stop`.
    pub fn next_step_dt(&mut self, current_time: f64, dt_max: f64, t_stop: f64) -> f64 {
        let min_dt = (dt_max * 1e-3).max(1e-9);
        self.pop_up_to(current_time, min_dt);

        let mut target_t = (current_time + dt_max).min(t_stop);
        if let Some(ev_t) = self.peek() {
            if ev_t > current_time + min_dt && ev_t < target_t - min_dt {
                target_t = ev_t;
            }
        }
        (target_t - current_time).max(0.0)
    }
}
