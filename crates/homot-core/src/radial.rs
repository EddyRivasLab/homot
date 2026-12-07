//! Toolkit-independent pieces of the radial taxonomy display: assigning each
//! node an arc of the circle, and mapping a point back to the node drawn there.
//! Ported from graph_painter.dart (drawNode's arc assignment and TrackRegions).
//!
//! Angles are in radians, measured clockwise from the positive x axis with y
//! pointing down (screen convention), and are relative to the graph, i.e.
//! before any display rotation is applied.

use std::collections::HashMap;
use std::f64::consts::PI;

use crate::Node;

/// The children of the displayed root are each given at least 1/MIN_ARC_FRAC of
/// the circle, so that taxa with few hits don't vanish.
pub const MIN_ARC_FRAC: f64 = 100.0;

/// Deepest rank number at or below `root` (iterative version of maxDepthBelowRoot).
pub fn max_depth_below(graph: &HashMap<i64, Node>, root: i64) -> u32 {
    let mut depth = 0;
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if let Some(node) = graph.get(&id) {
            depth = depth.max(node.ranknum);
            stack.extend(node.children.iter().copied());
        }
    }
    depth
}

/// Assigns an arc (start, end) to `root` and every descendant whose parent's
/// rank is below `max_level`.  `root` gets the full circle.  Each node's arc is
/// split among its children in proportion to their hits_below, except that the
/// root's children are each treated as having at least 1/MIN_ARC_FRAC of the hits.
pub fn layout_arcs(graph: &HashMap<i64, Node>, root: i64, max_level: u32) -> HashMap<i64, (f64, f64)> {
    let mut arcs = HashMap::new();
    if !graph.contains_key(&root) {
        return arcs;
    }
    arcs.insert(root, (0.0, 2.0 * PI));
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let node = &graph[&id];
        if node.ranknum >= max_level || node.children.is_empty() {
            continue;
        }
        let (arc_start, arc_end) = arcs[&id];
        let child_hits = |c: &i64| graph.get(c).map_or(0, |n| n.hits_below);
        // A node's hits_below includes hits assigned directly to it, so sum the children's.
        let mut hits_below: i64 = node.children.iter().map(child_hits).sum::<i64>().max(1);
        let min_nodes_below = if id == root {
            (hits_below as f64 / MIN_ARC_FRAC).round() as i64
        } else {
            0
        };
        for c in &node.children {
            let h = child_hits(c);
            if h < min_nodes_below {
                hits_below += min_nodes_below - h;
            }
        }
        let arc_per_child = (arc_end - arc_start) / hits_below as f64;
        let mut last_end = arc_start;
        let last = node.children.len() - 1;
        for (i, c) in node.children.iter().enumerate() {
            let end = if i == last {
                arc_end // force the last child to end exactly at the parent's end
            } else {
                last_end + arc_per_child * child_hits(c).max(min_nodes_below) as f64
            };
            arcs.insert(*c, (last_end, end));
            last_end = end;
            if graph.contains_key(c) {
                stack.push(*c);
            }
        }
    }
    arcs
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub start_angle: f64,
    pub end_angle: f64,
    pub node_id: i64,
}

/// The regions drawn at each ring ("level") of the graph, kept sorted by start
/// angle so that a point can be mapped to a node with a binary search.
/// Level 0 is the root circle; level k is the ring between
/// root_radius + (k-1)*rad_per_level and root_radius + k*rad_per_level.
#[derive(Clone, Debug, Default)]
pub struct TrackRegions {
    levels: Vec<Vec<Region>>,
}

impl TrackRegions {
    pub fn new(num_levels: usize) -> Self {
        Self { levels: vec![Vec::new(); num_levels] }
    }

    pub fn num_levels(&self) -> usize {
        self.levels.len()
    }

    /// Panics if `level` is out of range, like the Dart version's RangeError.
    pub fn add_region(&mut self, level: usize, region: Region) {
        let regions = &mut self.levels[level];
        // The common case is adding in order, so check the end first.
        if regions.last().is_none_or(|r| r.start_angle <= region.start_angle) {
            regions.push(region);
        } else {
            let i = regions.partition_point(|r| r.start_angle <= region.start_angle);
            regions.insert(i, region);
        }
    }

