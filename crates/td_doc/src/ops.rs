//! Editing operations on a map and selection. Callers wrap these in `Document::edit` for undo.

use std::collections::{BTreeMap, BTreeSet};

use td_core::{Aabb, DMat4, DQuat, DVec3, NodeId};
use td_geom::{Brush, FaceData, Mesh, csg};

use crate::entity::Entity;
use crate::map::{Group, Map, Node, NodeKind};
use crate::selection::Selection;

/// Nodes an edit replaced, each with the nodes that took its place, empty when it was removed.
pub type Replaced = BTreeMap<NodeId, Vec<NodeId>>;

#[derive(Clone, Copy, Debug)]
pub struct EditOptions {
    pub uv_lock: bool,
    pub grid: f64,
}

impl Default for EditOptions {
    fn default() -> Self {
        Self { uv_lock: true, grid: 16.0 }
    }
}

/// Top level selected nodes that are not inside another selected node.
pub fn selection_roots(map: &Map, sel: &Selection) -> Vec<NodeId> {
    sel.nodes.iter().copied().filter(|id| !map.ancestors(*id).iter().any(|a| sel.nodes.contains(a))).collect()
}

pub fn delete_selection(map: &mut Map, sel: &mut Selection) -> usize {
    let roots = selection_roots(map, sel);
    let parents = remove_nodes(map, &roots);
    remove_empty_containers(map, parents);
    sel.clear();
    roots.len()
}

/// Removes the nodes and returns their former parents, for [`remove_empty_containers`] once any replacements are in.
fn remove_nodes(map: &mut Map, ids: &[NodeId]) -> BTreeSet<NodeId> {
    let mut parents = BTreeSet::new();
    for id in ids {
        if let Some(p) = map.get(*id).and_then(|n| n.parent) {
            parents.insert(p);
        }

        map.remove(*id);
    }

    parents
}

/// Groups and brush entities that lost all children are removed, like TrenchBroom does.
/// Candidates are former parents of removed nodes, so an empty entity among them was a brush entity.
fn remove_empty_containers(map: &mut Map, mut candidates: BTreeSet<NodeId>) {
    while let Some(id) = candidates.pop_first() {
        let Some(node) = map.get(id) else { continue };
        if node.children.is_empty() && matches!(node.kind, NodeKind::Group(_) | NodeKind::Entity(_)) {
            let parent = node.parent;
            map.remove(id);
            if let Some(p) = parent {
                candidates.insert(p);
            }
        }
    }
}

pub fn translate_nodes(map: &mut Map, ids: &[NodeId], offset: DVec3, opts: EditOptions) {
    for id in ids {
        let Some(node) = map.get_mut(*id) else { continue };
        match &mut node.kind {
            NodeKind::Brush(b) => *b = b.translated(offset, opts.uv_lock),
            NodeKind::Mesh(m) => *m = m.translated(offset, opts.uv_lock),
            NodeKind::Terrain(t) => *t = t.translated(offset),
            NodeKind::Scatter(s) => s.transform(&DMat4::from_translation(offset)),
            NodeKind::Entity(e) => {
                if node.children.is_empty() {
                    e.origin = td_core::snap_vec(e.origin + offset);
                }
            }
            NodeKind::Instance(i) => i.origin = td_core::snap_vec(i.origin + offset),
            _ => {}
        }
    }
}

pub fn transform_nodes(map: &mut Map, ids: &[NodeId], m: &DMat4, opts: EditOptions) {
    for id in ids {
        let Some(node) = map.get_mut(*id) else { continue };
        let leaf = node.children.is_empty();
        match &mut node.kind {
            NodeKind::Brush(b) => *b = b.transformed(m, opts.uv_lock),
            NodeKind::Mesh(mesh) => *mesh = mesh.transformed(m, opts.uv_lock),
            NodeKind::Terrain(t) => *t = t.transformed(m),
            NodeKind::Scatter(s) => s.transform(m),
            NodeKind::Entity(e) if leaf => e.transform_by(m),
            NodeKind::Instance(i) => {
                let mut e = Entity::new("");
                e.origin = i.origin;
                e.angles = i.angles;
                e.transform_by(m);
                i.origin = e.origin;
                i.angles = e.angles;
            }
            _ => {}
        }
    }
}

/// Whether `roots` or anything under them is a node that must stay where it is, see [`NodeKind::is_pinned`].
pub fn holds_pinned(map: &Map, roots: &[NodeId]) -> bool {
    roots.iter().flat_map(|id| std::iter::once(*id).chain(map.descendants(*id))).any(|id| map.get(id).is_some_and(|n| n.kind.is_pinned()))
}

pub fn translate_selection(map: &mut Map, sel: &Selection, offset: DVec3, opts: EditOptions) {
    let ids = sel.transformables(map);
    translate_nodes(map, &ids, offset, opts);
    update_group_transforms(map, sel, &DMat4::from_translation(offset));
}

pub fn transform_selection(map: &mut Map, sel: &Selection, m: &DMat4, opts: EditOptions) {
    let ids = sel.transformables(map);
    transform_nodes(map, &ids, m, opts);
    update_group_transforms(map, sel, m);
}

/// Linked groups moved as a whole remember their placement, so edits inside them propagate with the right offset.
pub(crate) fn update_group_transforms(map: &mut Map, sel: &Selection, m: &DMat4) {
    let mut groups: BTreeSet<NodeId> = BTreeSet::new();
    for id in &sel.nodes {
        for g in std::iter::once(*id).chain(map.descendants(*id)) {
            if matches!(map.get(g).map(|n| &n.kind), Some(NodeKind::Group(gr)) if gr.link_id.is_some()) {
                groups.insert(g);
            }
        }
    }

    for g in groups {
        if let Some(Node { kind: NodeKind::Group(group), .. }) = map.get_mut(g) {
            group.transform = *m * group.transform;
        }
    }
}

/// Rotation about `center` around `axis` by `degrees`.
pub fn rotation_about(center: DVec3, axis: DVec3, degrees: f64) -> DMat4 {
    DMat4::from_translation(center) * DMat4::from_quat(DQuat::from_axis_angle(axis.normalize(), degrees.to_radians())) * DMat4::from_translation(-center)
}

/// Turns about `center` by `degrees` about X, Y and Z, in Godot's YXZ order like entity angles.
pub fn turn_about(center: DVec3, degrees: DVec3) -> DMat4 {
    let q = DQuat::from_euler(td_core::EulerRot::YXZ, degrees.y.to_radians(), degrees.x.to_radians(), degrees.z.to_radians());
    DMat4::from_translation(center) * DMat4::from_quat(q) * DMat4::from_translation(-center)
}

/// Scales by `factors` about `center`. A negative factor mirrors that axis.
pub fn scale_about(center: DVec3, factors: DVec3) -> DMat4 {
    DMat4::from_translation(center) * DMat4::from_scale(factors) * DMat4::from_translation(-center)
}

pub fn flip_about(center: DVec3, axis: usize) -> DMat4 {
    let mut s = DVec3::ONE;
    s[axis] = -1.0;
    scale_about(center, s)
}

/// Scales from `old` bounds to `new` bounds.
pub fn scale_bounds(old: &Aabb, new: &Aabb) -> DMat4 {
    let os = old.size().max(DVec3::splat(1e-9));
    let s = new.size() / os;
    DMat4::from_translation(new.min) * DMat4::from_scale(s) * DMat4::from_translation(-old.min)
}

/// Shear that slides the `max` or min side of `bounds` perpendicular to `axis` by `offset` while the opposite side
/// stays put, so a box becomes a parallelepiped. `offset[axis]` is ignored. None when the bounds are flat along `axis`.
pub fn shear_side(bounds: &Aabb, axis: usize, max: bool, offset: DVec3) -> Option<DMat4> {
    if axis > 2 {
        return None;
    }

    let size = bounds.size()[axis];
    if size < 1e-6 {
        return None;
    }

    let (fixed, reach) = if max { (bounds.min[axis], size) } else { (bounds.max[axis], -size) };
    let mut k = offset / reach;
    k[axis] = 0.0;
    let mut m = DMat4::IDENTITY;
    for i in 0..3 {
        m.col_mut(axis)[i] += k[i];
        m.col_mut(3)[i] -= k[i] * fixed;
    }

    Some(m)
}

/// Applies a [`shear_side`] matrix. Brushes and meshes lean, point entities and instances only move and keep their
/// facing, terrains and scatters stay put since a heightfield cannot lean.
pub fn shear_selection(map: &mut Map, sel: &Selection, m: &DMat4, opts: EditOptions) {
    let mut lean = Vec::new();
    for id in sel.transformables(map) {
        let Some(node) = map.get_mut(id) else { continue };
        let leaf = node.children.is_empty();
        match &mut node.kind {
            NodeKind::Brush(_) | NodeKind::Mesh(_) => lean.push(id),
            NodeKind::Entity(e) if leaf => e.origin = td_core::snap_vec(m.transform_point3(e.origin)),
            NodeKind::Instance(i) => i.origin = td_core::snap_vec(m.transform_point3(i.origin)),
            _ => {}
        }
    }

    transform_nodes(map, &lean, m, opts);
    update_group_transforms(map, sel, m);
}

/// Center of the selected nodes' bounds, snapped to `grid` (at least 1 unit), or exact when `grid` is 0.
pub fn selection_center(map: &Map, sel: &Selection, grid: f64) -> DVec3 {
    let b = map.bounds_of(sel.nodes.iter().copied());
    if b.is_empty() {
        return DVec3::ZERO;
    }

    if grid <= 0.0 {
        return b.center();
    }

    td_core::snap_vec_to_grid(b.center(), grid.max(1.0))
}

/// Pivot for a flip, the selection center snapped to half of `grid`. Mirroring about a half grid point keeps on grid
/// vertices on the grid, and unlike a whole grid pivot it leaves bounds that span an odd number of cells in place.
pub fn flip_center(map: &Map, sel: &Selection, grid: f64) -> DVec3 {
    let center = selection_center(map, sel, 0.0);
    if grid <= 0.0 {
        return center;
    }

    td_core::snap_vec_to_grid(center, grid.max(1.0) / 2.0)
}

/// Pivot for a turn about `axis`, the selection center moved onto a point that keeps on grid vertices on the grid for
/// quarter turns and that a quarter turn about it leaves in place, so four presses end where they began. A point is
/// such a pivot when its two coordinates across the axis are both whole or both half grid cells. A center half a cell
/// off in one coordinate moves to the whole cell that makes the two coordinates add up to an even number of cells,
/// which the turned bounds then pick again. Any other center snaps to the grid, except one with a coordinate on a half
/// cell and the other off the half grid, which stays exact since snapping it would walk the bounds.
pub fn rotate_center(map: &Map, sel: &Selection, axis: usize, grid: f64) -> DVec3 {
    let mut center = selection_center(map, sel, 0.0);
    if grid <= 0.0 {
        return center;
    }

    let grid = grid.max(1.0);
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let halves = [a, b].map(|k| {
        let twice = center[k] / grid * 2.0;
        ((twice - twice.round()).abs() < 1e-6).then(|| twice.round() as i64)
    });
    let (ha, hb) = match halves {
        [Some(ha), Some(hb)] => (ha, hb),
        [Some(h), None] | [None, Some(h)] if h.rem_euclid(2) == 1 => return center,
        _ => return selection_center(map, sel, grid),
    };
    if ha.rem_euclid(2) == hb.rem_euclid(2) {
        return center;
    }

    let (half_axis, half, whole) = if ha.rem_euclid(2) == 1 { (a, ha, hb / 2) } else { (b, hb, ha / 2) };
    let below = (half - 1).div_euclid(2);
    let cell = if (below + whole).rem_euclid(2) == 0 { below } else { below + 1 };
    center[half_axis] = cell as f64 * grid;
    center
}

/// Which edge of the combined bounds [`align_selection`] lines the objects up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignTo {
    Min,
    Center,
    Max,
}

impl AlignTo {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "min" => Some(Self::Min),
            "center" => Some(Self::Center),
            "max" => Some(Self::Max),
            _ => None,
        }
    }
}

/// The selected objects an align or distribute treats as one unit each: the top level nodes that have bounds.
pub fn selection_units(map: &Map, sel: &Selection) -> Vec<(NodeId, Aabb)> {
    selection_roots(map, sel).into_iter().map(|id| (id, map.bounds(id))).filter(|(_, b)| !b.is_empty()).collect()
}

/// How far each box moves along `axis` to share the min, center or max of their combined bounds.
pub fn align_offsets(boxes: &[Aabb], axis: usize, to: AlignTo) -> Vec<f64> {
    let mut all = Aabb::EMPTY;
    for b in boxes {
        all.include(b);
    }

    boxes
        .iter()
        .map(|b| match to {
            AlignTo::Min => all.min[axis] - b.min[axis],
            AlignTo::Center => all.center()[axis] - b.center()[axis],
            AlignTo::Max => all.max[axis] - b.max[axis],
        })
        .collect()
}

