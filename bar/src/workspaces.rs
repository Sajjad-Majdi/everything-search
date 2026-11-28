//! Workspaces (far left of the bar): a workspace is a set of windows. Switching hides the other workspaces'
//! windows and shows this one's (komorebi-style). New windows join the current workspace; deleting a workspace
//! never closes windows (they move to the current one).
//!
//! Crash safety: every hidden window is written to the data folder (`taskbar::save_hidden_windows`), and the
//! guard / `rtb restore-taskbar` / a clean quit show them all again.

#[derive(Clone, Debug, PartialEq)]
pub struct Ws {
    pub name: String,
    pub wins: Vec<isize>,
}

#[derive(Clone, Debug)]
pub struct Workspaces {
    pub list: Vec<Ws>,
    pub cur: usize,
}

impl Workspaces {
    pub fn new(names: &[String]) -> Workspaces {
        let mut list: Vec<Ws> = names.iter().filter(|n| !n.trim().is_empty()).map(|n| Ws { name: n.clone(), wins: vec![] }).collect();
        if list.is_empty() {
            list.push(Ws { name: "Main".into(), wins: vec![] });
        }
        Workspaces { list, cur: 0 }
    }

    pub fn names(&self) -> Vec<String> {
        self.list.iter().map(|w| w.name.clone()).collect()
    }

    fn owner(&self, h: isize) -> Option<usize> {
        self.list.iter().position(|w| w.wins.contains(&h))
    }

    /// Bring the lists up to date: windows that no longer exist leave; visible windows that belong to no
    /// workspace join the current one. Hidden windows (other workspaces) are kept while they exist.
    pub fn sync(&mut self, visible: &[isize], exists: impl Fn(isize) -> bool) {
        for w in &mut self.list {
            w.wins.retain(|&h| exists(h));
        }
        for &h in visible {
            if self.owner(h).is_none() {
                let c = self.cur;
                self.list[c].wins.push(h);
            }
        }
    }

    /// Switch to `to`: (windows to hide, windows to show).
    pub fn switch(&mut self, to: usize) -> (Vec<isize>, Vec<isize>) {
        if to >= self.list.len() || to == self.cur {
            return (vec![], vec![]);
        }
        let hide = self.list[self.cur].wins.clone();
        let show = self.list[to].wins.clone();
        self.cur = to;
        (hide, show)
    }

    /// A new, empty workspace ("Workspace N"); returns its index.
    pub fn add(&mut self) -> usize {
        let mut n = self.list.len() + 1;
        while self.list.iter().any(|w| w.name == format!("Workspace {n}")) {
            n += 1;
        }
        self.list.push(Ws { name: format!("Workspace {n}"), wins: vec![] });
        self.list.len() - 1
    }

    /// Delete workspace `i` (not the last one): its windows move to the current workspace (or the first one
    /// left when `i` is current). Returns the windows that must be shown now.
    pub fn remove(&mut self, i: usize) -> Vec<isize> {
        if self.list.len() <= 1 || i >= self.list.len() {
            return vec![];
        }
        let was_cur = i == self.cur;
        let gone = self.list.remove(i);
        if self.cur > i || self.cur >= self.list.len() {
            self.cur = self.cur.saturating_sub(1);
        }
        let c = self.cur;
        // deleting the current one makes another current: its own (hidden) windows come back too
        let mut show = gone.wins.clone();
        if was_cur {
            show.extend(self.list[c].wins.iter().copied());
        }
        self.list[c].wins.extend(gone.wins.iter().copied());
        show
    }

    /// Every window of the workspaces that are not shown.
    /// Every window joins the current workspace (leaving workspaces for Windows' desktops or nothing).
    pub fn merge_all(&mut self) {
        let all: Vec<isize> = self.list.iter().flat_map(|w| w.wins.iter().copied()).collect();
        for w in &mut self.list {
            w.wins.clear();
        }
        let c = self.cur;
        self.list[c].wins = all;
    }

    pub fn hidden(&self) -> Vec<isize> {
        self.list.iter().enumerate().filter(|(i, _)| *i != self.cur).flat_map(|(_, w)| w.wins.iter().copied()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delete_current_shows_the_new_current() {
        let mut w = Workspaces::new(&["Main".into()]);
        w.sync(&[1, 2], |_| true);
        let b = w.add();
        let _ = w.switch(b);
        w.sync(&[3, 4], |_| true);
        let show = w.remove(b);
        assert_eq!(w.cur, 0);
        let mut show = show;
        show.sort();
        assert_eq!(show, vec![1, 2, 3, 4]);
        assert!(w.hidden().is_empty());
    }
    #[test]
    fn switch_hides_and_shows() {
        let mut w = Workspaces::new(&["Main".into()]);
        w.sync(&[1, 2], |_| true);
        let b = w.add();
        assert_eq!(w.switch(b), (vec![1, 2], vec![]));
        // a new window opened while "Workspace 2" is current joins it
        w.sync(&[3], |_| true);
        assert_eq!(w.list[1].wins, vec![3]);
        assert_eq!(w.hidden(), vec![1, 2]);
        assert_eq!(w.switch(0), (vec![3], vec![1, 2]));
        assert_eq!(w.switch(0), (vec![], vec![]));
    }
    #[test]
    fn closed_windows_leave_hidden_ones_stay() {
        let mut w = Workspaces::new(&[]);
        assert_eq!(w.names(), vec!["Main".to_string()]);
        w.sync(&[1, 2], |_| true);
        let b = w.add();
        w.switch(b);
        // 1 and 2 are hidden (not in the visible list) but still exist: they stay in Main
        w.sync(&[], |h| h != 2);
        assert_eq!(w.list[0].wins, vec![1]);
    }
    #[test]
    fn delete_never_closes_windows() {
        let mut w = Workspaces::new(&["Main".into(), "AIVA".into()]);
        w.sync(&[1], |_| true);
        w.switch(1);
        w.sync(&[5], |_| true);
        w.switch(0);
        let show = w.remove(1);
        assert_eq!(show, vec![5]);
        assert_eq!(w.list.len(), 1);
        assert_eq!(w.list[0].wins, vec![1, 5]);
        assert!(w.remove(0).is_empty()); // the last one stays
    }
}