    /// The node drawn at the point (dx, dy), given relative to the graph's center
    /// in the same units as the radii, and with the display rotation already
    /// removed.  None if the point isn't on any node.
    pub fn find_node(&self, dx: f64, dy: f64, rad_per_level: f64, root_radius: f64) -> Option<i64> {
        if self.levels.is_empty() {
            return None;
        }
        let radius = dx.hypot(dy);
        let level = if radius <= root_radius {
            0
        } else {
            if !(rad_per_level > 0.0 && rad_per_level.is_finite()) {
                return None; // no rings laid out; only the root circle is clickable
            }
            ((radius - root_radius) / rad_per_level).ceil() as usize
        };
        let regions = self.levels.get(level)?;
        let angle = dy.atan2(dx).rem_euclid(2.0 * PI);
        // Levels aren't necessarily fully covered, so the last region starting
        // at or before the angle may not contain it.
        let i = regions.partition_point(|r| r.start_angle <= angle);
        let r = regions.get(i.checked_sub(1)?)?;
        (angle <= r.end_angle).then_some(r.node_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(taxid: i64, parent: i64, ranknum: u32, hits_below: i64, children: Vec<i64>) -> Node {
        Node {
            taxid,
            parent,
            children,
            rank: String::new(),
            ranknum,
            name: format!("n{taxid}"),
            hits_below,
            hits: Vec::new(),
            my_arc_start: 0.0,
            my_arc_end: 0.0,
        }
    }

    /// root(1) -> {2 (hits 990) -> {4 (990)}, 3 (hits 10)}
    fn sample() -> HashMap<i64, Node> {
        [
            node(1, 1, 0, 1000, vec![2, 3]),
            node(2, 1, 1, 990, vec![4]),
            node(3, 1, 1, 10, vec![]),
            node(4, 2, 2, 990, vec![]),
        ]
        .into_iter()
        .map(|n| (n.taxid, n))
        .collect()
    }

    #[test]
    fn arcs_partition_parent_and_respect_minimum() {
        let g = sample();
        let arcs = layout_arcs(&g, 1, 2);
        assert_eq!(arcs[&1], (0.0, 2.0 * PI));
        let (s2, e2) = arcs[&2];
        let (s3, e3) = arcs[&3];
        assert_eq!(s2, 0.0);
        assert_eq!(e2, s3);
        assert_eq!(e3, 2.0 * PI);
        // 10 hits is exactly the 1% minimum, so the child keeps its proportional share
        assert!(((e3 - s3) - 2.0 * PI * 10.0 / 1000.0).abs() < 1e-12);
        // grandchild fills its parent's arc
        assert_eq!(arcs[&4], arcs[&2]);
    }

    #[test]
    fn small_root_children_are_enlarged() {
        let mut g = sample();
        g.get_mut(&2).unwrap().hits_below = 999;
        g.get_mut(&3).unwrap().hits_below = 1;
        let arcs = layout_arcs(&g, 1, 2);
        let (s3, e3) = arcs[&3];
        assert!((e3 - s3) > 2.0 * PI / MIN_ARC_FRAC * 0.9);
    }

    #[test]
    fn layout_stops_at_max_level() {
        let g = sample();
        let arcs = layout_arcs(&g, 1, 1);
        assert!(arcs.contains_key(&2));
        assert!(!arcs.contains_key(&4));
        assert_eq!(max_depth_below(&g, 1), 2);
    }

    #[test]
    fn find_node_by_ring_and_angle() {
        let mut tr = TrackRegions::new(3);
        tr.add_region(0, Region { start_angle: 0.0, end_angle: 2.0 * PI, node_id: 1 });
        tr.add_region(1, Region { start_angle: PI, end_angle: 2.0 * PI, node_id: 3 });
        tr.add_region(1, Region { start_angle: 0.0, end_angle: PI, node_id: 2 }); // out of order
        tr.add_region(2, Region { start_angle: 0.0, end_angle: PI, node_id: 4 });
        // root circle radius 5, rings 10 wide
        assert_eq!(tr.find_node(1.0, 1.0, 10.0, 5.0), Some(1));
        assert_eq!(tr.find_node(10.0, 1.0, 10.0, 5.0), Some(2)); // below the x axis = clockwise
        assert_eq!(tr.find_node(10.0, -1.0, 10.0, 5.0), Some(3));
        assert_eq!(tr.find_node(0.0, 20.0, 10.0, 5.0), Some(4));
        assert_eq!(tr.find_node(0.0, -20.0, 10.0, 5.0), None); // uncovered part of ring 2
        assert_eq!(tr.find_node(100.0, 0.0, 10.0, 5.0), None); // outside the graph
        assert_eq!(TrackRegions::new(0).find_node(0.0, 0.0, 1.0, 1.0), None);
    }
}