/// How far each box moves along `axis` so the gaps between neighbours are equal. The boxes with the lowest and highest
/// center stay where they are. Overlapping boxes get a negative gap, equal all the same.
pub fn distribute_offsets(boxes: &[Aabb], axis: usize) -> Vec<f64> {
    let mut offsets = vec![0.0; boxes.len()];
    if boxes.len() < 3 {
        return offsets;
    }

    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|a, b| boxes[*a].center()[axis].total_cmp(&boxes[*b].center()[axis]));
    let start = boxes[order[0]].min[axis];
    let span = boxes[order[order.len() - 1]].max[axis] - start;
    let sizes: f64 = boxes.iter().map(|b| b.size()[axis]).sum();
    let gap = (span - sizes) / (boxes.len() - 1) as f64;
    let mut at = start;
    for i in order {
        offsets[i] = at - boxes[i].min[axis];
        at += boxes[i].size()[axis] + gap;
    }

    offsets
}

/// Moves each unit along `axis` by its offset and returns how many actually moved.
fn move_units(map: &mut Map, units: &[(NodeId, Aabb)], offsets: &[f64], axis: usize, opts: EditOptions) -> usize {
    let mut moved = 0;
    for ((id, _), delta) in units.iter().zip(offsets) {
        if delta.abs() < 1e-6 {
            continue;
        }

        let mut offset = DVec3::ZERO;
        offset[axis] = *delta;
        let mut one = Selection::default();
        one.nodes.insert(*id);
        translate_selection(map, &one, offset, opts);
        moved += 1;
    }

    moved
}

/// Aligns the selected objects on `axis` to `to` of their combined bounds, returns how many moved.
pub fn align_selection(map: &mut Map, sel: &Selection, axis: usize, to: AlignTo, opts: EditOptions) -> usize {
    let units = selection_units(map, sel);
    let boxes: Vec<Aabb> = units.iter().map(|(_, b)| *b).collect();
    move_units(map, &units, &align_offsets(&boxes, axis, to), axis, opts)
}

/// Spaces three or more selected objects evenly along `axis`, returns how many moved.
pub fn distribute_selection(map: &mut Map, sel: &Selection, axis: usize, opts: EditOptions) -> usize {
    let units = selection_units(map, sel);
    let boxes: Vec<Aabb> = units.iter().map(|(_, b)| *b).collect();
    move_units(map, &units, &distribute_offsets(&boxes, axis), axis, opts)
}

/// Drops each selected object straight down until it rests on a brush or a terrain, and returns how many moved. The
/// lowest go first, so an object over another selected one lands where that one ended up. Hidden brushes, triggers and
/// cutters are not floors, and an object with nothing under it stays where it is.
pub fn drop_selection(map: &mut Map, sel: &Selection, opts: EditOptions) -> usize {
    let mut units = selection_units(map, sel);
    units.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
    let mut moved = 0;
    for (id, _) in units {
        match drop_distance(map, id) {
            Some(fall) if fall > 1e-6 => {
                let mut one = Selection::default();
                one.nodes.insert(id);
                translate_selection(map, &one, DVec3::new(0.0, -fall, 0.0), opts);
                moved += 1;
            }
            _ => {}
        }
    }

    moved
}

/// Moves each selected object sideways along X or Z, whichever way reaches a visible brush soonest, until it touches it,
/// and returns how many moved. An object already touching a brush beside it stays where it is, like one with nothing
/// beside it.
pub fn snap_to_wall_selection(map: &mut Map, sel: &Selection, opts: EditOptions) -> usize {
    let mut moved = 0;
    for (id, _) in selection_units(map, sel) {
        let dirs = [DVec3::X, DVec3::NEG_X, DVec3::Z, DVec3::NEG_Z];
        let nearest = dirs.into_iter().filter_map(|d| sweep_distance(map, id, d).map(|t| (t, d))).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((t, dir)) = nearest.filter(|(t, _)| *t > 1e-6) {
            let mut one = Selection::default();
            one.nodes.insert(id);
            translate_selection(map, &one, dir * t, opts);
            moved += 1;
        }
    }

    moved
}

/// How far `id` falls before it rests on something, None when nothing is under it.
pub fn drop_distance(map: &Map, id: NodeId) -> Option<f64> {
    sweep_distance(map, id, DVec3::NEG_Y)
}

/// How far `id` travels along the axis direction `dir` before it touches a visible brush, or a terrain when it falls.
/// Triggers and cutters are passed through, and so is what it only slides along.
fn sweep_distance(map: &Map, id: NodeId, dir: DVec3) -> Option<f64> {
    let own = |n: NodeId| n == id || map.is_ancestor(id, n);
    let mut shapes: Vec<Vec<DVec3>> = Vec::new();
    for n in std::iter::once(id).chain(map.descendants(id)) {
        match map.get(n).map(|n| &n.kind) {
            Some(NodeKind::Brush(b)) => shapes.push(b.vertices.clone()),
            Some(_) if map.get(n).is_some_and(|n| n.children.is_empty()) => {
                let b = map.bounds(n);
                if !b.is_empty() {
                    shapes.push(b.corners().to_vec());
                }
            }
            _ => {}
        }
    }

    let reach = map.bounds(id);
    let mut best: Option<f64> = None;
    for n in map.walk() {
        if own(n) || map.is_hidden(n) {
            continue;
        }

        match map.get(n).map(|n| &n.kind) {
            Some(NodeKind::Brush(b)) => {
                let bb = b.bounds();
                let ahead = (0..3).all(|k| match dir[k] {
                    d if d > 0.0 => bb.max[k] > reach.min[k],
                    d if d < 0.0 => bb.min[k] < reach.max[k],
                    _ => bb.min[k] < reach.max[k] - 1e-6 && bb.max[k] > reach.min[k] + 1e-6,
                });
                if !ahead
                    || map
                        .owning_entity(n)
                        .and_then(|e| map.entity(e))
                        .is_some_and(|e| e.classname.starts_with("trigger_") || e.classname == crate::cutter::CUTTER_CLASS)
                {
                    continue;
                }

                for shape in &shapes {
                    if let Some(t) = td_geom::hull::sweep_distance(shape, &b.vertices, dir) {
                        best = Some(best.map_or(t, |b| b.min(t)));
                    }
                }
            }
            Some(NodeKind::Terrain(t)) if dir == DVec3::NEG_Y => {
                let falls = shapes.iter().flatten().filter_map(|p| t.height_at(p.x, p.z).map(|h| p.y - h));
                if let Some(fall) = falls.reduce(f64::min).filter(|f| *f > -1e-6) {
                    best = Some(best.map_or(fall, |b| b.min(fall)));
                }
            }
            _ => {}
        }
    }

    best.map(|b| b.max(0.0))
}

pub fn duplicate_selection(map: &mut Map, sel: &mut Selection, offset: DVec3, opts: EditOptions) -> Vec<NodeId> {
    let roots = selection_roots(map, sel);
    let mut new_ids = Vec::new();
    let mut copies = std::collections::BTreeMap::new();
    for id in roots {
        let parent = map.get(id).and_then(|n| n.parent).unwrap_or(map.default_layer());
        if let Some(new_id) = map.duplicate_subtree_into(id, parent, &mut copies) {
            new_ids.push(new_id);
        }
    }

    map.retarget_scatter_copies(&copies);

    sel.clear();
    for id in &new_ids {
        sel.nodes.insert(*id);
    }

    translate_selection(map, sel, offset, opts);
    new_ids
}

pub fn create_brush(map: &mut Map, parent: NodeId, brush: Brush) -> NodeId {
    map.insert(parent, NodeKind::Brush(brush))
}

pub fn group_selection(map: &mut Map, sel: &mut Selection, name: &str, parent: NodeId) -> Option<NodeId> {
    let mut roots = selection_roots(map, sel);
    roots.retain(|id| !holds_pinned(map, &[*id]));
    if roots.is_empty() {
        return None;
    }

    let group = map.insert(parent, NodeKind::Group(Group::new(name)));
    for id in roots {
        let target = match map.owning_entity(id) {
            Some(e) => e,
            None => id,
        };
        map.reparent(target, group);
    }

    sel.clear();
    sel.nodes.insert(group);
    Some(group)
}

pub fn ungroup_selection(map: &mut Map, sel: &mut Selection) {
    let groups: Vec<NodeId> = sel.nodes.iter().copied().filter(|id| matches!(map.get(*id).map(|n| &n.kind), Some(NodeKind::Group(_)))).collect();
    for g in groups {
        let Some(node) = map.get(g).cloned() else { continue };
        let parent = node.parent.unwrap_or(map.default_layer());
        sel.nodes.remove(&g);
        for c in node.children {
            map.reparent(c, parent);
            if map.is_editable(c) {
                sel.nodes.insert(c);
            }
        }

        map.remove(g);
    }
}

pub fn set_hidden(map: &mut Map, ids: &[NodeId], hidden: bool) {
    for id in ids {
        if let Some(n) = map.get_mut(*id) {
            n.hidden = hidden;
        }
    }
}

pub fn set_locked(map: &mut Map, ids: &[NodeId], locked: bool) {
    for id in ids {
        if let Some(n) = map.get_mut(*id) {
            n.locked = locked;
        }
    }
}

pub fn hide_selection(map: &mut Map, sel: &mut Selection) {
    let roots = selection_roots(map, sel);
    set_hidden(map, &roots, true);
    sel.clear();
}

/// Hides every object that is not selected or an ancestor of a selected object.
pub fn isolate_selection(map: &mut Map, sel: &Selection) {
    let mut keep: BTreeSet<NodeId> = BTreeSet::new();
    for id in &sel.nodes {
        keep.insert(*id);
        keep.extend(map.ancestors(*id));
        keep.extend(map.descendants(*id));
    }

    let all: Vec<NodeId> = map.nodes.keys().copied().collect();
    for id in all {
        let Some(n) = map.get(id) else { continue };
        if matches!(n.kind, NodeKind::Layer(_)) {
            continue;
        }

        let hide = !keep.contains(&id);
        let parent_kept = n.parent.is_none_or(|p| keep.contains(&p) || matches!(map.get(p).map(|n| &n.kind), Some(NodeKind::Layer(_))));
        if hide && parent_kept {
            map.get_mut(id).unwrap().hidden = true;
        }
    }
}

pub fn unhide_all(map: &mut Map) {
    let ids: Vec<NodeId> = map.nodes.iter().filter(|(_, n)| n.hidden && !matches!(n.kind, NodeKind::Layer(_))).map(|(id, _)| *id).collect();
    set_hidden(map, &ids, false);
}

/// Every selectable object: brushes (world or in brush entities), point entities, instances, respecting closed groups.
pub fn selectable_objects(map: &Map, open_groups: &[NodeId]) -> Vec<NodeId> {
    let mut out = BTreeSet::new();
    for (id, node) in map.nodes.iter() {
        let leaf = match &node.kind {
            NodeKind::Brush(_) | NodeKind::Instance(_) | NodeKind::Mesh(_) | NodeKind::Terrain(_) | NodeKind::Scatter(_) => true,
            NodeKind::Entity(_) => node.children.is_empty(),
            _ => false,
        };
        if leaf && map.is_editable(*id) {
            out.insert(map.click_target(*id, open_groups));
        }
    }

    out.into_iter().collect()
}

pub fn select_all(map: &Map, sel: &mut Selection, open_groups: &[NodeId]) {
    sel.clear();
    sel.nodes.extend(selectable_objects(map, open_groups));
}

/// Swaps the selection for every face of every visible, unlocked brush and mesh, wherever groups hold them.
pub fn select_all_faces(map: &Map, sel: &mut Selection) {
    let owners: Vec<NodeId> =
        map.nodes.iter().filter(|(id, node)| matches!(node.kind, NodeKind::Brush(_) | NodeKind::Mesh(_)) && map.is_editable(**id)).map(|(id, _)| *id).collect();
    sel.clear();
    sel.select_faces_of(map, owners);
}

pub fn select_inverse(map: &Map, sel: &mut Selection, open_groups: &[NodeId]) {
    let current = std::mem::take(&mut sel.nodes);
    sel.faces.clear();
    sel.nodes.extend(selectable_objects(map, open_groups).into_iter().filter(|id| !current.contains(id)));
}

/// Inverts the face selection within the brushes and meshes that hold selected faces, or across every editable one when
/// no face is selected.
pub fn select_inverse_faces(map: &Map, sel: &mut Selection) {
    let current = std::mem::take(&mut sel.faces);
    let mut owners: Vec<NodeId> = current.iter().map(|(id, _)| *id).collect();
    owners.dedup();
    if owners.is_empty() {
        owners = map
            .nodes
            .iter()
            .filter(|(id, node)| matches!(node.kind, NodeKind::Brush(_) | NodeKind::Mesh(_)) && map.is_editable(**id))
            .map(|(id, _)| *id)
            .collect();
    }

    sel.clear();
    sel.select_faces_of(map, owners);
    sel.faces.retain(|f| !current.contains(f));
}

fn face_edges(b: &Brush, f: usize) -> Vec<(DVec3, DVec3)> {
    let idx = &b.faces[f].indices;
    (0..idx.len()).map(|i| (b.vertices[idx[i] as usize], b.vertices[idx[(i + 1) % idx.len()] as usize])).collect()
}

