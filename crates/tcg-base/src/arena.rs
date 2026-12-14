//! Generational arena (arch: engine.foundations.arena).
//!
//! - An [`Id`] is `(slot, generation)`. Removing an entry bumps the slot's generation, so an id is
//!   never reused and a stale id is detected in O(1).
//! - Free slots are reused last-freed-first: deterministic, independent of anything but the
//!   sequence of operations.
//! - Iteration is in slot order.

use alloc::vec::Vec;

use crate::canon::{Canon, Sink};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Id {
    pub slot: u32,
    pub generation: u32,
}

impl Canon for Id {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u32(self.slot);
        s.u32(self.generation);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arena<T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
    len: u32,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Arena { slots: Vec::new(), free: Vec::new(), len: 0 }
    }
}

impl<T> Arena<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of live entries.
    pub fn len(&self) -> u32 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Insert a value. Returns `None` if the arena would exceed `u32` slots or a slot's generation
    /// is exhausted (callers enforce `Limits` long before either).
    pub fn insert(&mut self, value: T) -> Option<Id> {
        let id = match self.free.pop() {
            Some(slot) => {
                let s = &mut self.slots[slot as usize];
                s.value = Some(value);
                Id { slot, generation: s.generation }
            }
            None => {
                let slot = u32::try_from(self.slots.len()).ok()?;
                self.slots.push(Slot { generation: 0, value: Some(value) });
                Id { slot, generation: 0 }
            }
        };
        self.len += 1;
        Some(id)
    }

    pub fn get(&self, id: Id) -> Option<&T> {
        let s = self.slots.get(id.slot as usize)?;
        if s.generation == id.generation { s.value.as_ref() } else { None }
    }

    pub fn get_mut(&mut self, id: Id) -> Option<&mut T> {
        let s = self.slots.get_mut(id.slot as usize)?;
        if s.generation == id.generation { s.value.as_mut() } else { None }
    }

    pub fn contains(&self, id: Id) -> bool {
        self.get(id).is_some()
    }

    /// Remove an entry. Its id, and every earlier id of the slot, is stale from now on. A slot
    /// whose generation can't be bumped is retired instead of reused.
    pub fn remove(&mut self, id: Id) -> Option<T> {
        let s = self.slots.get_mut(id.slot as usize)?;
        if s.generation != id.generation {
            return None;
        }
        let value = s.value.take()?;
        self.len -= 1;
        if let Some(next) = s.generation.checked_add(1) {
            s.generation = next;
            self.free.push(id.slot);
        }
        Some(value)
    }

    /// Live entries in slot order.
    pub fn iter(&self) -> impl Iterator<Item = (Id, &T)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.value.as_ref().map(|v| (Id { slot: i as u32, generation: s.generation }, v)))
    }
}

impl<T: Canon> Canon for Arena<T> {
    /// Slots in order with their generations, then the free list: two arenas encode equal iff
    /// every future operation behaves the same.
    fn canon<S: Sink>(&self, s: &mut S) {
        s.len(self.slots.len());
        for slot in &self.slots {
            s.u32(slot.generation);
            slot.value.canon(s);
        }
        self.free.canon(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn ids_are_never_reused() {
        let mut a = Arena::new();
        let x = a.insert('x').unwrap();
        assert_eq!(a.remove(x), Some('x'));
        let y = a.insert('y').unwrap();
        assert_eq!(y.slot, x.slot);
        assert_ne!(y, x);
        assert_eq!(a.get(x), None);
        assert_eq!(a.get(y), Some(&'y'));
        assert_eq!(a.remove(x), None);
    }

    #[test]
    fn free_slots_are_reused_last_freed_first_and_iteration_is_in_slot_order() {
        let mut a = Arena::new();
        let ids: Vec<Id> = (0..4).map(|i| a.insert(i).unwrap()).collect();
        a.remove(ids[1]);
        a.remove(ids[3]);
        assert_eq!(a.insert(10).unwrap().slot, 3);
        assert_eq!(a.insert(11).unwrap().slot, 1);
        let values: Vec<i32> = a.iter().map(|(_, v)| *v).collect();
        assert_eq!(values, vec![0, 11, 2, 10]);
        assert_eq!(a.len(), 4);
    }

    #[test]
    fn exhausted_generation_retires_the_slot() {
        let mut a: Arena<u8> =
            Arena { slots: vec![Slot { generation: u32::MAX, value: Some(1) }], free: vec![], len: 1 };
        a.remove(Id { slot: 0, generation: u32::MAX });
        assert_eq!(a.insert(2).unwrap().slot, 1);
    }
}
