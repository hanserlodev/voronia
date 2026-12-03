//! Minimal binary min-heap keyed by `f64` priority, with insertion-order tie
//! breaking. Used by the Dijkstra-style expansions (markets, routes) and as a
//! faster replacement for the linear `FlatQueue` on large maps.

/// Min-priority queue. Lower priority value = popped first.
pub struct MinQueue<T> {
    heap: Vec<(f64, u64, T)>,
    seq: u64,
}

impl<T> Default for MinQueue<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> MinQueue<T> {
    pub fn new() -> Self {
        Self {
            heap: Vec::new(),
            seq: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }

    pub fn push(&mut self, item: T, priority: f64) {
        self.seq += 1;
        let seq = self.seq;
        self.heap.push((priority, seq, item));
        self.sift_up(self.heap.len() - 1);
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.heap.is_empty() {
            return None;
        }
        let last = self.heap.len() - 1;
        self.heap.swap(0, last);
        let (_, _, item) = self.heap.pop()?;
        if !self.heap.is_empty() {
            self.sift_down(0);
        }
        Some(item)
    }

    fn less(a: &(f64, u64, T), b: &(f64, u64, T)) -> bool {
        a.0 < b.0 || (a.0 == b.0 && a.1 < b.1)
    }

    fn sift_up(&mut self, mut index: usize) {
        while index > 0 {
            let parent = (index - 1) / 2;
            if Self::less(&self.heap[index], &self.heap[parent]) {
                self.heap.swap(index, parent);
                index = parent;
            } else {
                break;
            }
        }
    }

    fn sift_down(&mut self, mut index: usize) {
        let len = self.heap.len();
        loop {
            let left = index * 2 + 1;
            let right = left + 1;
            let mut smallest = index;
            if left < len && Self::less(&self.heap[left], &self.heap[smallest]) {
                smallest = left;
            }
            if right < len && Self::less(&self.heap[right], &self.heap[smallest]) {
                smallest = right;
            }
            if smallest == index {
                break;
            }
            self.heap.swap(index, smallest);
            index = smallest;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pops_in_priority_order() {
        let mut queue = MinQueue::new();
        queue.push("b", 2.0);
        queue.push("a", 1.0);
        queue.push("c", 3.0);
        assert_eq!(queue.pop(), Some("a"));
        assert_eq!(queue.pop(), Some("b"));
        assert_eq!(queue.pop(), Some("c"));
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn ties_are_fifo() {
        let mut queue = MinQueue::new();
        queue.push(1, 1.0);
        queue.push(2, 1.0);
        assert_eq!(queue.pop(), Some(1));
        assert_eq!(queue.pop(), Some(2));
    }
}