/// Whether two edges lie on one line and overlap by more than a sliver, so neighbors of different lengths still meet.
fn edges_overlap((a, b): (DVec3, DVec3), (c, d): (DVec3, DVec3)) -> bool {
    const EPS: f64 = 0.01;
    let len = (b - a).length();
    if len < EPS {
        return false;
    }

    let dir = (b - a) / len;
    let along = |p: DVec3| {
        let t = (p - a).dot(dir);
        ((p - a - dir * t).length() <= EPS).then_some(t)
    };
    let (Some(tc), Some(td)) = (along(c), along(d)) else { return false };
    tc.max(td).min(len) - tc.min(td).max(0.0) > EPS
}

/// The faces reached from `start` across shared edges, on its brush or on touching brushes, where each step turns by at
/// most `max_angle` degrees. On a curved wall built from several brushes that is one whole side of it.
pub fn connected_faces(map: &Map, start: (NodeId, usize), max_angle: f64) -> Vec<(NodeId, usize)> {
    if !map.brush(start.0).is_some_and(|b| start.1 < b.faces.len()) {
        return Vec::new();
    }

    let min_dot = max_angle.to_radians().cos() - 1e-9;
    let brushes: Vec<(NodeId, &Brush, Aabb)> = map
        .nodes
        .iter()
        .filter_map(|(id, n)| match &n.kind {
            NodeKind::Brush(b) if *id == start.0 || (map.is_editable(*id) && map.in_cordon(*id)) => Some((*id, b, b.bounds().expanded(0.01))),
            _ => None,
        })
        .collect();
    let mut seen = BTreeSet::from([start]);
    let mut queue = vec![start];
    while let Some((id, f)) = queue.pop() {
        let Some(b) = map.brush(id) else { continue };
        let normal = b.faces[f].plane.normal;
        let edges = face_edges(b, f);
        let reach = Aabb::from_points(edges.iter().map(|e| e.0)).expanded(0.01);
        for (other_id, other, bounds) in &brushes {
            if !bounds.intersects(&reach) {
                continue;
            }

            for (g, face) in other.faces.iter().enumerate() {
                let key = (*other_id, g);
                if seen.contains(&key) || face.plane.normal.dot(normal) < min_dot {
                    continue;
                }

                let theirs = face_edges(other, g);
                if edges.iter().any(|e| theirs.iter().any(|t| edges_overlap(*e, *t))) {
                    seen.insert(key);
                    queue.push(key);
                }
            }
        }
    }

    seen.into_iter().collect()
}

/// Objects intersecting any selected brush. The selected brushes are removed (TrenchBroom "select touching").
pub fn select_touching(map: &mut Map, sel: &mut Selection, open_groups: &[NodeId], inside_only: bool) {
    let selectors: Vec<(NodeId, Brush)> = sel.brushes(map).into_iter().filter_map(|id| map.brush(id).cloned().map(|b| (id, b))).collect();
    if selectors.is_empty() {
        return;
    }

    let selector_ids: BTreeSet<NodeId> = selectors.iter().map(|(id, _)| *id).collect();
    let mut result = BTreeSet::new();
    for obj in selectable_objects(map, open_groups) {
        if selector_ids.contains(&obj) || sel.nodes.contains(&obj) {
            continue;
        }

        let mut leaves = vec![obj];
        leaves.extend(map.descendants(obj));
        let hit = leaves.iter().any(|leaf| {
            if let Some(b) = map.brush(*leaf) {
                selectors.iter().any(|(_, s)| if inside_only { s.contains_brush(b) } else { s.intersects(b) })
            } else if map.mesh(*leaf).is_some() || map.terrain(*leaf).is_some() {
                let lb = map.bounds(*leaf);
                selectors.iter().any(|(_, s)| {
                    let sb = s.bounds();
                    if inside_only { sb.contains(&lb) } else { sb.overlaps(&lb, 1e-6) }
                })
            } else if let Some(e) = map.entity(*leaf) {
                selectors.iter().any(|(_, s)| s.contains_point(e.origin))
            } else {
                false
            }
        });
        if hit {
            result.insert(obj);
        }
    }

    let roots = selection_roots(map, sel);
    let parents = remove_nodes(map, &roots);
    remove_empty_containers(map, parents);
    result.retain(|id| map.contains(*id));
    sel.clear();
    sel.nodes = result;
}

pub fn select_by_material(map: &Map, sel: &mut Selection, material: &str, open_groups: &[NodeId]) {
    sel.clear();
    for (id, b) in map.brushes() {
        if map.is_editable(id) && b.faces.iter().any(|f| f.data.material.eq_ignore_ascii_case(material)) {
            sel.nodes.insert(map.click_target(id, open_groups));
        }
    }

    for (id, m) in map.meshes() {
        if map.is_editable(id) && m.faces.iter().any(|f| f.data.material.eq_ignore_ascii_case(material)) {
            sel.nodes.insert(map.click_target(id, open_groups));
        }
    }
}

pub fn select_by_classname(map: &Map, sel: &mut Selection, classname: &str) {
    sel.clear();
    for (id, e) in map.entities() {
        if map.is_editable(id) && e.classname == classname {
            sel.nodes.insert(id);
        }
    }
}

/// Selects every sibling of the selected objects inside their parent (group or brush entity).
pub fn select_siblings(map: &Map, sel: &mut Selection) {
    let parents: BTreeSet<NodeId> = sel.nodes.iter().filter_map(|id| map.get(*id).and_then(|n| n.parent)).collect();
    for p in parents {
        if let Some(n) = map.get(p) {
            sel.nodes.extend(n.children.iter().copied().filter(|c| map.is_editable(*c)));
        }
    }
}

pub fn apply_material(map: &mut Map, sel: &Selection, material: &str) {
    if sel.has_faces() {
        for (id, f) in &sel.faces {
            if let Some(b) = map.brush_mut(*id)
                && let Some(face) = b.faces.get_mut(*f)
            {
                face.data.material = material.to_string();
            } else if let Some(face) = map.mesh_mut(*id).and_then(|m| m.faces.get_mut(*f)) {
                face.data.material = material.to_string();
            }
        }
    } else {
        for id in sel.geometry(map) {
            match map.get_mut(id).map(|n| &mut n.kind) {
                Some(NodeKind::Brush(b)) => b.set_material(material),
                Some(NodeKind::Mesh(m)) => m.faces.iter_mut().for_each(|f| f.data.material = material.to_string()),
                Some(NodeKind::Terrain(t)) => {
                    if let Some(l) = t.layers.first_mut() {
                        l.material = material.to_string();
                    }
                }
                _ => {}
            }
        }
    }
}

/// The name of the first of `ids` that was given one, for the node that replaces them all.
fn first_label(map: &Map, ids: &[NodeId]) -> Option<String> {
    ids.iter().find_map(|id| map.get(*id).and_then(|n| n.label.clone()))
}

/// Subtracts the selected brushes from every other intersecting editable brush, then removes the selected ones.
/// Returns how many brushes were cut, and every replaced brush (the cutters with no replacement).
pub fn csg_subtract(map: &mut Map, sel: &mut Selection, carve: csg::CarveMaterial) -> (usize, Replaced) {
    let mut replaced = Replaced::new();
    let cutters: Vec<(NodeId, Brush)> = sel.brushes(map).into_iter().filter_map(|id| map.brush(id).cloned().map(|b| (id, b))).collect();
    if cutters.is_empty() {
        return (0, replaced);
    }

    let cutter_ids: Vec<NodeId> = cutters.iter().map(|(id, _)| *id).collect();
    let shapes: Vec<Brush> = cutters.into_iter().map(|(_, b)| b).collect();
    let changed = carve_out(map, &shapes, &cutter_ids, carve, &mut replaced);
    let parents = remove_nodes(map, &cutter_ids);
    remove_empty_containers(map, parents);
    replaced.extend(cutter_ids.into_iter().map(|c| (c, Vec::new())));
    sel.clear();
    (changed, replaced)
}

/// Subtracts `cutters` from every editable brush outside `skip` that they overlap, recording each cut brush and its
/// pieces in `replaced`. Returns how many brushes were cut.
pub fn carve_out(map: &mut Map, cutters: &[Brush], skip: &[NodeId], carve: csg::CarveMaterial, replaced: &mut Replaced) -> usize {
    let targets: Vec<NodeId> = map.brushes().filter(|(id, _)| !skip.contains(id) && map.is_editable(*id)).map(|(id, _)| id).collect();
    let mut changed = 0;
    let mut parents = BTreeSet::new();
    for t in targets {
        let Some(original) = map.brush(t).cloned() else { continue };
        let mut pieces = vec![original.clone()];
        for c in cutters {
            pieces = pieces.iter().flat_map(|p| csg::subtract_with(p, c, carve)).collect();
        }

        if pieces.len() == 1 && pieces[0] == original {
            continue;
        }

        changed += 1;
        let parent = map.get(t).and_then(|n| n.parent).unwrap_or(map.default_layer());
        let label = map.get(t).and_then(|n| n.label.clone());
        parents.extend(remove_nodes(map, &[t]));
        let new_ids = pieces.into_iter().map(|p| map.insert_labeled(parent, NodeKind::Brush(p), label.clone())).collect();
        replaced.insert(t, new_ids);
    }

    remove_empty_containers(map, parents);
    changed
}

pub fn csg_merge(map: &mut Map, sel: &mut Selection, default_material: &str) -> Option<NodeId> {
    let ids = sel.brushes(map);
    if ids.len() < 2 {
        return None;
    }

    let brushes: Vec<Brush> = ids.iter().filter_map(|id| map.brush(*id).cloned()).collect();
    let refs: Vec<&Brush> = brushes.iter().collect();
    let merged = csg::convex_merge(&refs, default_material).ok()?;
    let parent = map.get(ids[0]).and_then(|n| n.parent).unwrap_or(map.default_layer());
    let label = first_label(map, &ids);
    let parents = remove_nodes(map, &ids);
    let new_id = map.insert_labeled(parent, NodeKind::Brush(merged), label);
    remove_empty_containers(map, parents);
    sel.clear();
    sel.nodes.insert(new_id);
    Some(new_id)
}

pub fn csg_intersect(map: &mut Map, sel: &mut Selection) -> Option<NodeId> {
    let ids = sel.brushes(map);
    if ids.len() < 2 {
        return None;
    }

    let mut result = map.brush(ids[0])?.clone();
    for id in &ids[1..] {
        result = csg::intersect(&result, map.brush(*id)?).ok()?;
    }

    let parent = map.get(ids[0]).and_then(|n| n.parent).unwrap_or(map.default_layer());
    let label = first_label(map, &ids);
    let parents = remove_nodes(map, &ids);
    let new_id = map.insert_labeled(parent, NodeKind::Brush(result), label);
    remove_empty_containers(map, parents);
    sel.clear();
    sel.nodes.insert(new_id);
    Some(new_id)
}

/// Returns each hollowed brush with the walls that replaced it.
pub fn csg_hollow(map: &mut Map, sel: &mut Selection, thickness: f64) -> Replaced {
    let ids = sel.brushes(map);
    let mut replaced = Replaced::new();
    for id in ids {
        let Some(b) = map.brush(id).cloned() else { continue };
        let walls = csg::hollow(&b, thickness);
        if walls.len() <= 1 {
            continue;
        }

        let parent = map.get(id).and_then(|n| n.parent).unwrap_or(map.default_layer());
        let label = map.get(id).and_then(|n| n.label.clone());
        map.remove(id);
        let new_ids: Vec<NodeId> = walls.into_iter().map(|w| map.insert_labeled(parent, NodeKind::Brush(w), label.clone())).collect();
        replaced.insert(id, new_ids);
    }

    sel.clear();
    sel.nodes.extend(replaced.values().flatten().copied());
    replaced
}

/// Moves the selected brushes into a new brush entity.
/// The selected geometry a brush entity would take in, everything but terrain.
pub fn brush_entity_geometry(map: &Map, sel: &Selection) -> Vec<NodeId> {
    sel.geometry(map).into_iter().filter(|id| map.terrain(*id).is_none()).collect()
}

pub fn create_brush_entity(map: &mut Map, sel: &mut Selection, classname: &str, parent: NodeId) -> Option<NodeId> {
    let brushes = brush_entity_geometry(map, sel);
    if brushes.is_empty() {
        return None;
    }

    let e = Entity::new(classname);
    let old_parents: BTreeSet<NodeId> = brushes.iter().filter_map(|b| map.get(*b).and_then(|n| n.parent)).collect();
    let entity = map.insert(parent, NodeKind::Entity(e));
    for b in brushes {
        map.reparent(b, entity);
    }

    remove_empty_containers(map, old_parents);
    sel.clear();
    sel.nodes.insert(entity);
    Some(entity)
}

pub fn move_brushes_to_world(map: &mut Map, sel: &mut Selection, layer: NodeId) {
    let brushes = sel.geometry(map);
    let old_parents: BTreeSet<NodeId> = brushes.iter().filter_map(|b| map.get(*b).and_then(|n| n.parent)).collect();
    for b in &brushes {
        map.reparent(*b, layer);
    }

    remove_empty_containers(map, old_parents);
    sel.clear();
    sel.nodes.extend(brushes);
}

pub fn create_point_entity(map: &mut Map, parent: NodeId, classname: &str, origin: DVec3) -> NodeId {
    let mut e = Entity::new(classname);
    e.origin = origin;
    map.insert(parent, NodeKind::Entity(e))
}

