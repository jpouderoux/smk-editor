//! Which track is at each place of the menus of the game: the places for the additions, then those of the game, numbered
//! as in `extra`. A place of the game is never empty; the tracks of the game may leave the menus.
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Debug)]
pub struct Menu<T> {
    /// Tracks of the game, in their order
    own: Vec<T>,
    /// Places before those of the game
    added: usize,
    at: BTreeMap<usize, T>,
}

impl<T: Copy + PartialEq> Menu<T> {
    /// `moved`: places that do not have the track of the game, or have one although they are for the additions
    pub fn new(own: Vec<T>, added: usize, moved: impl IntoIterator<Item = (usize, T)>) -> Menu<T> {
        let mut at: BTreeMap<usize, T> = own.iter().enumerate().map(|(i, &t)| (added + i, t)).collect();
        at.extend(moved);
        Menu { own, added, at }
    }
    pub fn get(&self, slot: usize) -> Option<T> {
        self.at.get(&slot).copied()
    }
    pub fn place(&self, t: T) -> Option<usize> {
        self.at.iter().find(|p| *p.1 == t).map(|p| *p.0)
    }
    pub fn entries(&self) -> impl Iterator<Item = (usize, T)> + '_ {
        self.at.iter().map(|(s, t)| (*s, *t))
    }
    /// Place of a track of the game before any move
    pub fn home(&self, t: T) -> Option<usize> {
        self.own.iter().position(|o| *o == t).map(|i| self.added + i)
    }
    /// A place that the game had: it needs a track.
    pub fn is_own(&self, slot: usize) -> bool {
        slot >= self.added
    }
    /// Is there something else than the tracks of the game at their place?
    pub fn is_changed(&self) -> bool {
        self.at.iter().any(|(s, t)| self.home(*t) != Some(*s))
    }
    pub fn free(&self) -> Vec<usize> {
        (0..self.added).filter(|s| !self.at.contains_key(s)).collect()
    }
    /// Tracks of the game that are in no menu
    pub fn out(&self) -> Vec<T> {
        self.own.iter().copied().filter(|t| self.place(*t).is_none()).collect()
    }
    /// Put a track that is in no menu at a free place.
    pub fn put(&mut self, slot: usize, t: T) {
        self.at.insert(slot, t);
    }
    pub fn can_move(&self, t: T, slot: usize) -> bool {
        let Some(from) = self.place(t) else { return false };
        from != slot && slot < self.added + self.own.len() && (self.at.contains_key(&slot) || !self.is_own(from))
    }
    /// Move a track. That of the new place, returned, takes the old one. Nothing is done if `can_move` is false.
    pub fn move_to(&mut self, t: T, slot: usize) -> Option<T> {
        if !self.can_move(t, slot) {
            return None;
        }
        let from = self.place(t)?;
        self.at.remove(&from);
        let other = self.at.insert(slot, t);
        self.at.extend(other.map(|o| (from, o)));
        other
    }
    /// A track of the game can only leave a place for the additions.
    pub fn can_remove(&self, t: T) -> bool {
        self.place(t).is_some_and(|s| !self.is_own(s) || self.home(t).is_none())
    }
    /// Take a track out. A place of the game goes back to a track of the game, returned: its own one if possible.
    pub fn remove(&mut self, t: T) -> Option<T> {
        if !self.can_remove(t) {
            return None;
        }
        let slot = self.place(t)?;
        self.at.remove(&slot);
        if !self.is_own(slot) {
            return None;
        }
        let first = self.own[slot - self.added];
        let elsewhere = |t: &T| self.place(*t).is_none_or(|s| !self.is_own(s));
        let back = Some(first).filter(elsewhere).or_else(|| self.out().first().copied()).or_else(|| self.own.iter().copied().find(elsewhere))?;
        if let Some(old) = self.place(back) {
            self.at.remove(&old);
        }
        self.at.insert(slot, back);
        Some(back)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves() {
        // Tracks of the game: 0 to 3, at the places 5 to 8
        let mut m = Menu::new(vec![0, 1, 2, 3], 5, [(1, 10), (2, 11)]);
        assert_eq!((m.get(5), m.place(3), m.free()), (Some(0), Some(8), vec![0, 3, 4]));
        // Between the additions
        assert_eq!(m.move_to(10, 4), None);
        assert_eq!((m.get(1), m.place(10)), (None, Some(4)));
        assert_eq!(m.move_to(10, 2), Some(11));
        assert_eq!((m.place(10), m.place(11)), (Some(2), Some(4)));
        // Within the game, and with an addition
        assert_eq!(m.move_to(0, 8), Some(3));
        assert_eq!(m.move_to(10, 8), Some(0));
        assert_eq!((m.get(5), m.get(8), m.get(2)), (Some(3), Some(10), Some(0)));
        // No hole in the pages of the game
        assert!(!m.can_move(1, 0) && !m.can_remove(1) && !m.can_move(1, 9));
        m.move_to(1, 0);
        assert_eq!((m.remove(1), m.place(1)), (None, Some(6)));
        // A track of the game leaves the additional page, and comes back.
        assert_eq!((m.remove(0), m.out()), (None, vec![0]));
        assert_eq!(m.remove(10), Some(0));
        assert_eq!((m.get(8), m.out()), (Some(0), vec![]));
        // From the additional page
        m.move_to(11, 6);
        assert_eq!(m.place(1), Some(4));
        assert_eq!((m.remove(11), m.get(4), m.get(6)), (Some(1), None, Some(1)));
        assert!(m.is_changed());
        m.move_to(0, 5);
        assert!(!m.is_changed());
    }

    #[test]
    fn every_place_of_the_game_stays_filled() {
        let mut m = Menu::new((0..6).collect(), 4, [(0, 100), (3, 101), (7, 102)]);
        let mut seed = 7u32;
        for _ in 0..5000 {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            let (a, b) = ((seed >> 8) as usize % 12, (seed >> 16) as usize % 10);
            let t = if a < 6 { a as i32 } else { 94 + a as i32 };
            if seed >> 28 == 0 { m.remove(t); } else { m.move_to(t, b); }
            if let (true, Some(&s)) = (seed >> 28 == 1 && m.place(t).is_none(), m.free().first()) { m.put(s, t); }
            assert!((4..10).all(|s| m.get(s).is_some()));
            let mut all: Vec<i32> = m.entries().map(|e| e.1).collect();
            all.sort();
            let n = all.len();
            all.dedup();
            assert_eq!(all.len(), n);
        }
    }
}
