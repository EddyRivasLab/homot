//! The loaded data and what the user has selected in it: GraphData and
//! SearchData from main.dart, without the UI.

use std::collections::HashMap;

use crate::radial::max_depth_below;
use crate::{find_hits_below_node, Hit, Node, SearchResults, SigCategory};

/// The taxonomy graph, the node at the center of the display, the history of
/// centers, and nodes the user has removed (GraphData).
pub struct GraphState {
    pub graph: HashMap<i64, Node>,
    /// Root of the whole graph (not of the part displayed).
    pub graph_root: i64,
    pub depth: u32,
    /// How many levels below the displayed root to draw.
    pub max_levels: u32,
    history: Vec<i64>,
    history_index: usize,
    deleted: Vec<i64>,
    generation: u64,
}

impl GraphState {
    pub fn new(graph: HashMap<i64, Node>, root: i64, depth: u32) -> Self {
        Self {
            graph,
            graph_root: root,
            depth,
            max_levels: depth.saturating_sub(1).max(1),
            history: vec![root],
            history_index: 0,
            deleted: Vec::new(),
            generation: 0,
        }
    }

    /// Changes whenever nodes are removed or restored.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn current_root(&self) -> i64 {
        self.history[self.history_index]
    }

    pub fn node(&self, id: i64) -> Option<&Node> {
        self.graph.get(&id)
    }

    pub fn name(&self, id: i64) -> &str {
        self.graph.get(&id).map_or("(unknown)", |n| n.name.as_str())
    }

    pub fn history(&self) -> &[i64] {
        &self.history
    }

    pub fn history_index(&self) -> usize {
        self.history_index
    }

    pub fn deleted(&self) -> &[i64] {
        &self.deleted
    }

    /// Whether a subtree (not the whole graph) is displayed.
    pub fn subtree_shown(&self) -> bool {
        self.current_root() != self.graph_root
    }

    /// Rings actually drawn: the requested number, limited by the depth below
    /// the current root ("Levels Shown" on the graph page).
    pub fn levels_shown(&self) -> u32 {
        let root = self.current_root();
        let rank = self.graph.get(&root).map_or(0, |n| n.ranknum);
        self.max_levels.min(max_depth_below(&self.graph, root).saturating_sub(rank))
    }

    /// Makes `node` the center of the display, discarding any forward history
    /// (popPastIndex + addRoot).  Returns false if nothing changed.
    pub fn select(&mut self, node: i64) -> bool {
        if node == self.current_root() || !self.graph.contains_key(&node) {
            return false;
        }
        self.history.truncate(self.history_index + 1);
        self.history.push(node);
        self.history_index += 1;
        true
    }

    /// Moves to entry `i` of the history.  Returns whether the center changed.
    pub fn go_to(&mut self, i: usize) -> bool {
        if i >= self.history.len() {
            return false;
        }
        let old = self.current_root();
        self.history_index = i;
        self.current_root() != old
    }

    pub fn back(&mut self) -> bool {
        self.history_index > 0 && self.go_to(self.history_index - 1)
    }

    pub fn forward(&mut self) -> bool {
        self.go_to(self.history_index + 1)
    }

    /// Nodes that can be removed: not the graph root or the displayed root.
    pub fn can_delete(&self, id: i64) -> bool {
        self.graph.get(&id).is_some_and(|n| n.taxid != n.parent) && id != self.current_root() && !self.deleted.contains(&id)
    }

    /// Adds `delta` to the hits below `from` and each ancestor still attached to it.
    fn adjust_hits_up(&mut self, from: i64, delta: i64) -> Option<i64> {
        let mut id = from;
        self.graph.get_mut(&id)?.hits_below += delta;
        loop {
            let n = &self.graph[&id];
            if n.parent == n.taxid {
                return None; // reached the root
            }
            let child = id;
            id = n.parent;
            let parent = self.graph.get_mut(&id)?;
            if !parent.children.contains(&child) {
                return Some(id); // chain broken by an earlier removal
            }
            parent.hits_below += delta;
        }
    }

    /// Removes a node (and so its subtree) from the display, subtracting its
    /// hits from its ancestors, and drops history entries at or below it.
    pub fn delete_node(&mut self, id: i64) -> bool {
        if !self.can_delete(id) {
            return false;
        }
        let (parent, removed) = {
            let n = &self.graph[&id];
            (n.parent, n.hits_below)
        };
        self.deleted.push(id);
        self.graph.get_mut(&parent).unwrap().children.retain(|&c| c != id);
        self.adjust_hits_up(parent, -removed);
        self.prune_history(id);
        self.generation += 1;
        true
    }

    /// Puts a removed node back.  Returns false if it wasn't removed.  (If an
    /// ancestor was also removed, it reappears when that ancestor is restored.)
    pub fn restore_node(&mut self, id: i64) -> bool {
        let Some(pos) = self.deleted.iter().position(|&d| d == id) else { return false };
        let (parent, restored) = {
            let n = &self.graph[&id];
            (n.parent, n.hits_below)
        };
        self.graph.get_mut(&parent).unwrap().children.push(id);
        self.adjust_hits_up(parent, restored);
        self.deleted.remove(pos);
        self.generation += 1;
        true
    }

    /// True if `node` is `removed` or one of its descendants, following the
    /// parent links (which removal leaves in place).
    fn is_at_or_below(&self, node: i64, removed: i64) -> bool {
        let mut id = node;
        loop {
            if id == removed {
                return true;
            }
            match self.graph.get(&id) {
                Some(n) if n.parent != n.taxid => id = n.parent,
                _ => return false,
            }
        }
    }

    /// Removes history entries at or below a removed node, merges neighbours
    /// left identical, and keeps the index on the same entry (or the nearest
    /// earlier one).
    fn prune_history(&mut self, removed: i64) {
        let mut kept: Vec<i64> = Vec::new();
        let mut new_index = 0;
        for (i, &id) in self.history.iter().enumerate() {
            if !self.is_at_or_below(id, removed) && kept.last() != Some(&id) {
                kept.push(id);
            }
            if i == self.history_index {
                new_index = kept.len().saturating_sub(1);
            }
        }
        if kept.is_empty() {
            kept.push(self.graph_root);
        }
        self.history = kept;
        self.history_index = new_index.min(self.history.len() - 1);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedBy {
    None,
    /// A domain structure among all hits.
    Structure,
    /// Everything under the displayed subtree's root.
    Subtree,
    /// A domain structure within the displayed subtree.
    SubtreeStructure,
}

/// Search results and the current selection (SearchData).
pub struct SearchState {
    pub hits: Vec<Hit>,
    pub hit_structures: Vec<u32>,
    pub structures: Vec<String>,
    pub domains_contained: Vec<String>,
    /// Hits grouped by domain structure, over the whole graph.
    pub root_hits: Vec<SigCategory>,
    /// Hits grouped by domain structure, under the displayed subtree's root.
    pub current_hits: Vec<SigCategory>,
    /// All hits under the displayed subtree's root, by E-value.
    pub current_by_evalue: Vec<i64>,
    pub selected_by: SelectedBy,
    /// Index into root_hits or current_hits, depending on selected_by.
    pub selected_structure: Option<usize>,
    pub selected_hit: Option<usize>,
    generation: u64,
}

impl SearchState {
    pub fn new(r: &mut SearchResults) -> Self {
        Self {
            hits: std::mem::take(&mut r.hits),
            hit_structures: std::mem::take(&mut r.hit_structures),
            structures: std::mem::take(&mut r.structures),
            domains_contained: std::mem::take(&mut r.domains_contained),
            root_hits: std::mem::take(&mut r.root_hits),
            current_hits: Vec::new(),
            current_by_evalue: Vec::new(),
            selected_by: SelectedBy::None,
            selected_structure: None,
            selected_hit: None,
            generation: 0,
        }
    }

    /// Changes whenever the contents of any hit list change, so pages can
    /// re-lay out (and reset scrolling).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Selects everything under the displayed root (_selectSubtree).
    pub fn select_subtree(&mut self, g: &GraphState) -> Result<(), String> {
        let r = find_hits_below_node(g.current_root(), &g.graph, &self.hit_structures)?;
        self.current_by_evalue = r.hits;
        self.current_hits = r.categories;
        self.selected_by = SelectedBy::Subtree;
        self.selected_structure = None;
        self.generation += 1;
        Ok(())
    }

    /// Selects one domain structure from a structure page.
    pub fn select_structure(&mut self, from: SelectedBy, index: usize) {
        self.selected_by = from;
        self.selected_structure = Some(index);
        self.generation += 1;
    }

    /// Recomputes the hit lists after nodes were removed or restored, keeping
    /// the selection where possible (_refreshSubtreeHits + refreshHits).
    pub fn refresh(&mut self, g: &GraphState) -> Result<(), String> {
        let root = find_hits_below_node(g.graph_root, &g.graph, &self.hit_structures)?;
        let current = if g.subtree_shown() { find_hits_below_node(g.current_root(), &g.graph, &self.hit_structures)? } else { root.clone() };
        let remap = |old: &[SigCategory], new: &[SigCategory], i: Option<usize>| {
            let sig = old.get(i?)?.signature;
            new.iter().position(|c| c.signature == sig)
        };
        match self.selected_by {
            SelectedBy::SubtreeStructure => match remap(&self.current_hits, &current.categories, self.selected_structure) {
                Some(i) => self.selected_structure = Some(i),
                None => {
                    self.selected_structure = None;
                    self.selected_by = SelectedBy::Subtree;
                }
            },
            SelectedBy::Structure => match remap(&self.root_hits, &root.categories, self.selected_structure) {
                Some(i) => self.selected_structure = Some(i),
                None => {
                    self.selected_structure = None;
                    self.selected_by = SelectedBy::None;
                }
            },
            _ => {}
        }
        // a selected hit that's no longer in the graph is deselected
        if let Some(h) = self.selected_hit {
            if !root.hits.contains(&(h as i64)) {
                self.selected_hit = None;
            }
        }
        self.root_hits = root.categories;
        self.current_hits = current.categories;
        self.current_by_evalue = current.hits;
        self.generation += 1;
        Ok(())
    }

    /// The hits on the "selected hits by E-value" page.
    pub fn selected_hits(&self) -> &[i64] {
        fn cat(cats: &[SigCategory], i: Option<usize>) -> &[i64] {
            i.and_then(|i| cats.get(i)).map_or(&[], |c| &c.hits)
        }
        match self.selected_by {
            SelectedBy::Subtree => &self.current_by_evalue,
            SelectedBy::SubtreeStructure => cat(&self.current_hits, self.selected_structure),
            SelectedBy::Structure => cat(&self.root_hits, self.selected_structure),
            SelectedBy::None => &[],
        }
    }

    /// The selected domain structure's description, if one is selected.
    pub fn selected_structure_name(&self) -> Option<&str> {
        let cats = match self.selected_by {
            SelectedBy::SubtreeStructure => &self.current_hits,
            SelectedBy::Structure => &self.root_hits,
            _ => return None,
        };
        let c = cats.get(self.selected_structure?)?;
        self.structures.get(c.signature as usize).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(taxid: i64, parent: i64, ranknum: u32, hits_below: i64, children: Vec<i64>, hits: Vec<i64>) -> Node {
        Node { taxid, parent, children, rank: String::new(), ranknum, name: format!("n{taxid}"), hits_below, hits, my_arc_start: 0.0, my_arc_end: 0.0 }
    }

    /// 1 -> {2 -> {4, 5}, 3}; hits: 4 has hits 0,1; 5 has 2; 3 has 3
    fn graph() -> GraphState {
        let g: HashMap<i64, Node> = [
            node(1, 1, 0, 4, vec![2, 3], vec![]),
            node(2, 1, 1, 3, vec![4, 5], vec![]),
            node(3, 1, 1, 1, vec![], vec![3]),
            node(4, 2, 2, 2, vec![], vec![0, 1]),
            node(5, 2, 2, 1, vec![], vec![2]),
        ]
        .into_iter()
        .map(|n| (n.taxid, n))
        .collect();
        GraphState::new(g, 1, 3)
    }

    #[test]
    fn history_navigation() {
        let mut g = graph();
        assert_eq!(g.max_levels, 2);
        assert!(!g.select(1)); // already the center
        assert!(g.select(2));
        assert!(g.select(4));
        assert!(g.back());
        assert_eq!(g.current_root(), 2);
        assert!(g.select(5)); // discards the forward entry (4)
        assert_eq!(g.history(), &[1, 2, 5]);
        assert!(!g.forward());
        assert!(g.go_to(0));
        assert_eq!(g.current_root(), 1);
        assert!(!g.back());
        assert!(!g.subtree_shown());
    }

    #[test]
    fn delete_and_restore_update_hits_and_history() {
        let mut g = graph();
        g.select(2);
        g.select(4);
        g.go_to(0);
        assert!(!g.can_delete(1)); // graph root
        assert!(g.delete_node(2));
        assert_eq!(g.graph[&1].children, vec![3]);
        assert_eq!(g.graph[&1].hits_below, 1);
        assert_eq!(g.history(), &[1]); // 2 and 4 were under the removed node
        assert_eq!(g.deleted(), &[2]);
        assert!(!g.delete_node(2)); // already removed
        let gen = g.generation();
        assert!(g.restore_node(2));
        assert!(g.generation() > gen);
        assert_eq!(g.graph[&1].hits_below, 4);
        assert_eq!(g.graph[&1].children, vec![3, 2]);
        assert!(g.deleted().is_empty());
        assert!(!g.restore_node(2));
    }

    #[test]
    fn nested_removal_and_restore_order() {
        let mut g = graph();
        g.delete_node(4); // 2 loses 2 hits, 1 too
        assert_eq!((g.graph[&2].hits_below, g.graph[&1].hits_below), (1, 2));
        g.delete_node(2);
        assert_eq!(g.graph[&1].hits_below, 1);
        // restoring 4 while 2 is still removed only updates 2
        g.restore_node(4);
        assert_eq!((g.graph[&2].hits_below, g.graph[&1].hits_below), (3, 1));
        g.restore_node(2);
        assert_eq!(g.graph[&1].hits_below, 4);
    }

    #[test]
    fn cannot_delete_displayed_root() {
        let mut g = graph();
        g.select(2);
        assert!(!g.can_delete(2));
        assert!(g.can_delete(4));
        assert_eq!(g.levels_shown(), 1);
    }

    fn search() -> SearchState {
        let mut r = SearchResults {
            succeeded: true,
            message: String::new(),
            depth: 3,
            root: 1,
            graph: HashMap::new(),
            hits: Vec::new(),
            hit_structures: vec![0, 0, 1, 1],
            structures: vec!["A".into(), "B".into()],
            domains_contained: Vec::new(),
            root_hits: Vec::new(),
        };
        SearchState::new(&mut r)
    }

    #[test]
    fn subtree_selection_and_refresh() {
        let mut g = graph();
        let mut s = search();
        s.refresh(&g).unwrap();
        assert_eq!(s.root_hits.len(), 2);
        g.select(2);
        s.select_subtree(&g).unwrap();
        assert_eq!(s.selected_by, SelectedBy::Subtree);
        let mut sel = s.selected_hits().to_vec();
        sel.sort();
        assert_eq!(sel, vec![0, 1, 2]);

        // pick structure "B" (hit 2 only, under node 5) within the subtree
        let b = s.current_hits.iter().position(|c| s.structures[c.signature as usize] == "B").unwrap();
        s.select_structure(SelectedBy::SubtreeStructure, b);
        assert_eq!(s.selected_hits(), &[2]);
        assert_eq!(s.selected_structure_name(), Some("B"));
        s.selected_hit = Some(2);

        // removing node 5 removes the only "B" hit under the subtree: falls back to the subtree
        g.delete_node(5);
        s.refresh(&g).unwrap();
        assert_eq!(s.selected_by, SelectedBy::Subtree);
        assert_eq!(s.selected_hit, None);
        let mut sel = s.selected_hits().to_vec();
        sel.sort();
        assert_eq!(sel, vec![0, 1]);
    }
}