pub fn move_to_layer(map: &mut Map, sel: &Selection, layer: NodeId) {
    for id in selection_roots(map, sel) {
        let target = map.owning_entity(id).unwrap_or(id);
        map.reparent(target, layer);
    }
}

/// Where objects dropped on an Outliner row go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropPlan {
    /// Into this layer, group or brush entity.
    Into(NodeId),
    /// Into a new group made where this loose object is, which goes into the group as well.
    GroupWith(NodeId),
}

/// What dropping `dragged` on `target` does, or None when it cannot or would change nothing. A layer, group or brush
/// entity takes them in, an object inside one sends them to it, and a loose object groups with them. `brush_entity`
/// says whether an entity may hold geometry, which needs the game's entity definitions.
pub fn drop_plan(map: &Map, dragged: &[NodeId], target: NodeId, brush_entity: impl Fn(NodeId) -> bool) -> Option<DropPlan> {
    let node = map.get(target)?;
    if dragged.is_empty() || map.is_locked(target) {
        return None;
    }

    if dragged.iter().any(|id| *id == target || map.is_ancestor(*id, target) || map.layers.contains(id) || !map.contains(*id) || map.is_locked(*id)) {
        return None;
    }

    let geometry = dragged.iter().all(|id| map.get(*id).is_some_and(|n| n.kind.is_geometry()));
    let holds = |id: NodeId| match map.get(id).map(|n| &n.kind) {
        Some(NodeKind::Layer(_) | NodeKind::Group(_)) => true,
        Some(NodeKind::Entity(_)) => geometry && brush_entity(id),
        _ => false,
    };
    let plan = if holds(target) {
        DropPlan::Into(target)
    } else {
        let parent = node.parent?;
        match map.get(parent)?.kind {
            NodeKind::Layer(_) => DropPlan::GroupWith(target),
            _ if holds(parent) => DropPlan::Into(parent),
            _ => return None,
        }
    };
    let dest = match plan {
        DropPlan::Into(p) => p,
        DropPlan::GroupWith(_) => node.parent?,
    };
    if dragged.iter().any(|id| crate::linked::crosses_copies(map, *id, dest)) {
        return None;
    }

    // Emptying a linked copy removes it from its set, which would then stop syncing the object to the other copies.
    // Groups and entities left empty go too, so emptiness cascades up from the dragged objects.
    fn empties(map: &Map, id: NodeId, dragged: &[NodeId]) -> bool {
        map.get(id).is_some_and(|n| {
            matches!(n.kind, NodeKind::Group(_) | NodeKind::Entity(_))
                && n.children.iter().all(|c| dragged.contains(c) || (map.get(*c).is_some_and(|c| !c.children.is_empty()) && empties(map, *c, dragged)))
        })
    }

    let kept = |a: &NodeId| *a == dest || map.is_ancestor(*a, dest);
    let linked = |a: &NodeId| matches!(map.get(*a).map(|n| &n.kind), Some(NodeKind::Group(Group { link_id: Some(_), .. })));
    if dragged.iter().flat_map(|id| map.ancestors(*id)).any(|a| !kept(&a) && linked(&a) && empties(map, a, dragged)) {
        return None;
    }

    let pinned = |id: &NodeId| map.get(*id).is_some_and(|n| n.kind.is_pinned());
    let into_layer = matches!(plan, DropPlan::Into(p) if map.layers.contains(&p));
    if (dragged.iter().any(pinned) && !into_layer) || matches!(plan, DropPlan::GroupWith(t) if pinned(&t)) {
        return None;
    }

    let unchanged = |p: NodeId| dragged.iter().all(|id| map.get(*id).and_then(|n| n.parent) == Some(p));
    match plan {
        DropPlan::Into(p) if unchanged(p) => None,
        plan => Some(plan),
    }
}

/// Carries out a [`drop_plan`] and selects the result, the new group or the moved objects. Groups and entities left
/// empty go away.
pub fn drop_nodes(map: &mut Map, sel: &mut Selection, dragged: &[NodeId], plan: DropPlan) {
    let old_parents: BTreeSet<NodeId> = dragged.iter().filter_map(|id| map.get(*id).and_then(|n| n.parent)).collect();
    let (parent, group) = match plan {
        DropPlan::Into(p) => (p, None),
        DropPlan::GroupWith(target) => {
            let Some(at) = map.get(target).and_then(|n| n.parent) else { return };
            let group = map.insert(at, NodeKind::Group(Group::new("Group")));
            map.reparent(target, group);
            (group, Some(group))
        }
    };
    for id in dragged {
        map.reparent(*id, parent);
    }

    remove_empty_containers(map, old_parents);
    sel.clear();
    match group {
        Some(g) => {
            sel.nodes.insert(g);
        }
        None => sel.nodes.extend(dragged.iter().copied()),
    }
}

pub fn snap_vertices(map: &mut Map, sel: &Selection, grid: f64) {
    for id in sel.brushes(map) {
        let Some(b) = map.brush(id).cloned() else { continue };
        let pts: Vec<DVec3> = b.vertices.iter().map(|v| td_core::snap_vec_to_grid(*v, grid)).collect();
        if let Ok(nb) = Brush::from_points(&pts, &b.planes(), "")
            && let Some(slot) = map.brush_mut(id)
        {
            *slot = nb;
        }
    }
}

pub fn default_face(material: &str, normal: DVec3) -> FaceData {
    FaceData::with_normal(material, normal)
}

/// Replaces selected brushes with editable meshes. With `join`, all of them become one mesh.
pub fn convert_to_mesh(map: &mut Map, sel: &mut Selection, join: bool) -> Vec<NodeId> {
    let brushes = sel.brushes(map);
    let mut out = Vec::new();
    let mut joined: Option<(NodeId, Mesh)> = None;
    let joined_label = first_label(map, &brushes);
    let mut parents = BTreeSet::new();
    for id in brushes {
        let Some(b) = map.brush(id).cloned() else { continue };
        let parent = map.get(id).and_then(|n| n.parent).unwrap_or(map.default_layer());
        let label = map.get(id).and_then(|n| n.label.clone());
        let mesh = Mesh::from_brush(&b);
        parents.extend(remove_nodes(map, &[id]));
        if join {
            match &mut joined {
                Some((_, m)) => m.join(&mesh),
                None => joined = Some((parent, mesh)),
            }
        } else {
            out.push(map.insert_labeled(parent, NodeKind::Mesh(mesh), label));
        }
    }

    if let Some((parent, mut mesh)) = joined {
        mesh.weld(1e-4);
        out.push(map.insert_labeled(parent, NodeKind::Mesh(mesh), joined_label));
    }

    remove_empty_containers(map, parents);
    sel.clear();
    sel.nodes.extend(out.iter().copied());
    out
}

/// Replaces selected meshes with their convex hulls as brushes.
pub fn convert_to_brushes(map: &mut Map, sel: &mut Selection) -> Vec<NodeId> {
    let mut out = Vec::new();
    for id in sel.meshes(map) {
        let Some(m) = map.mesh(id).cloned() else { continue };
        let Ok(b) = m.to_brush() else { continue };
        let parent = map.get(id).and_then(|n| n.parent).unwrap_or(map.default_layer());
        let label = map.get(id).and_then(|n| n.label.clone());
        map.remove(id);
        out.push(map.insert_labeled(parent, NodeKind::Brush(b), label));
    }

    sel.clear();
    sel.nodes.extend(out.iter().copied());
    out
}

/// Joins the selected meshes (and brushes) into the first mesh.
pub fn join_meshes(map: &mut Map, sel: &mut Selection) -> Option<NodeId> {
    let ids: Vec<NodeId> = sel.geometry(map).into_iter().filter(|id| map.terrain(*id).is_none()).collect();
    if ids.len() < 2 {
        return None;
    }

    let first = ids.iter().copied().find(|id| map.mesh(*id).is_some());
    let mut result = first.and_then(|id| map.mesh(id)).cloned().unwrap_or_default();
    for id in &ids {
        if Some(*id) == first {
            continue;
        }

        match map.get(*id).map(|n| &n.kind) {
            Some(NodeKind::Mesh(m)) => {
                result.smooth_angle = result.smooth_angle.max(m.smooth_angle);
                result.join(m);
            }
            Some(NodeKind::Brush(b)) => result.join(&Mesh::from_brush(b)),
            _ => {}
        }
    }

    result.weld(1e-4);
    let others: Vec<NodeId> = ids.iter().copied().filter(|id| Some(*id) != first).collect();
    let target = match first {
        Some(id) => {
            if let Some(label) = first_label(map, &ids)
                && let Some(node) = map.get_mut(id)
                && node.label.is_none()
            {
                node.label = Some(label);
            }

            if let Some(slot) = map.mesh_mut(id) {
                *slot = result;
            }

            id
        }
        None => {
            let parent = map.get(ids[0]).and_then(|n| n.parent).unwrap_or(map.default_layer());
            let label = first_label(map, &ids);
            map.insert_labeled(parent, NodeKind::Mesh(result), label)
        }
    };
    let parents = remove_nodes(map, &others);
    remove_empty_containers(map, parents);
    sel.clear();
    sel.nodes.insert(target);
    Some(target)
}

/// Duplicates the selected groups as linked copies offset by `offset`.
pub fn duplicate_linked(map: &mut Map, sel: &mut Selection, offset: DVec3, opts: EditOptions) -> Vec<NodeId> {
    let groups: Vec<NodeId> = selection_roots(map, sel).into_iter().filter(|id| matches!(map.get(*id).map(|n| &n.kind), Some(NodeKind::Group(_)))).collect();
    let mut next_link = map
        .nodes
        .values()
        .filter_map(|n| match &n.kind {
            NodeKind::Group(g) => g.link_id,
            _ => None,
        })
        .max()
        .unwrap_or(0)
        + 1;
    let mut new_ids = Vec::new();
    for g in groups {
        let link = match map.get_mut(g).map(|n| &mut n.kind) {
            Some(NodeKind::Group(group)) => *group.link_id.get_or_insert_with(|| {
                next_link += 1;
                next_link - 1
            }),
            _ => continue,
        };
        let parent = map.get(g).and_then(|n| n.parent).unwrap_or(map.default_layer());
        if let Some(copy) = map.duplicate_subtree(g, parent) {
            if let Some(NodeKind::Group(group)) = map.get_mut(copy).map(|n| &mut n.kind) {
                group.link_id = Some(link);
            }

            new_ids.push(copy);
        }
    }

    sel.clear();
    sel.nodes.extend(new_ids.iter().copied());
    translate_selection(map, sel, offset, opts);
    new_ids
}

pub const MAX_COPIES: usize = 512;

/// A run of copies, each the previous one moved by `offset`, then turned and scaled about the pivot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArraySpec {
    pub count: usize,
    pub offset: DVec3,
    /// Degrees per copy about X, Y and Z, in Godot's YXZ order like entity angles.
    pub rotate: DVec3,
    pub scale: DVec3,
    /// Without one each copy turns about the center of the selection, carried along by the offsets.
    pub pivot: Option<DVec3>,
    pub linked: bool,
}

impl Default for ArraySpec {
    fn default() -> Self {
        Self { count: 1, offset: DVec3::ZERO, rotate: DVec3::ZERO, scale: DVec3::ONE, pivot: None, linked: false }
    }
}

impl ArraySpec {
    pub fn turns(&self) -> bool {
        self.rotate != DVec3::ZERO || self.scale != DVec3::ONE
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.count == 0 || self.count > MAX_COPIES {
            return Err(format!("count has to be 1 to {MAX_COPIES}"));
        }

        if self.scale.to_array().iter().any(|s| s.is_nan() || *s <= 0.0) {
            return Err("scale has to be more than 0 on every axis".to_string());
        }

        let growth = self.scale.max_element().powi(self.count as i32);
        let shrink = self.scale.min_element().powi(self.count as i32);
        if growth > 1e5 || shrink < 1e-4 {
            return Err("scale over that many copies grows or shrinks them beyond 100000 times".to_string());
        }

        Ok(())
    }

    /// What turns the copy that was just moved, about `pivot` or, when there is none, `center` moved by `offset` times `step`.
    fn turn(&self, center: DVec3, step: usize) -> DMat4 {
        let p = self.pivot.unwrap_or(center + self.offset * step as f64);
        turn_about(p, self.rotate) * scale_about(p, self.scale)
    }

    /// Where each copy sits relative to the original, for a selection centered on `center`.
    pub fn matrices(&self, center: DVec3) -> Vec<DMat4> {
        let mut at = DMat4::IDENTITY;
        (1..=self.count)
            .map(|k| {
                at = DMat4::from_translation(self.offset) * at;
                if self.turns() {
                    at = self.turn(center, k) * at;
                }

                at
            })
            .collect()
    }
}

/// Makes `spec.count` copies of the selection and returns each batch of new ids. The last batch ends up selected.
/// Linked copies wrap the selection in a group under `parent` first when it holds none.
pub fn array_copies(map: &mut Map, sel: &mut Selection, spec: &ArraySpec, parent: NodeId, opts: EditOptions) -> Vec<Vec<NodeId>> {
    if spec.linked && !selection_roots(map, sel).iter().any(|id| matches!(map.get(*id).map(|n| &n.kind), Some(NodeKind::Group(_)))) {
        group_selection(map, sel, "Linked", parent);
    }

    let center = map.bounds_of(sel.nodes.iter().copied()).center();
    let mut all = Vec::new();
    for k in 1..=spec.count {
        let copies = if spec.linked { duplicate_linked(map, sel, spec.offset, opts) } else { duplicate_selection(map, sel, spec.offset, opts) };
        if spec.turns() {
            // Each copy is duplicated from the previous one, so one step of turning accumulates.
            transform_selection(map, sel, &spec.turn(center, k), opts);
        }

        all.push(copies);
    }

    all
}

/// Turns selected linked groups back into independent groups, along with any member left alone in its set.
/// Returns how many groups became plain groups, the lone partners included.
pub fn unlink_groups(map: &mut Map, sel: &Selection) -> usize {
    let mut touched = BTreeSet::new();
    let mut freed = 0;
    for id in selection_roots(map, sel) {
        if let Some(NodeKind::Group(g)) = map.get_mut(id).map(|n| &mut n.kind)
            && let Some(link) = g.link_id.take()
        {
            touched.insert(link);
            g.transform = DMat4::IDENTITY;
            freed += 1;
        }
    }

    let mut members: BTreeMap<u64, Vec<NodeId>> = BTreeMap::new();
    for (id, node) in map.nodes.iter() {
        if let NodeKind::Group(g) = &node.kind
            && let Some(link) = g.link_id.filter(|l| touched.contains(l))
        {
            members.entry(link).or_default().push(*id);
        }
    }

    for lone in members.into_values().filter(|m| m.len() == 1).flatten() {
        if let Some(NodeKind::Group(g)) = map.get_mut(lone).map(|n| &mut n.kind) {
            g.link_id = None;
            g.transform = DMat4::IDENTITY;
            freed += 1;
        }
    }

    freed
}

/// Replaces the selection with every member of each link set it touches, leaving hidden and locked members out.
/// Returns how many groups are selected, 0 when nothing linked was selected or every member is hidden or locked, which
/// leaves the selection as it was.
pub fn select_linked(map: &Map, sel: &mut Selection) -> usize {
    let links = crate::linked::sets_touched(map, sel);
    if links.is_empty() {
        return 0;
    }

    let found: BTreeSet<NodeId> = links.into_iter().flat_map(|link| crate::linked::members(map, link)).filter(|g| map.is_editable(*g)).collect();
    if found.is_empty() {
        return 0;
    }

    sel.clear();
    sel.nodes.extend(found);
    sel.nodes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world_with_boxes() -> (Map, Vec<NodeId>) {
        let mut m = Map::new();
        let l = m.default_layer();
        let a = create_brush(&mut m, l, Brush::from_aabb(&Aabb::new(DVec3::splat(-32.0), DVec3::splat(32.0)), "a").unwrap());
        let b = create_brush(&mut m, l, Brush::from_aabb(&Aabb::new(DVec3::new(-8.0, -64.0, -8.0), DVec3::new(8.0, 64.0, 8.0)), "b").unwrap());
        let c = create_brush(&mut m, l, Brush::from_aabb(&Aabb::new(DVec3::splat(100.0), DVec3::splat(120.0)), "c").unwrap());
        (m, vec![a, b, c])
    }

    fn boxes() -> Vec<Aabb> {
        vec![
            Aabb::new(DVec3::new(0.0, 0.0, 0.0), DVec3::new(10.0, 4.0, 4.0)),
            Aabb::new(DVec3::new(12.0, 2.0, 0.0), DVec3::new(16.0, 8.0, 4.0)),
            Aabb::new(DVec3::new(40.0, 0.0, 0.0), DVec3::new(60.0, 10.0, 4.0)),
        ]
    }

    /// A quarter circle wall of four segment brushes, 128 to 160 units from the origin and 64 high.
    fn curved_wall(m: &mut Map) -> Vec<NodeId> {
        let l = m.default_layer();
        (0..4)
            .map(|i| {
                let ring = |r: f64, k: usize| {
                    let a = (k as f64 * 22.5).to_radians();
                    DVec3::new(r * a.cos(), 0.0, r * a.sin())
                };
                let base = [ring(128.0, i), ring(160.0, i), ring(160.0, i + 1), ring(128.0, i + 1)];
                let pts: Vec<DVec3> = base.iter().flat_map(|p| [*p, *p + DVec3::Y * 64.0]).collect();
                create_brush(m, l, Brush::from_points(&pts, &[], "w").unwrap())
            })
            .collect()
    }

    fn outer_face(m: &Map, id: NodeId) -> usize {
        let b = m.brush(id).unwrap();
        let c = b.bounds().center();
        let out = DVec3::new(c.x, 0.0, c.z).normalize();
        (0..b.faces.len()).max_by(|x, y| b.faces[*x].plane.normal.dot(out).total_cmp(&b.faces[*y].plane.normal.dot(out))).unwrap()
    }

    #[test]
    fn connected_faces_follow_a_curved_wall_across_its_brushes() {
        let mut m = Map::new();
        let wall = curved_wall(&mut m);
        let start = (wall[0], outer_face(&m, wall[0]));
        let side = connected_faces(&m, start, 45.0);
        let want: Vec<(NodeId, usize)> = wall.iter().map(|id| (*id, outer_face(&m, *id))).collect();
        assert_eq!(side, want, "the outer face of every segment, no caps, tops or inner faces");
        assert_eq!(connected_faces(&m, start, 10.0), [start], "a tighter angle stops at the first bend");

        let l = m.default_layer();
        let a = create_brush(&mut m, l, Brush::from_aabb(&Aabb::new(DVec3::new(0.0, -16.0, 0.0), DVec3::new(64.0, 0.0, 64.0)), "f").unwrap());
        let b = create_brush(&mut m, l, Brush::from_aabb(&Aabb::new(DVec3::new(64.0, -16.0, 16.0), DVec3::new(96.0, 0.0, 32.0)), "f").unwrap());
        let apart = create_brush(&mut m, l, Brush::from_aabb(&Aabb::new(DVec3::new(100.0, -16.0, 0.0), DVec3::new(164.0, 0.0, 64.0)), "f").unwrap());
        let top = |id: NodeId| (id, m.brush(id).unwrap().faces.iter().position(|f| f.plane.normal.y > 0.9).unwrap());
        assert_eq!(connected_faces(&m, top(a), 45.0), [top(a), top(b)], "a shorter neighbor still meets, a brush with a gap does not");
        assert!(!connected_faces(&m, top(a), 45.0).contains(&top(apart)));
    }

    #[test]
    fn select_inverse_faces_stays_on_the_brushes_that_hold_faces() {
        let mut m = Map::new();
        let l = m.default_layer();
        let a = create_brush(&mut m, l, Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "f").unwrap());
        let b = create_brush(&mut m, l, Brush::from_aabb(&Aabb::new(DVec3::splat(100.0), DVec3::splat(164.0)), "f").unwrap());
        let mut sel = Selection::default();
        sel.faces.extend([(a, 0), (a, 1)]);
        select_inverse_faces(&m, &mut sel);
        assert!(sel.nodes.is_empty());
        assert_eq!(sel.faces.iter().copied().collect::<Vec<_>>(), (2..6).map(|f| (a, f)).collect::<Vec<_>>());

        sel.clear();
        select_inverse_faces(&m, &mut sel);
        assert_eq!(sel.faces.len(), 12, "with no face selected every face of {a:?} and {b:?}");
    }

    #[test]
    fn align_offsets_meet_the_combined_bounds() {
        let b = boxes();
        assert_eq!(align_offsets(&b, 0, AlignTo::Min), [0.0, -12.0, -40.0]);
        assert_eq!(align_offsets(&b, 0, AlignTo::Max), [50.0, 44.0, 0.0]);
        assert_eq!(align_offsets(&b, 0, AlignTo::Center), [25.0, 16.0, -20.0]);
        assert_eq!(align_offsets(&b, 1, AlignTo::Min), [0.0, -2.0, 0.0]);
        assert_eq!(align_offsets(&b, 1, AlignTo::Max), [6.0, 2.0, 0.0]);
        assert_eq!(align_offsets(&b, 2, AlignTo::Center), [0.0, 0.0, 0.0]);
    }

    fn gaps_after(boxes: &[Aabb], offsets: &[f64]) -> Vec<f64> {
        let mut spans: Vec<(f64, f64)> = boxes.iter().zip(offsets).map(|(b, d)| (b.min.x + d, b.max.x + d)).collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        spans.windows(2).map(|w| w[1].0 - w[0].1).collect()
    }

    #[test]
    fn distribute_offsets_equalize_gaps_and_pin_the_ends() {
        let b = boxes();
        let offsets = distribute_offsets(&b, 0);
        assert_eq!((offsets[0], offsets[2]), (0.0, 0.0));
        assert_eq!(gaps_after(&b, &offsets), [13.0, 13.0]);
    }

    #[test]
    fn distribute_orders_by_position_not_by_selection_order() {
        let mut b = boxes();
        b.swap(0, 2);
        let offsets = distribute_offsets(&b, 0);
        assert_eq!((offsets[0], offsets[2]), (0.0, 0.0));
        assert_eq!(gaps_after(&b, &offsets), [13.0, 13.0]);
    }

    #[test]
    fn distribute_needs_three_boxes() {
        assert_eq!(distribute_offsets(&boxes()[..2], 0), [0.0, 0.0]);
    }

    #[test]
    fn distribute_overlapping_boxes_keeps_the_gaps_equal() {
        let b = vec![
            Aabb::new(DVec3::ZERO, DVec3::splat(10.0)),
            Aabb::new(DVec3::new(2.0, 0.0, 0.0), DVec3::new(12.0, 10.0, 10.0)),
            Aabb::new(DVec3::new(5.0, 0.0, 0.0), DVec3::new(15.0, 10.0, 10.0)),
        ];
        let gaps = gaps_after(&b, &distribute_offsets(&b, 0));
        assert!((gaps[0] - gaps[1]).abs() < 1e-9 && gaps[0] < 0.0, "{gaps:?}");
    }

    #[test]
    fn align_and_distribute_move_whole_units() {
        let (mut m, ids) = world_with_boxes();
        let wall = in_entity(&mut m, ids[1], "func_wall");
        let mut sel = Selection::default();
        sel.nodes.extend([ids[0], wall, ids[2]]);
        assert_eq!(selection_units(&m, &sel).len(), 3);

        let moved = align_selection(&mut m, &sel, 1, AlignTo::Min, EditOptions::default());
        assert_eq!(moved, 2, "the brush entity moved as one, the lowest unit stayed");
        assert_eq!(m.bounds(wall).min.y, -64.0);
        assert_eq!(m.bounds(ids[0]).min.y, -64.0);
        assert_eq!(m.bounds(ids[2]).min.y, -64.0);
        assert_eq!(m.bounds(wall).size().y, 128.0, "sizes are kept");
        assert_eq!(align_selection(&mut m, &sel, 1, AlignTo::Min, EditOptions::default()), 0, "already aligned");

        let moved = distribute_selection(&mut m, &sel, 0, EditOptions::default());
        assert_eq!(moved, 1);
        let (a, w, c) = (m.bounds(ids[0]), m.bounds(wall), m.bounds(ids[2]));
        assert_eq!((a.min.x, c.max.x), (-32.0, 120.0), "the outer two stay");
        assert!(((w.min.x - a.max.x) - (c.min.x - w.max.x)).abs() < 1e-9);
    }

    #[test]
    fn a_selected_child_of_a_selected_group_is_not_a_second_unit() {
        let (mut m, ids) = world_with_boxes();
        let mut sel = Selection::default();
        sel.nodes.extend([ids[0], ids[1]]);
        let layer = m.default_layer();
        let group = group_selection(&mut m, &mut sel, "g", layer).unwrap();
        sel.nodes.extend([ids[0], group, ids[2]]);
        assert_eq!(selection_units(&m, &sel).len(), 2);
    }

    fn near(a: DVec3, b: DVec3) -> bool {
        a.distance(b) < 1e-6
    }

    #[test]
    fn array_without_pivot_turns_each_copy_about_its_own_center() {
        let spec = ArraySpec { count: 4, offset: DVec3::new(100.0, 0.0, 0.0), rotate: DVec3::new(0.0, 90.0, 0.0), ..Default::default() };
        let center = DVec3::new(10.0, 5.0, 0.0);
        let steps = spec.matrices(center);
        assert_eq!(steps.len(), 4);
        for (i, m) in steps.iter().enumerate() {
            assert!(near(m.transform_point3(center), center + DVec3::new(100.0 * (i + 1) as f64, 0.0, 0.0)), "copy {i} keeps its center on the line");
        }

        let tip = center + DVec3::X;
        assert!(near(steps[0].transform_point3(tip) - steps[0].transform_point3(center), DVec3::NEG_Z), "one quarter turn about Y sends +X to -Z");
        assert!(near(steps[3].transform_point3(tip) - steps[3].transform_point3(center), DVec3::X), "four quarter turns are a full turn");
    }

    #[test]
    fn array_pivot_and_scale_accumulate_about_the_pivot() {
        let spec = ArraySpec { count: 3, scale: DVec3::splat(2.0), pivot: Some(DVec3::new(0.0, 0.0, 10.0)), ..Default::default() };
        let steps = spec.matrices(DVec3::ZERO);
        let p = DVec3::new(1.0, 0.0, 10.0);
        assert!(near(steps[0].transform_point3(p), DVec3::new(2.0, 0.0, 10.0)));
        assert!(near(steps[2].transform_point3(p), DVec3::new(8.0, 0.0, 10.0)));
        assert!(near(steps[2].transform_point3(spec.pivot.unwrap()), spec.pivot.unwrap()));

        let spiral =
            ArraySpec { count: 2, offset: DVec3::new(0.0, 16.0, 0.0), rotate: DVec3::new(0.0, 90.0, 0.0), pivot: Some(DVec3::ZERO), ..Default::default() };
        let m = spiral.matrices(DVec3::ZERO);
        assert!(near(m[1].transform_point3(DVec3::new(10.0, 0.0, 0.0)), DVec3::new(-10.0, 32.0, 0.0)));
    }

    #[test]
    fn scale_about_keeps_the_center_and_mirrors_a_negative_factor() {
        let mut m = Map::new();
        let layer = m.default_layer();
        let wedge = td_geom::shapes::wedge(&Aabb::new(DVec3::new(40.0, 8.0, -72.0), DVec3::new(104.0, 72.0, -20.0)), "a").unwrap();
        let points = wedge.vertices.clone();
        let id = create_brush(&mut m, layer, wedge);
        let mut sel = Selection::default();
        sel.nodes.insert(id);
        let center = m.bounds(id).center();
        let factors = DVec3::new(2.0, 0.5, -1.0);
        let mat = scale_about(center, factors);
        assert!(near(mat.transform_point3(center), center));
        transform_selection(&mut m, &sel, &mat, EditOptions { uv_lock: true, grid: 0.0 });

        let got = m.bounds(id);
        assert!(near(got.min, DVec3::new(8.0, 24.0, -72.0)) && near(got.max, DVec3::new(136.0, 56.0, -20.0)), "{got:?}");
        let mut expected: Vec<DVec3> =
            points.iter().map(|p| DVec3::new(center.x + (p.x - center.x) * 2.0, center.y + (p.y - center.y) * 0.5, -92.0 - p.z)).collect();
        let mut vertices = m.brush(id).unwrap().vertices.clone();
        let order = |a: &DVec3, b: &DVec3| a.to_array().partial_cmp(&b.to_array()).unwrap();
        expected.sort_by(order);
        vertices.sort_by(order);
        assert_eq!(vertices.len(), expected.len(), "the mirrored wedge keeps every corner, so its faces still point out");
        assert!(vertices.iter().zip(&expected).all(|(a, b)| near(*a, *b)), "{vertices:?} vs {expected:?}");
        assert!(vertices.iter().filter(|v| v.y > 55.0).all(|v| (v.z + 20.0).abs() < 1e-6), "the ridge moved from the low Z side to the high one");

        assert_eq!(scale_about(center, DVec3::ONE), DMat4::IDENTITY);
        let flipped = DVec3::new(40.0, 8.0, -72.0);
        assert!(near(flip_about(center, 2).transform_point3(flipped), scale_about(center, DVec3::new(1.0, 1.0, -1.0)).transform_point3(flipped)));
    }

    #[test]
    fn turn_about_matches_the_turn_arrays_always_made() {
        let center = DVec3::new(-36.0, 20.0, 90.0);
        assert!(turn_about(center, DVec3::ZERO).abs_diff_eq(DMat4::IDENTITY, 1e-12));
        let quarter = turn_about(center, DVec3::new(0.0, 90.0, 0.0));
        assert!(near(quarter.transform_point3(center + DVec3::X), center + DVec3::NEG_Z), "a quarter turn about Y sends +X to -Z");

        let spec = ArraySpec {
            count: 3,
            offset: DVec3::new(48.0, -16.0, 24.0),
            rotate: DVec3::new(30.0, -20.0, 75.0),
            scale: DVec3::new(1.5, 0.75, 1.25),
            ..Default::default()
        };
        for step in 1..=3 {
            let p = center + spec.offset * step as f64;
            let euler = DQuat::from_euler(td_core::EulerRot::YXZ, (-20.0f64).to_radians(), 30.0f64.to_radians(), 75.0f64.to_radians());
            let old = DMat4::from_translation(p) * DMat4::from_quat(euler) * DMat4::from_scale(spec.scale) * DMat4::from_translation(-p);
            assert!(spec.turn(center, step).abs_diff_eq(old, 1e-9), "step {step}");
        }
    }

    #[test]
    fn array_rejects_nonsense() {
        assert!(ArraySpec::default().validate().is_ok());
        assert!(ArraySpec { count: 0, ..Default::default() }.validate().is_err());
        assert!(ArraySpec { count: MAX_COPIES + 1, ..Default::default() }.validate().is_err());
        assert!(ArraySpec { scale: DVec3::new(1.0, 0.0, 1.0), ..Default::default() }.validate().is_err());
        assert!(ArraySpec { scale: DVec3::new(1.0, f64::NAN, 1.0), ..Default::default() }.validate().is_err());
        assert!(ArraySpec { count: 512, scale: DVec3::splat(2.0), ..Default::default() }.validate().is_err());
    }

    #[test]
    fn array_copies_follow_the_matrices() {
        let (mut m, ids) = world_with_boxes();
        let mut sel = Selection::default();
        sel.nodes.insert(ids[1]);
        let layer = m.default_layer();
        let spec =
            ArraySpec { count: 3, offset: DVec3::new(64.0, 0.0, 0.0), rotate: DVec3::new(0.0, 0.0, 90.0), scale: DVec3::splat(0.5), ..Default::default() };
        let center = m.bounds(ids[1]).center();
        let made = array_copies(&mut m, &mut sel, &spec, layer, EditOptions { uv_lock: true, grid: 0.0 });
        assert_eq!(made.len(), 3);
        assert_eq!(sel.nodes.iter().copied().collect::<Vec<_>>(), made[2], "the last copies stay selected");
        assert_eq!(m.brush_count(), 6);
        let original = m.bounds(ids[1]);
        for (copy, matrix) in made.iter().zip(spec.matrices(center)) {
            let got = m.bounds(copy[0]);
            let expected = Aabb::from_points(original.corners().map(|c| matrix.transform_point3(c)));
            assert!(got.min.distance(expected.min) < 1e-3 && got.max.distance(expected.max) < 1e-3, "{got:?} vs {expected:?}");
        }
    }

    /// A lopsided brush has its bounds center move as it turns, so the pivot has to be carried along by the offsets
    /// rather than read off each copy, or the copies drift off the line the preview draws.
    #[test]
    fn array_of_a_lopsided_brush_lands_on_the_preview() {
        let mut m = Map::new();
        let layer = m.default_layer();
        let wedge = td_geom::shapes::wedge(&Aabb::new(DVec3::ZERO, DVec3::new(32.0, 64.0, 128.0)), "a").unwrap();
        let points = wedge.vertices.clone();
        let id = create_brush(&mut m, layer, wedge);
        let mut sel = Selection::default();
        sel.nodes.insert(id);
        let spec = ArraySpec { count: 4, offset: DVec3::new(0.0, 0.0, 200.0), rotate: DVec3::new(30.0, 20.0, 0.0), ..Default::default() };
        let center = m.bounds(id).center();
        let made = array_copies(&mut m, &mut sel, &spec, layer, EditOptions::default());
        for (copy, matrix) in made.iter().zip(spec.matrices(center)) {
            let got = m.bounds(copy[0]);
            let expected = Aabb::from_points(points.iter().map(|p| matrix.transform_point3(*p)));
            assert!(got.min.distance(expected.min) < 1e-3 && got.max.distance(expected.max) < 1e-3, "{got:?} vs {expected:?}");
        }
    }

    #[test]
    fn separating_one_half_frees_the_lone_partner_too() {
        use crate::Document;
        use crate::mirror::mirror_linked;
        use crate::symmetry::{PlaneAt, PlaneChoice};

        let link = |map: &Map, id: NodeId| match &map.get(id).unwrap().kind {
            NodeKind::Group(g) => (g.link_id, g.transform),
            _ => panic!("{id} is no group"),
        };
        let snapshot = |map: &Map| map.nodes.iter().map(|(id, n)| (*id, n.kind.clone(), n.children.clone())).collect::<Vec<_>>();
        let select = |doc: &mut Document, ids: &[NodeId]| {
            doc.select(|_, s| {
                s.clear();
                s.nodes.extend(ids);
            })
        };

        let mut doc = Document::new();
        let layer = doc.map.default_layer();
        let frame = Brush::from_aabb(&Aabb::new(DVec3::new(14.0, 10.0, 20.0), DVec3::new(22.0, 18.0, 23.0)), "frame").unwrap();
        let (half, windows) = doc.edit("house", |m, s| {
            s.clear();
            s.select_node(m.insert(layer, NodeKind::Brush(frame)));
            let window = group_selection(m, s, "window", layer).unwrap();
            let twin = duplicate_linked(m, s, DVec3::new(10.0, 0.0, -2.0), EditOptions::default())[0];
            s.clear();
            s.select_node(m.insert(layer, NodeKind::Brush(crate::linked::tests::wedge())));
            s.nodes.extend([window, twin]);
            (group_selection(m, s, "half", layer).unwrap(), [window, twin])
        });
        select(&mut doc, &[half]);
        let copy = doc.edit("Mirror Linked", |m, s| mirror_linked(m, s, 0, &PlaneChoice { at: PlaneAt::Max, custom: 0.0 }, 0.0)).unwrap().0[0];
        let pair = link(&doc.map, copy);
        assert!(pair.0.is_some() && pair.1 != DMat4::IDENTITY, "{pair:?}");
        let copied_windows: Vec<NodeId> = doc
            .map
            .get(copy)
            .unwrap()
            .children
            .iter()
            .copied()
            .filter(|c| matches!(&doc.map.get(*c).unwrap().kind, NodeKind::Group(g) if g.link_id.is_some()))
            .collect();
        assert_eq!(copied_windows.len(), 2);
        let window_links: Vec<_> = windows.iter().chain(&copied_windows).map(|w| link(&doc.map, *w)).collect();
        let brushes = |map: &Map| map.brushes().map(|(id, b)| (id, b.clone())).collect::<Vec<_>>();
        let placed = brushes(&doc.map);
        assert_eq!(doc.map.get(copy).unwrap().name(), "half (linked)");

        select(&mut doc, &[]);
        let before = snapshot(&doc.map);
        assert_eq!(doc.edit("Separate Linked Groups", |m, s| unlink_groups(m, s)), 0);
        assert_eq!(snapshot(&doc.map), before, "nothing selected leaves the map as it was");

        select(&mut doc, &[half]);
        assert_eq!(doc.edit("Separate Linked Groups", |m, s| unlink_groups(m, s)), 2, "the half and its lone partner");
        for g in [half, copy] {
            assert_eq!(link(&doc.map, g), (None, DMat4::IDENTITY), "{g}");
            assert_eq!(doc.map.get(g).unwrap().name(), "half");
        }

        assert_eq!(brushes(&doc.map), placed, "no brush moves");
        let windows_after: Vec<_> = windows.iter().chain(&copied_windows).map(|w| link(&doc.map, *w)).collect();
        assert_eq!(windows_after, window_links, "the nested windows stay one linked set of four");

        doc.undo();
        assert_eq!(link(&doc.map, half).0, pair.0);
        assert_eq!(link(&doc.map, copy), pair, "one undo step links both halves again");

        let post = Brush::from_points(
            &[
                DVec3::new(-70.0, 5.0, 12.0),
                DVec3::new(-52.0, 5.0, 12.0),
                DVec3::new(-70.0, 5.0, 30.0),
                DVec3::new(-52.0, 5.0, 30.0),
                DVec3::new(-70.0, 41.0, 12.0),
                DVec3::new(-52.0, 29.0, 30.0),
            ],
            &[],
            "post",
        )
        .unwrap();
        let first = doc.edit("post", |m, s| {
            s.clear();
            s.select_node(m.insert(layer, NodeKind::Brush(post)));
            group_selection(m, s, "post", layer).unwrap()
        });
        select(&mut doc, &[first]);
        let second = doc.edit("link", |m, s| duplicate_linked(m, s, DVec3::new(48.0, 0.0, 16.0), EditOptions::default()))[0];
        select(&mut doc, &[first]);
        let third = doc.edit("link", |m, s| duplicate_linked(m, s, DVec3::new(-32.0, 8.0, 0.0), EditOptions::default()))[0];
        select(&mut doc, &[third]);
        doc.edit("turn", |m, s| transform_selection(m, s, &rotation_about(DVec3::new(-90.0, 0.0, 20.0), DVec3::Y, 30.0), EditOptions::default()));
        let kept = [first, third].map(|g| link(&doc.map, g));
        assert!(kept[1].1 != DMat4::IDENTITY && kept[0].0 == kept[1].0 && kept[0].0.is_some(), "{kept:?}");

        select(&mut doc, &[second]);
        assert_eq!(doc.edit("Separate Linked Groups", |m, s| unlink_groups(m, s)), 1);
        assert_eq!(link(&doc.map, second), (None, DMat4::IDENTITY));
        assert_eq!([first, third].map(|g| link(&doc.map, g)), kept, "a set of three keeps its other two linked");
    }

    #[test]
    fn select_linked_picks_every_member_of_the_touched_sets() {
        let mut m = Map::new();
        let layer = m.default_layer();
        let mut s = Selection::default();
        let frame = create_brush(&mut m, layer, Brush::from_aabb(&Aabb::new(DVec3::new(14.0, 10.0, 20.0), DVec3::new(22.0, 18.0, 23.0)), "frame").unwrap());
        s.select_node(frame);
        let window = group_selection(&mut m, &mut s, "window", layer).unwrap();
        let twin = duplicate_linked(&mut m, &mut s, DVec3::new(10.0, 0.0, -2.0), EditOptions::default())[0];
        s.clear();
        let wall = create_brush(&mut m, layer, crate::linked::tests::wedge());
        s.nodes.extend([wall, window, twin]);
        let half = group_selection(&mut m, &mut s, "half", layer).unwrap();
        let copy = duplicate_linked(&mut m, &mut s, DVec3::new(-96.0, 8.0, 40.0), EditOptions::default())[0];
        let windows: BTreeSet<NodeId> =
            [half, copy].iter().flat_map(|g| m.get(*g).unwrap().children.clone()).filter(|c| matches!(m.get(*c).unwrap().kind, NodeKind::Group(_))).collect();
        assert_eq!(windows.len(), 4);

        s.clear();
        let post = create_brush(&mut m, layer, Brush::from_aabb(&Aabb::new(DVec3::new(-70.0, 5.0, 12.0), DVec3::new(-52.0, 41.0, 30.0)), "post").unwrap());
        s.select_node(post);
        let post_group = group_selection(&mut m, &mut s, "post", layer).unwrap();
        let post_twin = duplicate_linked(&mut m, &mut s, DVec3::new(0.0, 0.0, 64.0), EditOptions::default())[0];
        let loose = create_brush(&mut m, layer, Brush::from_aabb(&Aabb::new(DVec3::new(200.0, -3.0, 7.0), DVec3::new(230.0, 9.0, 50.0)), "loose").unwrap());

        let run = |m: &Map, nodes: &[NodeId], faces: &[(NodeId, usize)]| {
            let mut s = Selection::default();
            s.nodes.extend(nodes);
            s.faces.extend(faces);
            let n = select_linked(m, &mut s);
            (n, s.nodes, s.faces.len())
        };
        let set = |ids: &[NodeId]| ids.iter().copied().collect::<BTreeSet<NodeId>>();

        assert_eq!(run(&m, &[], &[]), (0, set(&[]), 0), "nothing selected");
        assert_eq!(run(&m, &[loose], &[]), (0, set(&[loose]), 0), "nothing linked keeps the selection");
        assert_eq!(run(&m, &[half], &[]), (2, set(&[half, copy]), 0), "one member picks its partner");
        assert_eq!(run(&m, &[wall], &[]), (2, set(&[half, copy]), 0), "a brush inside a half picks the half's set");
        assert_eq!(run(&m, &[], &[(wall, 1)]), (2, set(&[half, copy]), 0), "a face counts as its brush");
        assert_eq!(run(&m, &[frame], &[]), (4, windows.clone(), 0), "a nested window picks the window set");
        assert_eq!(run(&m, &[half, post_group, loose], &[]), (4, set(&[half, copy, post_group, post_twin]), 0), "two sets at once, the plain brush drops out");

        set_hidden(&mut m, &[copy], true);
        set_locked(&mut m, &[post_twin], true);
        assert_eq!(run(&m, &[half, post_group], &[]), (2, set(&[half, post_group]), 0), "hidden and locked members are left out");

        set_hidden(&mut m, &[half], true);
        assert_eq!(run(&m, &[wall], &[]), (0, set(&[wall]), 0), "every member hidden keeps the selection");
    }

    #[test]
    fn linked_array_wraps_a_loose_brush_in_one_group() {
        let (mut m, ids) = world_with_boxes();
        let mut sel = Selection::default();
        sel.nodes.insert(ids[0]);
        let layer = m.default_layer();
        let spec = ArraySpec { count: 2, offset: DVec3::new(100.0, 0.0, 0.0), linked: true, ..Default::default() };
        let made = array_copies(&mut m, &mut sel, &spec, layer, EditOptions::default());
        assert_eq!(made.len(), 2);
        let links: BTreeSet<_> = made
            .iter()
            .flatten()
            .filter_map(|id| match &m.get(*id)?.kind {
                NodeKind::Group(g) => g.link_id,
                _ => None,
            })
            .collect();
        assert_eq!(links.len(), 1, "every copy shares the original's link id");
        assert_eq!(m.brush_count(), 5);
    }

    #[test]
    fn subtract_splits_target() {
        let (mut m, ids) = world_with_boxes();
        let mut sel = Selection::default();
        sel.nodes.insert(ids[1]);
        let (changed, replaced) = csg_subtract(&mut m, &mut sel, csg::CarveMaterial::Cutter);
        assert_eq!(changed, 1);
        assert_eq!(m.brush_count(), 5);
        assert_eq!(replaced[&ids[1]], Vec::<NodeId>::new(), "the cutter is gone without a replacement");
        assert_eq!(replaced[&ids[0]].len(), 4, "the target maps to its pieces");
        assert!(replaced[&ids[0]].iter().all(|id| m.brush(*id).is_some()));
        assert!(!replaced.contains_key(&ids[2]), "brushes the cutter missed keep their ids");
    }

    #[test]
    fn hollow_maps_each_brush_to_its_walls() {
        let (mut m, ids) = world_with_boxes();
        let mut sel = Selection::default();
        sel.nodes.insert(ids[0]);
        let replaced = csg_hollow(&mut m, &mut sel, 4.0);
        assert_eq!(replaced.len(), 1);
        assert_eq!(replaced[&ids[0]].len(), sel.nodes.len());
        assert!(!m.contains(ids[0]));
    }

    fn in_entity(m: &mut Map, id: NodeId, classname: &str) -> NodeId {
        let l = m.default_layer();
        let e = m.insert(l, NodeKind::Entity(Entity::new(classname)));
        m.reparent(id, e);
        e
    }

    #[test]
    fn csg_and_join_remove_emptied_brush_entities() {
        let (mut m, ids) = world_with_boxes();
        let cutter = in_entity(&mut m, ids[1], "func_detail");
        let mut sel = Selection::default();
        sel.nodes.insert(ids[1]);
        csg_subtract(&mut m, &mut sel, csg::CarveMaterial::Cutter);
        assert!(!m.contains(cutter), "the cutter's entity went with it");

        for op in 0..3 {
            let (mut m, ids) = world_with_boxes();
            let a = in_entity(&mut m, ids[0], "func_wall");
            let b = in_entity(&mut m, ids[1], "func_door");
            let mut sel = Selection::default();
            sel.nodes.extend([ids[0], ids[1]]);
            let result = match op {
                0 => csg_merge(&mut m, &mut sel, "m"),
                1 => csg_intersect(&mut m, &mut sel),
                _ => join_meshes(&mut m, &mut sel),
            };
            let result = result.unwrap();
            assert_eq!(m.get(result).unwrap().parent, Some(a), "op {op}");
            assert!(!m.contains(b), "op {op} left an empty brush entity");
        }

        let (mut m, ids) = world_with_boxes();
        let door = in_entity(&mut m, ids[1], "func_door");
        let mut sel = Selection::default();
        sel.nodes.insert(ids[1]);
        select_touching(&mut m, &mut sel, &[], false);
        assert!(!m.contains(door));
    }

    #[test]
    fn replacing_brushes_keeps_their_name() {
        let named = |m: &Map, ids: &[NodeId]| ids.iter().all(|id| m.get(*id).unwrap().label.as_deref() == Some("pillar"));
        for op in 0..6 {
            let (mut m, ids) = world_with_boxes();
            m.rename(ids[1], "pillar");
            let mut sel = Selection::default();
            sel.nodes.extend([ids[0], ids[1]]);
            let result = match op {
                0 => vec![csg_merge(&mut m, &mut sel, "m").unwrap()],
                1 => vec![csg_intersect(&mut m, &mut sel).unwrap()],
                2 => convert_to_mesh(&mut m, &mut sel, true),
                3 => {
                    let meshes = convert_to_mesh(&mut m, &mut sel, false);
                    assert_eq!(m.get(meshes[0]).unwrap().label, None, "the unnamed brush stays unnamed");
                    sel.nodes = meshes[1..].iter().copied().collect();
                    convert_to_brushes(&mut m, &mut sel)
                }
                4 => {
                    sel.nodes.remove(&ids[0]);
                    csg_hollow(&mut m, &mut sel, 4.0).remove(&ids[1]).unwrap()
                }
                _ => {
                    sel.nodes.remove(&ids[1]);
                    csg_subtract(&mut m, &mut sel, csg::CarveMaterial::Cutter).1.remove(&ids[1]).unwrap()
                }
            };
            assert!(!result.is_empty() && named(&m, &result), "op {op}");
        }
    }

    #[test]
    fn join_keeps_the_first_mesh() {
        let (mut m, ids) = world_with_boxes();
        let mut sel = Selection::default();
        sel.nodes.extend([ids[0], ids[1]]);
        let meshes = convert_to_mesh(&mut m, &mut sel, false);
        m.mesh_mut(meshes[0]).unwrap().decal = true;
        m.rename(meshes[1], "pillar");
        sel.nodes.extend(meshes.iter().copied());
        let joined = join_meshes(&mut m, &mut sel).unwrap();
        assert_eq!(joined, meshes[0]);
        assert!(m.mesh(joined).unwrap().decal);
        assert_eq!(m.get(joined).unwrap().label.as_deref(), Some("pillar"), "the unnamed first mesh takes the other one's name");
        assert!(!m.contains(meshes[1]));
        assert_eq!(m.mesh(joined).unwrap().faces.len(), 12);
    }

    #[test]
    fn duplicate_and_delete() {
        let (mut m, ids) = world_with_boxes();
        let mut sel = Selection::default();
        sel.nodes.insert(ids[2]);
        let new = duplicate_selection(&mut m, &mut sel, DVec3::new(16.0, 0.0, 0.0), EditOptions::default());
        assert_eq!(new.len(), 1);
        assert!((m.bounds(new[0]).min.x - 116.0).abs() < 1e-9);
        delete_selection(&mut m, &mut sel);
        assert_eq!(m.brush_count(), 3);
    }

    #[test]
    fn deleting_a_selected_layer_removes_it_and_its_contents() {
        let mut m = Map::new();
        let l2 = m.add_layer("Trees");
        let brush = create_brush(&mut m, l2, Brush::from_aabb(&Aabb::new(DVec3::splat(-8.0), DVec3::splat(8.0)), "t").unwrap());
        let mut sel = Selection::default();
        sel.nodes.insert(l2);
        delete_selection(&mut m, &mut sel);
        assert!(m.get(l2).is_none(), "the layer is gone");
        assert!(m.get(brush).is_none(), "its brush went with it");
        assert!(!m.layers.contains(&l2));
    }

    #[test]
    fn select_touching_finds_intersections() {
        let (mut m, ids) = world_with_boxes();
        let mut sel = Selection::default();
        sel.nodes.insert(ids[1]);
        select_touching(&mut m, &mut sel, &[], false);
        assert_eq!(sel.nodes.iter().copied().collect::<Vec<_>>(), vec![ids[0]]);
        assert!(!m.contains(ids[1]));
    }

    #[test]
    fn select_touching_skips_a_brush_that_only_shares_a_face() {
        let mut m = Map::new();
        let l = m.default_layer();
        let floor = create_brush(&mut m, l, Brush::from_aabb(&Aabb::new(DVec3::new(-64.0, -16.0, -64.0), DVec3::new(64.0, 0.0, 64.0)), "floor").unwrap());
        let pillar = create_brush(&mut m, l, Brush::from_aabb(&Aabb::new(DVec3::new(-8.0, 0.0, -8.0), DVec3::new(8.0, 64.0, 8.0)), "pillar").unwrap());
        let mut sel = Selection::default();
        sel.nodes.insert(floor);
        select_touching(&mut m, &mut sel, &[], false);
        assert!(sel.nodes.is_empty());
        assert!(m.contains(pillar) && !m.contains(floor));
    }

    #[test]
    fn brush_entity_round_trip() {
        let (mut m, ids) = world_with_boxes();
        let layer = m.default_layer();
        let mut sel = Selection::default();
        sel.nodes.insert(ids[2]);
        let e = create_brush_entity(&mut m, &mut sel, "func_door", layer).unwrap();
        assert_eq!(m.owning_entity(ids[2]), Some(e));
        sel.nodes.clear();
        sel.nodes.insert(e);
        move_brushes_to_world(&mut m, &mut sel, layer);
        assert!(!m.contains(e));
        assert_eq!(m.owning_entity(ids[2]), None);
    }

    #[test]
    fn rotate_entity_angles() {
        let mut m = Map::new();
        let l = m.default_layer();
        let e = create_point_entity(&mut m, l, "light", DVec3::new(16.0, 0.0, 0.0));
        transform_nodes(&mut m, &[e], &rotation_about(DVec3::ZERO, DVec3::Y, 90.0), EditOptions::default());
        let ent = m.entity(e).unwrap();
        assert!(td_core::vec_approx_eq(ent.origin, DVec3::new(0.0, 0.0, -16.0)));
        assert!((ent.angles.y - 90.0).abs() < 1e-6);
    }

    #[test]
    fn group_ungroup_and_isolate() {
        let (mut m, ids) = world_with_boxes();
        let layer = m.default_layer();
        let mut sel = Selection::default();
        sel.nodes.insert(ids[0]);
        sel.nodes.insert(ids[1]);
        let g = group_selection(&mut m, &mut sel, "g", layer).unwrap();
        assert_eq!(selectable_objects(&m, &[]), vec![ids[2], g]);
        isolate_selection(&mut m, &sel);
        assert!(m.is_hidden(ids[2]) && !m.is_hidden(ids[0]));
        unhide_all(&mut m);
        ungroup_selection(&mut m, &mut sel);
        assert!(!m.contains(g));
        assert_eq!(sel.nodes.len(), 2);

        let g = group_selection(&mut m, &mut sel, "g", layer).unwrap();
        set_locked(&mut m, &[ids[0]], true);
        ungroup_selection(&mut m, &mut sel);
        assert!(!m.contains(g));
        assert_eq!(sel.nodes.iter().copied().collect::<Vec<_>>(), [ids[1]], "the locked child stays out of the selection");
    }

    #[test]
    fn dropping_a_brush_on_a_loose_brush_groups_them() {
        let (mut m, ids) = world_with_boxes();
        let layer = m.default_layer();
        let plan = drop_plan(&m, &[ids[1]], ids[0], |_| true);
        assert_eq!(plan, Some(DropPlan::GroupWith(ids[0])));
        let mut sel = Selection::default();
        drop_nodes(&mut m, &mut sel, &[ids[1]], plan.unwrap());
        let group = *sel.nodes.iter().next().unwrap();
        assert!(matches!(m.get(group).map(|n| &n.kind), Some(NodeKind::Group(_))));
        assert_eq!(m.get(group).unwrap().parent, Some(layer));
        assert_eq!(m.get(group).unwrap().children, vec![ids[0], ids[1]]);

        assert_eq!(drop_plan(&m, &[ids[2]], ids[1], |_| true), Some(DropPlan::Into(group)), "a brush in a group sends drops to the group");
        assert_eq!(drop_plan(&m, &[ids[1]], ids[0], |_| true), None, "already in that group");
        assert_eq!(drop_plan(&m, &[group], ids[0], |_| true), None, "a group cannot go inside itself");
        assert_eq!(drop_plan(&m, &[layer], group, |_| true), None, "layers have no parent");
    }

    #[test]
    fn dropping_into_layers_groups_and_brush_entities() {
        let (mut m, ids) = world_with_boxes();
        let layer = m.default_layer();
        let door = in_entity(&mut m, ids[0], "func_door");
        let light = m.insert(layer, NodeKind::Entity(Entity::new("light")));
        assert_eq!(drop_plan(&m, &[ids[1]], door, |_| true), Some(DropPlan::Into(door)));
        assert_eq!(drop_plan(&m, &[ids[1]], ids[0], |_| true), Some(DropPlan::Into(door)), "a brush of the entity sends it to the entity");
        assert_eq!(drop_plan(&m, &[ids[1]], door, |_| false), Some(DropPlan::GroupWith(door)), "a point entity takes no brushes");
        assert_eq!(drop_plan(&m, &[light], ids[0], |_| true), None, "an entity takes only geometry");

        let mut sel = Selection::default();
        drop_nodes(&mut m, &mut sel, &[ids[0]], DropPlan::Into(layer));
        assert!(!m.contains(door), "the emptied entity goes away");
        assert_eq!(m.get(ids[0]).unwrap().parent, Some(layer));

        m.get_mut(layer).unwrap().locked = true;
        assert_eq!(drop_plan(&m, &[ids[1]], ids[2], |_| true), None, "nothing goes into a locked layer");
    }

    #[test]
    fn shear_moves_one_side_and_keeps_the_opposite_fixed() {
        let b = Aabb::new(DVec3::new(0.0, 0.0, 0.0), DVec3::new(64.0, 32.0, 16.0));
        let m = shear_side(&b, 1, true, DVec3::new(24.0, 0.0, -8.0)).unwrap();
        for c in b.corners() {
            let p = m.transform_point3(c);
            if c.y == 0.0 {
                assert!(p.abs_diff_eq(c, 1e-9), "{c} on the fixed side moved to {p}");
            } else {
                assert!(p.abs_diff_eq(c + DVec3::new(24.0, 0.0, -8.0), 1e-9), "{c} on the moved side went to {p}");
            }
        }

        assert!((m.determinant() - 1.0).abs() < 1e-12, "a shear keeps the volume");
    }

    #[test]
    fn shear_of_the_min_side_mirrors_the_max_side() {
        let b = Aabb::new(DVec3::new(-10.0, 5.0, 0.0), DVec3::new(30.0, 25.0, 40.0));
        let m = shear_side(&b, 0, false, DVec3::new(0.0, 0.0, 12.0)).unwrap();
        assert!(m.transform_point3(DVec3::new(30.0, 7.0, 3.0)).abs_diff_eq(DVec3::new(30.0, 7.0, 3.0), 1e-9));
        assert!(m.transform_point3(DVec3::new(-10.0, 7.0, 3.0)).abs_diff_eq(DVec3::new(-10.0, 7.0, 15.0), 1e-9));
        let mid = m.transform_point3(DVec3::new(10.0, 7.0, 3.0));
        assert!(mid.abs_diff_eq(DVec3::new(10.0, 7.0, 9.0), 1e-9), "points between slide in proportion, got {mid}");
    }

    #[test]
    fn shear_ignores_the_offset_along_its_own_axis_and_flat_bounds() {
        let b = Aabb::new(DVec3::ZERO, DVec3::new(10.0, 10.0, 0.0));
        assert!(shear_side(&b, 2, true, DVec3::X).is_none());
        assert!(shear_side(&b, 3, true, DVec3::X).is_none());
        let m = shear_side(&b, 0, true, DVec3::new(5.0, 3.0, 0.0)).unwrap();
        assert!(m.transform_point3(DVec3::new(10.0, 0.0, 0.0)).abs_diff_eq(DVec3::new(10.0, 3.0, 0.0), 1e-9));
    }

    #[test]
    fn sheared_brush_stays_convex_and_valid() {
        let mut m = Map::new();
        let l = m.default_layer();
        let b = Aabb::new(DVec3::ZERO, DVec3::new(64.0, 64.0, 64.0));
        let id = create_brush(&mut m, l, Brush::from_aabb(&b, "a").unwrap());
        let mut sel = Selection::default();
        sel.nodes.insert(id);
        let mat = shear_side(&b, 1, true, DVec3::new(32.0, 0.0, 16.0)).unwrap();
        shear_selection(&mut m, &sel, &mat, EditOptions::default());
        let sheared = m.brush(id).unwrap();
        assert_eq!(sheared.faces.len(), 6);
        assert!(sheared.vertices.iter().any(|v| v.abs_diff_eq(DVec3::new(96.0, 64.0, 80.0), 1e-6)));
        assert!(sheared.validate().is_ok());
        assert!((sheared.volume() - 64.0 * 64.0 * 64.0).abs() < 1.0);
    }

    #[test]
    fn shear_leans_meshes_moves_points_and_leaves_terrain_put() {
        let mut m = Map::new();
        let l = m.default_layer();
        let b = Aabb::new(DVec3::ZERO, DVec3::splat(64.0));
        let mesh = m.insert(l, NodeKind::Mesh(td_geom::mesh_shapes::cuboid(&b, "m")));
        let mut e = Entity::new("info_player_start");
        e.origin = DVec3::new(32.0, 64.0, 32.0);
        e.properties.insert("angle".into(), "90".into());
        let ent = m.insert(l, NodeKind::Entity(e.clone()));
        let terrain = m.insert(l, NodeKind::Terrain(td_geom::Terrain::new(DVec3::ZERO, [3, 3], 32.0, "t")));
        let mut sel = Selection::default();
        sel.nodes.extend([mesh, ent, terrain]);
        let before = m.clone();
        let mat = shear_side(&b, 1, true, DVec3::new(32.0, 0.0, 0.0)).unwrap();
        shear_selection(&mut m, &sel, &mat, EditOptions::default());

        for (v, old) in m.mesh(mesh).unwrap().vertices.iter().zip(&before.mesh(mesh).unwrap().vertices) {
            assert!(v.abs_diff_eq(*old + DVec3::X * old.y * 0.5, 1e-9), "{old} went to {v}");
        }

        let Some(NodeKind::Entity(moved)) = m.get(ent).map(|n| &n.kind) else { panic!("entity gone") };
        assert_eq!(moved.origin, DVec3::new(64.0, 64.0, 32.0), "the entity rides with the side it is on");
        assert_eq!((moved.angles, &moved.properties), (e.angles, &e.properties), "it keeps its facing and quake angle");
        assert_eq!(m.get(terrain), before.get(terrain), "a terrain cannot lean");
    }

    #[test]
    fn dropping_lands_each_object_on_what_is_under_it() {
        let mut m = Map::new();
        let l = m.default_layer();
        let cube = |m: &mut Map, min: DVec3, size: f64| create_brush(m, l, Brush::from_aabb(&Aabb::new(min, min + DVec3::splat(size)), "c").unwrap());
        create_brush(&mut m, l, Brush::from_aabb(&Aabb::new(DVec3::new(-256.0, -16.0, -256.0), DVec3::new(256.0, 0.0, 256.0)), "floor").unwrap());
        let low = cube(&mut m, DVec3::new(0.0, 64.0, 0.0), 32.0);
        let high = cube(&mut m, DVec3::new(8.0, 200.0, 8.0), 16.0);
        let away = cube(&mut m, DVec3::new(1000.0, 64.0, 0.0), 16.0);
        let trigger = m.insert(l, NodeKind::Entity(Entity::new("trigger_once")));
        create_brush(&mut m, trigger, Brush::from_aabb(&Aabb::new(DVec3::new(-64.0, 0.0, -64.0), DVec3::new(64.0, 48.0, 64.0)), "t").unwrap());
        let mut sel = Selection::default();
        sel.nodes.extend([high, low, away]);
        assert_eq!(drop_selection(&mut m, &sel, EditOptions::default()), 2);
        assert_eq!(m.bounds(low).min.y, 0.0, "the trigger is not a floor");
        assert_eq!(m.bounds(high).min.y, 32.0, "the higher box lands on the lower one where it ended up");
        assert_eq!(m.bounds(away).min.y, 64.0, "nothing is under it");
        assert_eq!(drop_selection(&mut m, &sel, EditOptions::default()), 0, "resting objects stay put");

        let ground = m.insert(l, NodeKind::Terrain(td_geom::Terrain::new(DVec3::new(900.0, -40.0, -100.0), [9, 9], 32.0, "g")));
        assert!(m.bounds(ground).max.x > 1016.0);
        sel.nodes.clear();
        sel.nodes.insert(away);
        assert_eq!(drop_selection(&mut m, &sel, EditOptions::default()), 1);
        assert_eq!(m.bounds(away).min.y, -40.0, "it rests on the terrain");
    }

    #[test]
    fn snapping_moves_each_object_to_the_nearest_wall_beside_it() {
        let mut m = Map::new();
        let l = m.default_layer();
        let block = |m: &mut Map, min: DVec3, max: DVec3| create_brush(m, l, Brush::from_aabb(&Aabb::new(min, max), "c").unwrap());
        block(&mut m, DVec3::new(-256.0, -16.0, -256.0), DVec3::new(256.0, 0.0, 256.0));
        block(&mut m, DVec3::new(128.0, 0.0, -256.0), DVec3::new(144.0, 128.0, 256.0));
        block(&mut m, DVec3::new(-256.0, 0.0, -96.0), DVec3::new(256.0, 128.0, -80.0));
        let near_x = block(&mut m, DVec3::new(64.0, 0.0, 0.0), DVec3::new(96.0, 32.0, 32.0));
        let near_z = block(&mut m, DVec3::new(-32.0, 0.0, -64.0), DVec3::new(0.0, 32.0, -32.0));
        let alone = block(&mut m, DVec3::new(1000.0, 0.0, 1000.0), DVec3::new(1032.0, 32.0, 1032.0));
        let mut sel = Selection::default();
        sel.nodes.extend([near_x, near_z, alone]);
        assert_eq!(snap_to_wall_selection(&mut m, &sel, EditOptions::default()), 2);
        assert_eq!(m.bounds(near_x).min, DVec3::new(96.0, 0.0, 0.0), "it slides along the floor to the wall at x 128");
        assert_eq!(m.bounds(near_z).min, DVec3::new(-32.0, 0.0, -80.0), "the wall at z -80 is nearer than the one at x 128");
        assert_eq!(m.bounds(alone).min, DVec3::new(1000.0, 0.0, 1000.0), "nothing is beside it");
        assert_eq!(snap_to_wall_selection(&mut m, &sel, EditOptions::default()), 0, "touching objects stay put");
    }
}
