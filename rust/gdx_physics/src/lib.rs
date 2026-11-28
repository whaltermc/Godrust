//! Navigation mesh pathfinding (A*) and physics broadphase (BVH). Phase 5.
//! All FFI functions use opaque handles and POD buffers only.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::sync::{Mutex, OnceLock};

use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

/// Error codes for the navigation layer.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum NavError {
    Ok = 0,
    NotFound = -1,
    InvalidHandle = -2,
    OutOfMemory = -3,
}

/// Opaque handle to a navigation mesh (navmesh).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct NavMeshHandle(pub u64);

/// A single navmesh polygon vertex (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct NavVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// A navmesh polygon (references vertex indices).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct NavPolygon {
    pub vertex_indices: [u32; 4],
    pub vertex_count: u32,
}

/// A pathfinding result waypoint (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct NavPathPoint {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Navmesh storage (keyed by opaque u64 handle).
type NavMeshMap = HashMap<u64, NavMesh>;

static NAV_MESHES: OnceLock<Mutex<NavMeshMap>> = OnceLock::new();

fn nav_meshes() -> &'static Mutex<HashMap<u64, NavMesh>> {
    NAV_MESHES.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_NAV_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_nav_handle() -> u64 {
    NEXT_NAV_HANDLE.fetch_add(1, AtomicOrdering::Relaxed)
}

/// A navigation mesh: vertices + polygons + adjacency (shared edges).
#[derive(Debug, Clone)]
struct NavMesh {
    vertices: Vec<NavVertex>,
    polygons: Vec<NavPolygon>,
    // For each polygon, list of (edge_vertex_a, edge_vertex_b, neighbor_polygon_idx)
    adjacency: Vec<Vec<(u32, u32, u32)>>,
}

/// A* search node.
#[derive(Clone)]
struct SearchNode {
    polygon_idx: u32,
    g_cost: f32,
    h_cost: f32,
}

impl SearchNode {
    fn f_cost(&self) -> f32 {
        self.g_cost + self.h_cost
    }
}

impl Ord for SearchNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f_cost()
            .partial_cmp(&self.f_cost())
            .unwrap_or(Ordering::Equal)
    }
}

impl PartialOrd for SearchNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Eq for SearchNode {}

impl PartialEq for SearchNode {
    fn eq(&self, other: &Self) -> bool {
        self.polygon_idx == other.polygon_idx
    }
}

/// Create a new navmesh.
///
/// Returns a handle or 0 on failure.
///
/// # Safety
/// Caller must eventually call `gfx_navmesh_destroy`.
pub unsafe extern "C" fn gfx_navmesh_create() -> u64 {
    let handle = next_nav_handle();
    nav_meshes().lock().unwrap().insert(
        handle,
        NavMesh {
            vertices: Vec::new(),
            polygons: Vec::new(),
            adjacency: Vec::new(),
        },
    );
    handle
}

/// Destroy a navmesh.
///
/// # Safety
/// `handle` must have been returned by `gfx_navmesh_create`.
pub unsafe extern "C" fn gfx_navmesh_destroy(handle: u64) {
    nav_meshes().lock().unwrap().remove(&handle);
}

/// Add a vertex to a navmesh. Returns the vertex index.
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_navmesh_add_vertex(handle: u64, x: f32, y: f32, z: f32) -> i32 {
    let mut meshes = match nav_meshes().lock() {
        Ok(m) => m,
        Err(_) => return -1,
    };
    match meshes.get_mut(&handle) {
        Some(mesh) => {
            mesh.vertices.push(NavVertex { x, y, z });
            (mesh.vertices.len() - 1) as i32
        }
        None => -2,
    }
}

/// Add a polygon to a navmesh. Returns the polygon index.
/// `vertex_indices` must point to `vertex_count` vertex indices (max 4).
///
/// # Safety
/// `handle` must be valid. `vertex_indices` must be valid for `vertex_count` elements.
pub unsafe extern "C" fn gfx_navmesh_add_polygon(
    handle: u64,
    vertex_indices: *const u32,
    vertex_count: u32,
) -> i32 {
    if vertex_indices.is_null() || vertex_count == 0 || vertex_count > 4 {
        return -1;
    }
    let indices = unsafe { std::slice::from_raw_parts(vertex_indices, vertex_count as usize) };
    let mut mesh_indices = [0u32; 4];
    for (i, &idx) in indices.iter().enumerate() {
        mesh_indices[i] = idx;
    }

    let mut meshes = match nav_meshes().lock() {
        Ok(m) => m,
        Err(_) => return -1,
    };
    match meshes.get_mut(&handle) {
        Some(mesh) => {
            mesh.polygons.push(NavPolygon {
                vertex_indices: mesh_indices,
                vertex_count,
            });
            mesh.adjacency.push(Vec::new());
            (mesh.polygons.len() - 1) as i32
        }
        None => -2,
    }
}

/// Add an adjacency edge between two polygons.
/// `va`/`vb` are the shared edge vertices (in either order).
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_navmesh_add_adjacency(
    handle: u64,
    poly_a: u32,
    poly_b: u32,
    va: u32,
    vb: u32,
) -> i32 {
    let mut meshes = match nav_meshes().lock() {
        Ok(m) => m,
        Err(_) => return -1,
    };
    match meshes.get_mut(&handle) {
        Some(mesh) => {
            if poly_a as usize >= mesh.polygons.len() || poly_b as usize >= mesh.polygons.len() {
                return -2;
            }
            mesh.adjacency[poly_a as usize].push((va, vb, poly_b));
            mesh.adjacency[poly_b as usize].push((vb, va, poly_a));
            0
        }
        None => -2,
    }
}

/// Find a path from `start_polygon` to `end_polygon` using A*.
/// Writes waypoint indices to `out_waypoints` (must hold `max_waypoints` entries).
/// Returns the number of waypoints written, or negative on error.
///
/// # Safety
/// `handle`, `out_waypoints` must be valid.
pub unsafe extern "C" fn gfx_navmesh_find_path(
    handle: u64,
    start_polygon: u32,
    end_polygon: u32,
    out_waypoints: *mut NavPathPoint,
    max_waypoints: i32,
) -> i32 {
    if out_waypoints.is_null() || max_waypoints <= 0 {
        return -1;
    }

    let meshes = match nav_meshes().lock() {
        Ok(m) => m,
        Err(_) => return -1,
    };
    let mesh = match meshes.get(&handle) {
        Some(m) => m,
        None => return -2,
    };

    if start_polygon as usize >= mesh.polygons.len() || end_polygon as usize >= mesh.polygons.len()
    {
        return 0; // no path (out of bounds)
    }

    // A* search
    let mut open: BinaryHeap<SearchNode> = BinaryHeap::new();
    let mut g_costs: Vec<f32> = vec![f32::INFINITY; mesh.polygons.len()];
    let mut parents: Vec<Option<u32>> = vec![None; mesh.polygons.len()];
    let mut closed: Vec<bool> = vec![false; mesh.polygons.len()];

    let end_center = polygon_center(mesh, end_polygon as usize);
    let start_center = polygon_center(mesh, start_polygon as usize);

    g_costs[start_polygon as usize] = 0.0;
    open.push(SearchNode {
        polygon_idx: start_polygon,
        g_cost: 0.0,
        h_cost: distance(start_center, end_center),
    });

    let mut found = false;
    while let Some(current) = open.pop() {
        if current.polygon_idx == end_polygon {
            found = true;
            break;
        }
        if closed[current.polygon_idx as usize] {
            continue;
        }
        closed[current.polygon_idx as usize] = true;

        for &(va, vb, neighbor) in &mesh.adjacency[current.polygon_idx as usize] {
            if closed[neighbor as usize] {
                continue;
            }

            let neighbor_center = polygon_center(mesh, neighbor as usize);
            let edge_center = midpoint(mesh.vertices[va as usize], mesh.vertices[vb as usize]);
            let edge_cost = distance(
                current_center(mesh, current.polygon_idx as usize),
                edge_center,
            ) + distance(edge_center, neighbor_center);
            let tentative_g = current.g_cost + edge_cost;

            if tentative_g < g_costs[neighbor as usize] {
                g_costs[neighbor as usize] = tentative_g;
                parents[neighbor as usize] = Some(current.polygon_idx);
                open.push(SearchNode {
                    polygon_idx: neighbor,
                    g_cost: tentative_g,
                    h_cost: distance(neighbor_center, end_center),
                });
            }
        }
    }

    if !found {
        return 0; // no path
    }

    // Reconstruct path (polygon indices, reversed)
    let mut path_polys: Vec<u32> = Vec::new();
    let mut current: Option<u32> = Some(end_polygon);
    while let Some(p) = current {
        path_polys.push(p);
        current = parents[p as usize];
    }
    path_polys.reverse();

    // Build waypoints
    let mut waypoints: Vec<NavPathPoint> = Vec::with_capacity(path_polys.len());

    if path_polys.len() == 1 {
        // Start and end are the same polygon - just return the center
        let center = polygon_center(mesh, path_polys[0] as usize);
        waypoints.push(NavPathPoint {
            x: center.0,
            y: center.1,
            z: center.2,
        });
    } else {
        waypoints.push(NavPathPoint {
            x: start_center.0,
            y: start_center.1,
            z: start_center.2,
        });

        for i in 0..path_polys.len() - 1 {
            let poly_a = path_polys[i] as usize;
            let poly_b = path_polys[i + 1] as usize;
            let mut edge_center = None;
            for &(va, vb, neighbor) in &mesh.adjacency[poly_a] {
                if neighbor == poly_b as u32 {
                    edge_center = Some(midpoint(
                        mesh.vertices[va as usize],
                        mesh.vertices[vb as usize],
                    ));
                    break;
                }
            }
            let (wx, wy, wz) = match edge_center {
                Some((x, y, z)) => (x, y, z),
                None => {
                    let c = polygon_center(mesh, poly_b);
                    (c.0, c.1, c.2)
                }
            };
            waypoints.push(NavPathPoint {
                x: wx,
                y: wy,
                z: wz,
            });
        }
        // End at end center
        waypoints.push(NavPathPoint {
            x: end_center.0,
            y: end_center.1,
            z: end_center.2,
        });
    }

    if waypoints.len() > max_waypoints as usize {
        return -3; // buffer too small
    }

    for (i, wp) in waypoints.iter().enumerate() {
        unsafe {
            *out_waypoints.add(i) = NavPathPoint {
                x: wp.x,
                y: wp.y,
                z: wp.z,
            };
        }
    }
    waypoints.len() as i32
}

/// Center point of a polygon (average of vertices).
fn polygon_center(mesh: &NavMesh, poly_idx: usize) -> (f32, f32, f32) {
    let poly = &mesh.polygons[poly_idx];
    let mut sx = 0.0f32;
    let mut sy = 0.0f32;
    let mut sz = 0.0f32;
    for i in 0..poly.vertex_count as usize {
        let v = &mesh.vertices[poly.vertex_indices[i] as usize];
        sx += v.x;
        sy += v.y;
        sz += v.z;
    }
    let n = poly.vertex_count as f32;
    (sx / n, sy / n, sz / n)
}

/// Center of a polygon used during search.
fn current_center(mesh: &NavMesh, poly_idx: usize) -> (f32, f32, f32) {
    polygon_center(mesh, poly_idx)
}

/// Midpoint between two vertices.
fn midpoint(a: NavVertex, b: NavVertex) -> (f32, f32, f32) {
    ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0, (a.z + b.z) / 2.0)
}

/// Euclidean distance between two 3D points.
fn distance(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    let dz = a.2 - b.2;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Clear all polygons and vertices from a navmesh (reset).
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_navmesh_clear(handle: u64) -> i32 {
    let mut meshes = match nav_meshes().lock() {
        Ok(m) => m,
        Err(_) => return -1,
    };
    match meshes.get_mut(&handle) {
        Some(mesh) => {
            mesh.vertices.clear();
            mesh.polygons.clear();
            mesh.adjacency.clear();
            0
        }
        None => -2,
    }
}

/// Get polygon count in a navmesh (validity check).
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_navmesh_polygon_count(handle: u64) -> i32 {
    let meshes = match nav_meshes().lock() {
        Ok(m) => m,
        Err(_) => return -1,
    };
    match meshes.get(&handle) {
        Some(mesh) => mesh.polygons.len() as i32,
        None => -2,
    }
}

// ---------------------------------------------------------------------------
// Physics broadphase: BVH (AABB tree) with insert/remove, AABB queries and
// ray casts. Leaves hold a user payload (u64) and an AABB.
// NOTE: no rotation/rebalancing yet (TODO Phase 5): query cost degrades for
// highly dynamic scenes; fine for mostly-static geometry.
// ---------------------------------------------------------------------------

/// An axis-aligned bounding box (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Aabb {
    pub min_x: f32,
    pub min_y: f32,
    pub min_z: f32,
    pub max_x: f32,
    pub max_y: f32,
    pub max_z: f32,
}

/// A ray cast hit (POD). `t` is the distance along the ray; normal is the
/// face normal of the hit AABB.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct RayHit {
    pub payload: u64,
    pub t: f32,
    pub normal_x: f32,
    pub normal_y: f32,
    pub normal_z: f32,
}

/// Error codes for the broadphase layer.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum BvhError {
    Ok = 0,
    InvalidHandle = -1,
    NotFound = -2,
    OutOfMemory = -3,
    BufferTooSmall = -4,
}

#[derive(Debug, Clone, Copy)]
struct BvhNode {
    // Fat AABB covering the node's subtree (or the leaf's object).
    min: [f32; 3],
    max: [f32; 3],
    // Leaf data; None for internal nodes.
    payload: Option<u64>,
    left: u32,
    right: u32,
    parent: u32,
}

/// A BVH broadphase: flat node array, index 0 unused, root at `root`.
#[derive(Debug, Default)]
struct Bvh {
    nodes: Vec<BvhNode>,
    free: Vec<u32>,
    root: u32, // u32::MAX = empty
    leaf_count: usize,
}

const BVH_NONE: u32 = u32::MAX;

impl Bvh {
    fn new() -> Self {
        Bvh {
            nodes: Vec::new(),
            free: Vec::new(),
            root: BVH_NONE,
            leaf_count: 0,
        }
    }

    fn alloc_node(&mut self) -> u32 {
        if let Some(i) = self.free.pop() {
            i
        } else {
            self.nodes.push(BvhNode {
                min: [0.0; 3],
                max: [0.0; 3],
                payload: None,
                left: BVH_NONE,
                right: BVH_NONE,
                parent: BVH_NONE,
            });
            (self.nodes.len() - 1) as u32
        }
    }

    fn union(a: &BvhNode, b: &BvhNode) -> ([f32; 3], [f32; 3]) {
        let min = [
            a.min[0].min(b.min[0]),
            a.min[1].min(b.min[1]),
            a.min[2].min(b.min[2]),
        ];
        let max = [
            a.max[0].max(b.max[0]),
            a.max[1].max(b.max[1]),
            a.max[2].max(b.max[2]),
        ];
        (min, max)
    }

    fn area(min: &[f32; 3], max: &[f32; 3]) -> f32 {
        let dx = max[0] - min[0];
        let dy = max[1] - min[1];
        let dz = max[2] - min[2];
        dx * dy + dy * dz + dz * dx
    }

    /// Choose the child of `node` that best fits `aabb` (lowest area increase).
    fn best_child(&self, node: u32, min: &[f32; 3], max: &[f32; 3]) -> u32 {
        let n = &self.nodes[node as usize];
        let left = &self.nodes[n.left as usize];
        let right = &self.nodes[n.right as usize];
        let (lmin, lmax) = Self::union(
            left,
            &BvhNode {
                min: *min,
                max: *max,
                ..*left
            },
        );
        let (rmin, rmax) = Self::union(
            right,
            &BvhNode {
                min: *min,
                max: *max,
                ..*right
            },
        );
        let dl = Self::area(&lmin, &lmax) - Self::area(&left.min, &left.max);
        let dr = Self::area(&rmin, &rmax) - Self::area(&right.min, &right.max);
        if dl < dr {
            n.left
        } else {
            n.right
        }
    }

    /// Refit AABBs from `node` up to the root.
    fn refit(&mut self, mut node: u32) {
        while node != BVH_NONE {
            let n = &self.nodes[node as usize];
            if n.left != BVH_NONE && n.right != BVH_NONE {
                let (l, r) = (n.left, n.right);
                let (min, max) = Self::union(&self.nodes[l as usize], &self.nodes[r as usize]);
                let n = &mut self.nodes[node as usize];
                n.min = min;
                n.max = max;
            }
            node = self.nodes[node as usize].parent;
        }
    }

    fn insert(&mut self, aabb: &Aabb, payload: u64) -> u32 {
        let leaf = self.alloc_node();
        {
            let n = &mut self.nodes[leaf as usize];
            n.min = [aabb.min_x, aabb.min_y, aabb.min_z];
            n.max = [aabb.max_x, aabb.max_y, aabb.max_z];
            n.payload = Some(payload);
            n.left = BVH_NONE;
            n.right = BVH_NONE;
            n.parent = BVH_NONE;
        }
        self.leaf_count += 1;

        let root = self.root;
        if root == BVH_NONE {
            self.root = leaf;
            return leaf;
        }

        // Descend to a sibling leaf using the surface-area heuristic.
        let mut sibling = root;
        while self.nodes[sibling as usize].left != BVH_NONE {
            sibling = self.best_child(
                sibling,
                &self.nodes[leaf as usize].min,
                &self.nodes[leaf as usize].max,
            );
        }

        // Create a new internal parent for sibling + leaf.
        let parent = self.alloc_node();
        let old_parent = self.nodes[sibling as usize].parent;
        {
            let (sib, leaf_n) = (&self.nodes[sibling as usize], &self.nodes[leaf as usize]);
            let (min, max) = Self::union(sib, leaf_n);
            let p = &mut self.nodes[parent as usize];
            p.min = min;
            p.max = max;
            p.payload = None;
            p.left = sibling;
            p.right = leaf;
            p.parent = old_parent;
        }
        self.nodes[sibling as usize].parent = parent;
        self.nodes[leaf as usize].parent = parent;

        if old_parent == BVH_NONE {
            self.root = parent;
        } else {
            let op = self.nodes[old_parent as usize];
            if op.left == sibling {
                self.nodes[old_parent as usize].left = parent;
            } else {
                self.nodes[old_parent as usize].right = parent;
            }
        }
        self.refit(parent);
        leaf
    }

    fn remove(&mut self, leaf: u32) -> i32 {
        if leaf as usize >= self.nodes.len() {
            return BvhError::NotFound as i32;
        }
        if self.nodes[leaf as usize].payload.is_none() {
            return BvhError::NotFound as i32;
        }
        let parent = self.nodes[leaf as usize].parent;
        if parent == BVH_NONE {
            self.root = BVH_NONE;
        } else {
            // Replace parent with the leaf's sibling.
            let p = &self.nodes[parent as usize];
            let sibling = if p.left == leaf { p.right } else { p.left };
            let grand = p.parent;
            if grand == BVH_NONE {
                self.root = sibling;
            } else {
                let g = &mut self.nodes[grand as usize];
                if g.left == parent {
                    g.left = sibling;
                } else {
                    g.right = sibling;
                }
            }
            self.nodes[sibling as usize].parent = grand;
            if grand != BVH_NONE {
                self.refit(grand);
            }
            self.free.push(parent);
        }
        // Clear the leaf and recycle it.
        self.nodes[leaf as usize].payload = None;
        self.free.push(leaf);
        self.leaf_count -= 1;
        BvhError::Ok as i32
    }

    /// Query all payloads whose AABB intersects `aabb`.
    fn query(&self, aabb: &Aabb, out: &mut Vec<u64>) {
        let qmin = [aabb.min_x, aabb.min_y, aabb.min_z];
        let qmax = [aabb.max_x, aabb.max_y, aabb.max_z];
        if self.root == BVH_NONE {
            return;
        }
        let mut stack = vec![self.root];
        while let Some(node) = stack.pop() {
            let n = &self.nodes[node as usize];
            // Reject on any separating axis.
            if qmin[0] > n.max[0]
                || qmax[0] < n.min[0]
                || qmin[1] > n.max[1]
                || qmax[1] < n.min[1]
                || qmin[2] > n.max[2]
                || qmax[2] < n.min[2]
            {
                continue;
            }
            match n.payload {
                Some(p) => out.push(p),
                None => {
                    stack.push(n.left);
                    stack.push(n.right);
                }
            }
        }
    }

    /// Ray cast (slab method). Returns the closest hit payload.
    fn ray_cast(
        &self,
        origin: [f32; 3],
        dir: [f32; 3],
        max_dist: f32,
    ) -> Option<(u64, f32, [f32; 3])> {
        if self.root == BVH_NONE {
            return None;
        }
        let inv = [
            if dir[0] != 0.0 {
                1.0 / dir[0]
            } else {
                f32::INFINITY
            },
            if dir[1] != 0.0 {
                1.0 / dir[1]
            } else {
                f32::INFINITY
            },
            if dir[2] != 0.0 {
                1.0 / dir[2]
            } else {
                f32::INFINITY
            },
        ];
        let mut best: Option<(u64, f32, [f32; 3])> = None;
        let mut stack = vec![self.root];
        while let Some(node) = stack.pop() {
            let n = &self.nodes[node as usize];
            // Slab test against the node AABB.
            let mut t_enter = 0.0f32;
            let mut t_exit = max_dist;
            let mut axis_in = 0usize;
            let mut sign_in = 1.0f32;
            let mut ok = true;
            for a in 0..3 {
                let (lo, hi) = (n.min[a], n.max[a]);
                let inv_a = inv[a];
                let mut t1 = (lo - origin[a]) * inv_a;
                let mut t2 = (hi - origin[a]) * inv_a;
                let mut sign = -1.0;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                    sign = 1.0;
                }
                if t1 > t_enter {
                    t_enter = t1;
                    axis_in = a;
                    sign_in = sign;
                }
                t_exit = t_exit.min(t2);
                if t_enter > t_exit {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            match n.payload {
                Some(p) => {
                    if best.is_none_or(|(_, bt, _)| t_enter < bt) {
                        let mut normal = [0.0f32; 3];
                        normal[axis_in] = sign_in;
                        best = Some((p, t_enter, normal));
                    }
                }
                None => {
                    stack.push(n.left);
                    stack.push(n.right);
                }
            }
        }
        best
    }
}

type BvhMap = HashMap<u64, Bvh>;

static BVHES: OnceLock<Mutex<BvhMap>> = OnceLock::new();

fn bvhes() -> &'static Mutex<HashMap<u64, Bvh>> {
    BVHES.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_BVH_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_bvh_handle() -> u64 {
    NEXT_BVH_HANDLE.fetch_add(1, AtomicOrdering::Relaxed)
}

/// Create a BVH broadphase. Returns a handle or 0 on failure.
///
/// # Safety
/// Caller must eventually call `gfx_bvh_destroy`.
pub unsafe extern "C" fn gfx_bvh_create() -> u64 {
    let handle = next_bvh_handle();
    bvhes().lock().unwrap().insert(handle, Bvh::new());
    handle
}

/// Destroy a BVH broadphase.
///
/// # Safety
/// `handle` must have been returned by `gfx_bvh_create`.
pub unsafe extern "C" fn gfx_bvh_destroy(handle: u64) {
    bvhes().lock().unwrap().remove(&handle);
}

/// Insert an AABB with a user payload. Returns the proxy id (>= 0) or a
/// negative `BvhError`.
///
/// # Safety
/// `aabb` must be a valid readable pointer.
pub unsafe extern "C" fn gfx_bvh_insert(handle: u64, aabb: *const Aabb, payload: u64) -> i32 {
    if aabb.is_null() {
        return BvhError::OutOfMemory as i32;
    }
    let aabb = unsafe { *aabb };
    let mut bvhes = match bvhes().lock() {
        Ok(b) => b,
        Err(_) => return BvhError::InvalidHandle as i32,
    };
    match bvhes.get_mut(&handle) {
        Some(bvh) => bvh.insert(&aabb, payload) as i32,
        None => BvhError::InvalidHandle as i32,
    }
}

/// Remove a proxy id previously returned by `gfx_bvh_insert`.
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_bvh_remove(handle: u64, proxy_id: u32) -> i32 {
    let mut bvhes = match bvhes().lock() {
        Ok(b) => b,
        Err(_) => return BvhError::InvalidHandle as i32,
    };
    match bvhes.get_mut(&handle) {
        Some(bvh) => bvh.remove(proxy_id),
        None => BvhError::InvalidHandle as i32,
    }
}

/// Query all payloads whose AABB intersects `aabb`. Writes at most `max`
/// payloads to `out_payloads` and returns the count written.
///
/// # Safety
/// `aabb` must be a valid readable pointer; `out_payloads` must be valid for
/// `max` entries.
pub unsafe extern "C" fn gfx_bvh_query_aabb(
    handle: u64,
    aabb: *const Aabb,
    out_payloads: *mut u64,
    max: u32,
) -> i32 {
    if aabb.is_null() || out_payloads.is_null() {
        return BvhError::OutOfMemory as i32;
    }
    let aabb = unsafe { *aabb };
    let bvhes = match bvhes().lock() {
        Ok(b) => b,
        Err(_) => return BvhError::InvalidHandle as i32,
    };
    let bvh = match bvhes.get(&handle) {
        Some(b) => b,
        None => return BvhError::InvalidHandle as i32,
    };
    let mut hits = Vec::new();
    bvh.query(&aabb, &mut hits);
    let count = hits.len().min(max as usize);
    unsafe {
        std::ptr::copy_nonoverlapping(hits.as_ptr(), out_payloads, count);
    }
    count as i32
}

/// Ray cast against the BVH. Returns 1 and fills `out_hit` on hit, 0 on miss,
/// or a negative `BvhError`.
///
/// # Safety
/// `out_hit` must be a valid writable pointer.
pub unsafe extern "C" fn gfx_bvh_ray_cast(
    handle: u64,
    ox: f32,
    oy: f32,
    oz: f32,
    dx: f32,
    dy: f32,
    dz: f32,
    max_dist: f32,
    out_hit: *mut RayHit,
) -> i32 {
    if out_hit.is_null() {
        return BvhError::OutOfMemory as i32;
    }
    let bvhes = match bvhes().lock() {
        Ok(b) => b,
        Err(_) => return BvhError::InvalidHandle as i32,
    };
    let bvh = match bvhes.get(&handle) {
        Some(b) => b,
        None => return BvhError::InvalidHandle as i32,
    };
    match bvh.ray_cast([ox, oy, oz], [dx, dy, dz], max_dist) {
        Some((payload, t, normal)) => {
            unsafe {
                *out_hit = RayHit {
                    payload,
                    t,
                    normal_x: normal[0],
                    normal_y: normal[1],
                    normal_z: normal[2],
                };
            }
            1
        }
        None => 0,
    }
}

/// Number of leaves (inserted AABBs) in the BVH.
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_bvh_leaf_count(handle: u64) -> i32 {
    let bvhes = match bvhes().lock() {
        Ok(b) => b,
        Err(_) => return BvhError::InvalidHandle as i32,
    };
    match bvhes.get(&handle) {
        Some(bvh) => bvh.leaf_count as i32,
        None => BvhError::InvalidHandle as i32,
    }
}

// ---------------------------------------------------------------------------
// Mini rigid-body physics: sphere-sphere + sphere-vs-static-plane contacts,
// sequential impulse solver with restitution and friction. Phase 5.
// NOTE: boxes, rotation, joints and islands are not implemented yet
// (TODO Phase 5). Bodies with mass <= 0 are static.
// ---------------------------------------------------------------------------

/// Body shape kinds.
pub const SHAPE_SPHERE: u32 = 0;
pub const SHAPE_STATIC_PLANE: u32 = 1;

/// Body creation descriptor (POD). mass <= 0 means static.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct BodyDesc {
    pub shape: u32,
    pub px: f32,
    pub py: f32,
    pub pz: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    /// Sphere radius (SHAPE_SPHERE only).
    pub radius: f32,
    /// Plane offset: dot((0,1,0), p) = plane_d (SHAPE_STATIC_PLANE only).
    pub plane_d: f32,
    pub mass: f32,
    pub restitution: f32,
    pub friction: f32,
}

/// Body state after a step (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct BodyState {
    pub px: f32,
    pub py: f32,
    pub pz: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
}

/// Error codes for the physics world layer.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum PhysError {
    Ok = 0,
    InvalidHandle = -1,
    InvalidBody = -2,
    InvalidDesc = -3,
}

#[derive(Debug, Clone, Copy)]
struct PBody {
    shape: u32,
    pos: [f32; 3],
    vel: [f32; 3],
    radius: f32,
    plane_d: f32,
    inv_mass: f32,
    restitution: f32,
    friction: f32,
}

impl PBody {
    fn is_static(&self) -> bool {
        self.inv_mass == 0.0
    }
}

/// A rigid-body world: integration + collision + impulse solve.
#[derive(Debug, Clone)]
struct PWorld {
    bodies: Vec<PBody>,
    gravity: [f32; 3],
    steps: u64,
}

/// A contact between two bodies (a index < b index).
#[derive(Debug, Clone, Copy)]
struct Contact {
    a: usize,
    b: usize,
    /// Contact normal pointing from a to b.
    normal: [f32; 3],
    /// Penetration depth (positive).
    penetration: f32,
}

impl PWorld {
    fn new() -> Self {
        PWorld {
            bodies: Vec::new(),
            gravity: [0.0, -9.8, 0.0],
            steps: 0,
        }
    }

    fn add_body(&mut self, desc: &BodyDesc) -> i32 {
        match desc.shape {
            SHAPE_SPHERE if desc.radius > 0.0 => {}
            SHAPE_STATIC_PLANE => {}
            _ => return PhysError::InvalidDesc as i32,
        }
        let inv_mass = if desc.mass > 0.0 {
            1.0 / desc.mass
        } else {
            0.0
        };
        self.bodies.push(PBody {
            shape: desc.shape,
            pos: [desc.px, desc.py, desc.pz],
            vel: [desc.vx, desc.vy, desc.vz],
            radius: desc.radius,
            plane_d: desc.plane_d,
            inv_mass,
            restitution: desc.restitution.clamp(0.0, 1.0),
            friction: desc.friction.max(0.0),
        });
        (self.bodies.len() - 1) as i32
    }

    /// Broad + narrow phase: sphere-sphere and sphere-plane contacts.
    fn detect_contacts(&self) -> Vec<Contact> {
        let mut contacts = Vec::new();
        for i in 0..self.bodies.len() {
            let a = &self.bodies[i];
            if a.shape != SHAPE_SPHERE {
                continue;
            }
            // `j` is both the contact index and the body index; enumerate
            // satisfies clippy::needless_range_loop.
            for (offset, b) in self.bodies[i + 1..].iter().enumerate() {
                let j = i + 1 + offset;
                match b.shape {
                    SHAPE_SPHERE => {
                        let d = [
                            b.pos[0] - a.pos[0],
                            b.pos[1] - a.pos[1],
                            b.pos[2] - a.pos[2],
                        ];
                        let dist2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                        let rsum = a.radius + b.radius;
                        if dist2 < rsum * rsum && dist2 > 1e-12 {
                            let dist = dist2.sqrt();
                            contacts.push(Contact {
                                a: i,
                                b: j,
                                normal: [d[0] / dist, d[1] / dist, d[2] / dist],
                                penetration: rsum - dist,
                            });
                        } else if dist2 <= 1e-12 {
                            // Coincident centres: push apart along +y.
                            contacts.push(Contact {
                                a: i,
                                b: j,
                                normal: [0.0, 1.0, 0.0],
                                penetration: rsum,
                            });
                        }
                    }
                    SHAPE_STATIC_PLANE => {
                        // Plane: dot((0,1,0), p) = plane_d; sphere touches when
                        // (py - radius) < plane_d.
                        let pen = a.radius - (a.pos[1] - b.plane_d);
                        if pen > 0.0 {
                            contacts.push(Contact {
                                a: i,
                                b: j,
                                normal: [0.0, -1.0, 0.0], // from sphere towards plane (down)
                                penetration: pen,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        contacts
    }

    /// Step the world: integrate, collide, solve, correct.
    fn step(&mut self, dt: f32, iterations: u32) {
        if dt <= 0.0 {
            return;
        }
        // Integrate velocities (gravity) and positions.
        for b in self.bodies.iter_mut() {
            if b.is_static() || b.shape != SHAPE_SPHERE {
                continue;
            }
            b.vel[0] += self.gravity[0] * dt;
            b.vel[1] += self.gravity[1] * dt;
            b.vel[2] += self.gravity[2] * dt;
            b.pos[0] += b.vel[0] * dt;
            b.pos[1] += b.vel[1] * dt;
            b.pos[2] += b.vel[2] * dt;
        }

        let contacts = self.detect_contacts();

        // Sequential impulses over the contact list.
        for _ in 0..iterations.max(1) {
            for c in &contacts {
                let (a, b) = (&self.bodies[c.a], &self.bodies[c.b]);
                if a.is_static() && b.is_static() {
                    continue;
                }
                // Normal points from a to b; relative velocity of b w.r.t. a.
                let mut rv = [
                    b.vel[0] - a.vel[0],
                    b.vel[1] - a.vel[1],
                    b.vel[2] - a.vel[2],
                ];
                let vn = rv[0] * c.normal[0] + rv[1] * c.normal[1] + rv[2] * c.normal[2];
                if vn > 0.0 {
                    continue; // separating
                }
                let e = a.restitution.min(b.restitution);
                let inv_sum = a.inv_mass + b.inv_mass;
                if inv_sum == 0.0 {
                    continue;
                }
                let jn = -(1.0 + e) * vn / inv_sum;
                let impulse = [c.normal[0] * jn, c.normal[1] * jn, c.normal[2] * jn];
                let (left, right) = self.bodies.split_at_mut(c.b);
                let (a, b) = (&mut left[c.a], &mut right[0]);
                a.vel[0] -= impulse[0] * a.inv_mass;
                a.vel[1] -= impulse[1] * a.inv_mass;
                a.vel[2] -= impulse[2] * a.inv_mass;
                b.vel[0] += impulse[0] * b.inv_mass;
                b.vel[1] += impulse[1] * b.inv_mass;
                b.vel[2] += impulse[2] * b.inv_mass;

                // Friction: tangential impulse clamped by mu * |jn|.
                rv = [
                    b.vel[0] - a.vel[0],
                    b.vel[1] - a.vel[1],
                    b.vel[2] - a.vel[2],
                ];
                let vn2 = rv[0] * c.normal[0] + rv[1] * c.normal[1] + rv[2] * c.normal[2];
                let tangent = [
                    rv[0] - vn2 * c.normal[0],
                    rv[1] - vn2 * c.normal[1],
                    rv[2] - vn2 * c.normal[2],
                ];
                let tlen =
                    (tangent[0] * tangent[0] + tangent[1] * tangent[1] + tangent[2] * tangent[2])
                        .sqrt();
                if tlen > 1e-6 {
                    let mu = a.friction.max(b.friction);
                    let jt = (-tlen / inv_sum).max(-mu * jn);
                    let t = [tangent[0] / tlen, tangent[1] / tlen, tangent[2] / tlen];
                    let imp = [t[0] * jt, t[1] * jt, t[2] * jt];
                    a.vel[0] -= imp[0] * a.inv_mass;
                    a.vel[1] -= imp[1] * a.inv_mass;
                    a.vel[2] -= imp[2] * a.inv_mass;
                    b.vel[0] += imp[0] * b.inv_mass;
                    b.vel[1] += imp[1] * b.inv_mass;
                    b.vel[2] += imp[2] * b.inv_mass;
                }
            }
        }

        // Positional correction (direct projection, 80% per step).
        const CORRECTION: f32 = 0.8;
        const SLOP: f32 = 0.001;
        for c in &contacts {
            let inv_sum = self.bodies[c.a].inv_mass + self.bodies[c.b].inv_mass;
            if inv_sum == 0.0 {
                continue;
            }
            let mag = CORRECTION * (c.penetration - SLOP).max(0.0) / inv_sum;
            let corr = [c.normal[0] * mag, c.normal[1] * mag, c.normal[2] * mag];
            let (left, right) = self.bodies.split_at_mut(c.b);
            let (a, b) = (&mut left[c.a], &mut right[0]);
            a.pos[0] -= corr[0] * a.inv_mass;
            a.pos[1] -= corr[1] * a.inv_mass;
            a.pos[2] -= corr[2] * a.inv_mass;
            b.pos[0] += corr[0] * b.inv_mass;
            b.pos[1] += corr[1] * b.inv_mass;
            b.pos[2] += corr[2] * b.inv_mass;
        }

        self.steps += 1;
    }
}

type PWorldMap = HashMap<u64, PWorld>;

static PWORLDS: OnceLock<Mutex<PWorldMap>> = OnceLock::new();

fn pworlds() -> &'static Mutex<HashMap<u64, PWorld>> {
    PWORLDS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_PWORLD_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_pworld_handle() -> u64 {
    NEXT_PWORLD_HANDLE.fetch_add(1, AtomicOrdering::Relaxed)
}

/// Create a physics world. Returns a handle or 0 on failure.
///
/// # Safety
/// Caller must eventually call `gfx_pworld_destroy`.
pub unsafe extern "C" fn gfx_pworld_create() -> u64 {
    let handle = next_pworld_handle();
    pworlds().lock().unwrap().insert(handle, PWorld::new());
    handle
}

/// Destroy a physics world.
///
/// # Safety
/// `handle` must have been returned by `gfx_pworld_create`.
pub unsafe extern "C" fn gfx_pworld_destroy(handle: u64) {
    pworlds().lock().unwrap().remove(&handle);
}

/// Set world gravity (default (0, -9.8, 0)).
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_pworld_set_gravity(handle: u64, x: f32, y: f32, z: f32) -> i32 {
    let mut worlds = match pworlds().lock() {
        Ok(w) => w,
        Err(_) => return PhysError::InvalidHandle as i32,
    };
    match worlds.get_mut(&handle) {
        Some(w) => {
            w.gravity = [x, y, z];
            PhysError::Ok as i32
        }
        None => PhysError::InvalidHandle as i32,
    }
}

/// Add a body to the world. Returns the body index (>= 0) or a negative
/// `PhysError`.
///
/// # Safety
/// `desc` must be a valid readable pointer.
pub unsafe extern "C" fn gfx_pworld_add_body(handle: u64, desc: *const BodyDesc) -> i32 {
    if desc.is_null() {
        return PhysError::InvalidDesc as i32;
    }
    let desc = unsafe { *desc };
    let mut worlds = match pworlds().lock() {
        Ok(w) => w,
        Err(_) => return PhysError::InvalidHandle as i32,
    };
    match worlds.get_mut(&handle) {
        Some(w) => w.add_body(&desc),
        None => PhysError::InvalidHandle as i32,
    }
}

/// Step the world: integrate gravity, detect contacts, solve impulses.
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_pworld_step(handle: u64, dt: f32, iterations: u32) -> i32 {
    if !dt.is_finite() {
        return PhysError::InvalidHandle as i32;
    }
    let mut worlds = match pworlds().lock() {
        Ok(w) => w,
        Err(_) => return PhysError::InvalidHandle as i32,
    };
    match worlds.get_mut(&handle) {
        Some(w) => {
            w.step(dt, iterations);
            PhysError::Ok as i32
        }
        None => PhysError::InvalidHandle as i32,
    }
}

/// Read a body's state (position + velocity).
///
/// # Safety
/// `handle` must be valid; `out` must be a valid writable pointer.
pub unsafe extern "C" fn gfx_pworld_get_body(
    handle: u64,
    body_id: i32,
    out: *mut BodyState,
) -> i32 {
    if out.is_null() || body_id < 0 {
        return PhysError::InvalidBody as i32;
    }
    let worlds = match pworlds().lock() {
        Ok(w) => w,
        Err(_) => return PhysError::InvalidHandle as i32,
    };
    let world = match worlds.get(&handle) {
        Some(w) => w,
        None => return PhysError::InvalidHandle as i32,
    };
    match world.bodies.get(body_id as usize) {
        Some(b) => {
            unsafe {
                *out = BodyState {
                    px: b.pos[0],
                    py: b.pos[1],
                    pz: b.pos[2],
                    vx: b.vel[0],
                    vy: b.vel[1],
                    vz: b.vel[2],
                };
            }
            PhysError::Ok as i32
        }
        None => PhysError::InvalidBody as i32,
    }
}

/// Number of bodies in the world.
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_pworld_body_count(handle: u64) -> i32 {
    let worlds = match pworlds().lock() {
        Ok(w) => w,
        Err(_) => return PhysError::InvalidHandle as i32,
    };
    match worlds.get(&handle) {
        Some(w) => w.bodies.len() as i32,
        None => PhysError::InvalidHandle as i32,
    }
}

// ---------------------------------------------------------------------------
// Navmesh crowd avoidance: sampling-based velocity-space avoidance (2D).
// Each agent scores a fan of candidate velocities against time-sampled VO
// checks of its neighbours and picks the least-penalised one. Velocities are
// updated synchronously from a snapshot. Position integration is the
// caller's job (the navmesh pathfinder steers the preferred velocity).
// NOTE: static line-segment obstacles are not handled yet (TODO Phase 5);
// agent-agent avoidance only.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct AvoidAgent {
    pos: [f32; 2],
    vel: [f32; 2],
    pref: [f32; 2],
    radius: f32,
    max_speed: f32,
}

#[derive(Debug, Default)]
struct NavAvoid {
    agents: Vec<AvoidAgent>,
}

/// Candidate turn angles (radians) relative to the preferred velocity,
/// ordered by increasing |angle| so ties keep the straightest path.
const AVOID_FAN: [f32; 16] = [
    0.0,
    20f32.to_radians(),
    -20f32.to_radians(),
    40f32.to_radians(),
    -40f32.to_radians(),
    60f32.to_radians(),
    -60f32.to_radians(),
    90f32.to_radians(),
    -90f32.to_radians(),
    120f32.to_radians(),
    -120f32.to_radians(),
    150f32.to_radians(),
    -150f32.to_radians(),
    180f32.to_radians(),
    // Duplicated straight angle so the fan has an even count; harmless.
    0.0,
    180f32.to_radians(),
];

/// Fractions of the horizon at which a collision is sampled.
const AVOID_TIME_SAMPLES: [f32; 3] = [0.25, 0.5, 1.0];

impl NavAvoid {
    /// Total penalty for a candidate velocity of agent `i` against the
    /// snapshot. Lower is better; 0 means fully admissible.
    fn penalty(
        &self,
        snapshot: &[AvoidAgent],
        i: usize,
        cand: [f32; 2],
        horizon: f32,
        deviation: f32,
    ) -> f32 {
        let me = &snapshot[i];
        let mut p = 0.0f32;
        for (j, other) in snapshot.iter().enumerate() {
            if j == i {
                continue;
            }
            let rsum = me.radius + other.radius;
            let d = [other.pos[0] - me.pos[0], other.pos[1] - me.pos[1]];
            let dist = (d[0] * d[0] + d[1] * d[1]).sqrt();
            // Upper bound on closing speed: both agents at max speed.
            if dist > rsum + (me.max_speed + other.max_speed) * horizon {
                continue; // cannot reach within horizon: ignore
            }
            if dist < rsum {
                p += 1e6; // already overlapping: discourage every candidate
                continue;
            }
            // Predict with the neighbour's *preferred* velocity: `vel` is the
            // output of this pass (both start at zero, and RVO predicts on
            // intended motion).
            let rel = [cand[0] - other.pref[0], cand[1] - other.pref[1]];
            for &frac in AVOID_TIME_SAMPLES.iter() {
                let t = horizon * frac;
                // Future separation = d + (v_j - v_i) * t = d - rel * t.
                let fut = [d[0] - rel[0] * t, d[1] - rel[1] * t];
                if fut[0] * fut[0] + fut[1] * fut[1] < rsum * rsum {
                    // Earlier collisions weigh more.
                    p += 1.0 + (1.0 - frac);
                }
            }
        }
        p + deviation
    }

    /// Compute new velocities for all agents (synchronous snapshot update).
    fn compute(&mut self, horizon: f32) {
        if self.agents.is_empty() || horizon <= 0.0 {
            return;
        }
        let snapshot: Vec<AvoidAgent> = self.agents.clone();
        let mut new_vels: Vec<[f32; 2]> = Vec::with_capacity(self.agents.len());

        for i in 0..snapshot.len() {
            let me = &snapshot[i];
            let pref_speed = (me.pref[0] * me.pref[0] + me.pref[1] * me.pref[1]).sqrt();
            let speed = pref_speed.min(me.max_speed);

            let mut best_vel = [0.0f32; 2];
            let mut best_p = f32::INFINITY;
            if pref_speed > 1e-6 {
                let dir = [me.pref[0] / pref_speed, me.pref[1] / pref_speed];
                for (k, &angle) in AVOID_FAN.iter().enumerate() {
                    let (s, c) = angle.sin_cos();
                    let cand = [
                        (dir[0] * c - dir[1] * s) * speed,
                        (dir[0] * s + dir[1] * c) * speed,
                    ];
                    // Deviation grows with |angle|; k/2 approximates the rank.
                    let deviation = (k as f32 / 2.0).floor() * 0.001;
                    let p = self.penalty(&snapshot, i, cand, horizon, deviation);
                    if p < best_p {
                        best_p = p;
                        best_vel = cand;
                    }
                }
            }
            new_vels.push(best_vel);
        }

        for (agent, v) in self.agents.iter_mut().zip(new_vels) {
            agent.vel = v;
        }
    }
}

type NavAvoidMap = HashMap<u64, NavAvoid>;

static NAV_AVOIDS: OnceLock<Mutex<NavAvoidMap>> = OnceLock::new();

fn nav_avoids() -> &'static Mutex<HashMap<u64, NavAvoid>> {
    NAV_AVOIDS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_AVOID_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_avoid_handle() -> u64 {
    NEXT_AVOID_HANDLE.fetch_add(1, AtomicOrdering::Relaxed)
}

/// Create a crowd-avoidance manager. Returns a handle or 0 on failure.
///
/// # Safety
/// Caller must eventually call `gfx_nav_avoid_destroy`.
pub unsafe extern "C" fn gfx_nav_avoid_create() -> u64 {
    let handle = next_avoid_handle();
    nav_avoids()
        .lock()
        .unwrap()
        .insert(handle, NavAvoid::default());
    handle
}

/// Destroy a crowd-avoidance manager.
///
/// # Safety
/// `handle` must have been returned by `gfx_nav_avoid_create`.
pub unsafe extern "C" fn gfx_nav_avoid_destroy(handle: u64) {
    nav_avoids().lock().unwrap().remove(&handle);
}

/// Add an agent at (x, y) with collision radius and speed cap. Returns the
/// agent id (>= 0) or a negative `PhysError`.
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_nav_avoid_add_agent(
    handle: u64,
    x: f32,
    y: f32,
    radius: f32,
    max_speed: f32,
) -> i32 {
    if !radius.is_finite() || radius <= 0.0 || !max_speed.is_finite() || max_speed < 0.0 {
        return PhysError::InvalidDesc as i32;
    }
    let mut avoids = match nav_avoids().lock() {
        Ok(a) => a,
        Err(_) => return PhysError::InvalidHandle as i32,
    };
    match avoids.get_mut(&handle) {
        Some(a) => {
            a.agents.push(AvoidAgent {
                pos: [x, y],
                vel: [0.0, 0.0],
                pref: [0.0, 0.0],
                radius,
                max_speed,
            });
            (a.agents.len() - 1) as i32
        }
        None => PhysError::InvalidHandle as i32,
    }
}

/// Set an agent's preferred velocity (from the navmesh path steering).
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_nav_avoid_set_pref(
    handle: u64,
    agent_id: i32,
    vx: f32,
    vy: f32,
) -> i32 {
    let mut avoids = match nav_avoids().lock() {
        Ok(a) => a,
        Err(_) => return PhysError::InvalidHandle as i32,
    };
    match avoids.get_mut(&handle) {
        Some(a) => match a.agents.get_mut(agent_id as usize) {
            Some(agent) => {
                agent.pref = [vx, vy];
                PhysError::Ok as i32
            }
            None => PhysError::InvalidBody as i32,
        },
        None => PhysError::InvalidHandle as i32,
    }
}

/// Set an agent's position (after the caller integrates movement).
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_nav_avoid_set_pos(handle: u64, agent_id: i32, x: f32, y: f32) -> i32 {
    let mut avoids = match nav_avoids().lock() {
        Ok(a) => a,
        Err(_) => return PhysError::InvalidHandle as i32,
    };
    match avoids.get_mut(&handle) {
        Some(a) => match a.agents.get_mut(agent_id as usize) {
            Some(agent) => {
                agent.pos = [x, y];
                PhysError::Ok as i32
            }
            None => PhysError::InvalidBody as i32,
        },
        None => PhysError::InvalidHandle as i32,
    }
}

/// Compute avoidance velocities for all agents against a `horizon` (seconds).
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_nav_avoid_compute(handle: u64, horizon: f32) -> i32 {
    if !horizon.is_finite() {
        return PhysError::InvalidHandle as i32;
    }
    let mut avoids = match nav_avoids().lock() {
        Ok(a) => a,
        Err(_) => return PhysError::InvalidHandle as i32,
    };
    match avoids.get_mut(&handle) {
        Some(a) => {
            a.compute(horizon);
            PhysError::Ok as i32
        }
        None => PhysError::InvalidHandle as i32,
    }
}

/// Read an agent's avoidance velocity.
///
/// # Safety
/// `out_vx` and `out_vy` must be valid writable pointers.
pub unsafe extern "C" fn gfx_nav_avoid_get_velocity(
    handle: u64,
    agent_id: i32,
    out_vx: *mut f32,
    out_vy: *mut f32,
) -> i32 {
    if out_vx.is_null() || out_vy.is_null() {
        return PhysError::InvalidBody as i32;
    }
    let avoids = match nav_avoids().lock() {
        Ok(a) => a,
        Err(_) => return PhysError::InvalidHandle as i32,
    };
    match avoids.get(&handle) {
        Some(a) => match a.agents.get(agent_id as usize) {
            Some(agent) => {
                unsafe {
                    *out_vx = agent.vel[0];
                    *out_vy = agent.vel[1];
                }
                PhysError::Ok as i32
            }
            None => PhysError::InvalidBody as i32,
        },
        None => PhysError::InvalidHandle as i32,
    }
}

/// Number of agents in the manager.
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_nav_avoid_agent_count(handle: u64) -> i32 {
    let avoids = match nav_avoids().lock() {
        Ok(a) => a,
        Err(_) => return PhysError::InvalidHandle as i32,
    };
    match avoids.get(&handle) {
        Some(a) => a.agents.len() as i32,
        None => PhysError::InvalidHandle as i32,
    }
}

#[cfg(test)]
mod nav_tests {
    use super::*;

    #[test]
    fn navmesh_create_destroy() {
        let h = unsafe { gfx_navmesh_create() };
        assert_ne!(h, 0);
        unsafe {
            gfx_navmesh_destroy(h);
        }
    }

    #[test]
    fn navmesh_add_vertex_polygon() {
        let h = unsafe { gfx_navmesh_create() };
        assert_ne!(h, 0);

        unsafe {
            assert_eq!(gfx_navmesh_add_vertex(h, 0.0, 0.0, 0.0), 0);
            assert_eq!(gfx_navmesh_add_vertex(h, 10.0, 0.0, 0.0), 1);
            assert_eq!(gfx_navmesh_add_vertex(h, 10.0, 10.0, 0.0), 2);
            assert_eq!(gfx_navmesh_add_vertex(h, 0.0, 10.0, 0.0), 3);
        }

        let indices: [u32; 4] = [0, 1, 2, 3];
        unsafe {
            assert_eq!(gfx_navmesh_add_polygon(h, indices.as_ptr(), 4), 0);
        }

        unsafe { gfx_navmesh_destroy(h) };
    }

    #[test]
    fn navmesh_path_same_polygon() {
        let h = unsafe { gfx_navmesh_create() };
        let indices: [u32; 4] = [0, 1, 2, 3];
        unsafe {
            gfx_navmesh_add_vertex(h, 0.0, 0.0, 0.0);
            gfx_navmesh_add_vertex(h, 10.0, 0.0, 0.0);
            gfx_navmesh_add_vertex(h, 10.0, 10.0, 0.0);
            gfx_navmesh_add_vertex(h, 0.0, 10.0, 0.0);
            gfx_navmesh_add_polygon(h, indices.as_ptr(), 4);
        }

        let mut wp = [NavPathPoint {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }; 4];
        let count = unsafe { gfx_navmesh_find_path(h, 0, 0, wp.as_mut_ptr(), wp.len() as i32) };
        assert_eq!(count, 1);
        unsafe { gfx_navmesh_destroy(h) };
    }

    #[test]
    fn navmesh_clear() {
        let h = unsafe { gfx_navmesh_create() };
        let indices: [u32; 4] = [0, 1, 2, 3];
        unsafe {
            gfx_navmesh_add_vertex(h, 0.0, 0.0, 0.0);
            gfx_navmesh_add_vertex(h, 10.0, 0.0, 0.0);
            gfx_navmesh_add_vertex(h, 10.0, 10.0, 0.0);
            gfx_navmesh_add_vertex(h, 0.0, 10.0, 0.0);
            gfx_navmesh_add_polygon(h, indices.as_ptr(), 4);
            assert_eq!(gfx_navmesh_clear(h), 0);
        }
        unsafe { gfx_navmesh_destroy(h) };
    }

    #[test]
    fn navmesh_invalid_handle() {
        assert_eq!(unsafe { gfx_navmesh_add_vertex(99999, 0.0, 0.0, 0.0) }, -2);
        assert_eq!(unsafe { gfx_navmesh_clear(99999) }, -2);
        assert_eq!(unsafe { gfx_navmesh_polygon_count(99999) }, -2);
    }

    #[test]
    fn navmesh_path_not_found() {
        let h = unsafe { gfx_navmesh_create() };
        let indices: [u32; 4] = [0, 1, 2, 3];
        unsafe {
            gfx_navmesh_add_vertex(h, 0.0, 0.0, 0.0);
            gfx_navmesh_add_vertex(h, 10.0, 0.0, 0.0);
            gfx_navmesh_add_vertex(h, 10.0, 10.0, 0.0);
            gfx_navmesh_add_vertex(h, 0.0, 10.0, 0.0);
            gfx_navmesh_add_polygon(h, indices.as_ptr(), 4);
        }

        let mut wp = [NavPathPoint {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }; 4];
        let count = unsafe { gfx_navmesh_find_path(h, 0, 99, wp.as_mut_ptr(), wp.len() as i32) };
        assert_eq!(count, 0);
        unsafe { gfx_navmesh_destroy(h) };
    }

    #[test]
    fn navmesh_buffer_too_small() {
        let h = unsafe { gfx_navmesh_create() };
        let indices: [u32; 4] = [0, 1, 2, 3];
        unsafe {
            gfx_navmesh_add_vertex(h, 0.0, 0.0, 0.0);
            gfx_navmesh_add_vertex(h, 10.0, 0.0, 0.0);
            gfx_navmesh_add_vertex(h, 10.0, 10.0, 0.0);
            gfx_navmesh_add_vertex(h, 0.0, 10.0, 0.0);
            gfx_navmesh_add_polygon(h, indices.as_ptr(), 4);
        }

        let mut wp = [NavPathPoint {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }; 1];
        let count = unsafe { gfx_navmesh_find_path(h, 0, 0, wp.as_mut_ptr(), wp.len() as i32) };
        assert_eq!(count, 1);
        unsafe { gfx_navmesh_destroy(h) };
    }

    #[test]
    fn navmesh_two_polygons_path() {
        let h = unsafe { gfx_navmesh_create() };
        unsafe {
            // Two adjacent squares
            gfx_navmesh_add_vertex(h, 0.0, 0.0, 0.0); // 0
            gfx_navmesh_add_vertex(h, 10.0, 0.0, 0.0); // 1
            gfx_navmesh_add_vertex(h, 10.0, 10.0, 0.0); // 2
            gfx_navmesh_add_vertex(h, 0.0, 10.0, 0.0); // 3
            gfx_navmesh_add_vertex(h, 20.0, 0.0, 0.0); // 4
            gfx_navmesh_add_vertex(h, 20.0, 10.0, 0.0); // 5

            let idx1: [u32; 4] = [0, 1, 2, 3];
            gfx_navmesh_add_polygon(h, idx1.as_ptr(), 4); // polygon 0

            let idx2: [u32; 4] = [1, 4, 5, 2];
            gfx_navmesh_add_polygon(h, idx2.as_ptr(), 4); // polygon 1

            // Add adjacency: shared edge is vertices 1,2
            gfx_navmesh_add_adjacency(h, 0, 1, 1, 2);
        }

        let mut wp = [NavPathPoint {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }; 10];
        let count = unsafe { gfx_navmesh_find_path(h, 0, 1, wp.as_mut_ptr(), wp.len() as i32) };
        assert!(count >= 2, "expected at least 2 waypoints, got {}", count);
        unsafe { gfx_navmesh_destroy(h) };
    }

    #[test]
    fn bvh_insert_query_remove() {
        let h = unsafe { gfx_bvh_create() };
        assert_ne!(h, 0);
        assert_eq!(unsafe { gfx_bvh_leaf_count(h) }, 0);

        let aabbs = [
            Aabb {
                min_x: 0.0,
                min_y: 0.0,
                min_z: 0.0,
                max_x: 1.0,
                max_y: 1.0,
                max_z: 1.0,
            },
            Aabb {
                min_x: 5.0,
                min_y: 5.0,
                min_z: 5.0,
                max_x: 6.0,
                max_y: 6.0,
                max_z: 6.0,
            },
            Aabb {
                min_x: -3.0,
                min_y: -3.0,
                min_z: -3.0,
                max_x: -2.0,
                max_y: -2.0,
                max_z: -2.0,
            },
        ];
        let mut proxies = [0u32; 3];
        for (i, a) in aabbs.iter().enumerate() {
            let p = unsafe { gfx_bvh_insert(h, a, 100 + i as u64) };
            assert!(p >= 0, "insert failed: {p}");
            proxies[i] = p as u32;
        }
        assert_eq!(unsafe { gfx_bvh_leaf_count(h) }, 3);

        // Query overlapping the first AABB only.
        let q = Aabb {
            min_x: 0.5,
            min_y: 0.5,
            min_z: 0.5,
            max_x: 2.0,
            max_y: 2.0,
            max_z: 2.0,
        };
        let mut out = [0u64; 8];
        let n = unsafe { gfx_bvh_query_aabb(h, &q, out.as_mut_ptr(), out.len() as u32) };
        assert_eq!(n, 1);
        assert_eq!(out[0], 100);

        // Query overlapping everything.
        let q_all = Aabb {
            min_x: -4.0,
            min_y: -4.0,
            min_z: -4.0,
            max_x: 7.0,
            max_y: 7.0,
            max_z: 7.0,
        };
        let n = unsafe { gfx_bvh_query_aabb(h, &q_all, out.as_mut_ptr(), out.len() as u32) };
        assert_eq!(n, 3);

        // Remove the middle proxy; query must shrink.
        assert_eq!(
            unsafe { gfx_bvh_remove(h, proxies[1]) },
            BvhError::Ok as i32
        );
        assert_eq!(
            unsafe { gfx_bvh_remove(h, proxies[1]) },
            BvhError::NotFound as i32
        );
        assert_eq!(unsafe { gfx_bvh_leaf_count(h) }, 2);
        let n = unsafe { gfx_bvh_query_aabb(h, &q_all, out.as_mut_ptr(), out.len() as u32) };
        assert_eq!(n, 2);

        // Remove everything; tree must be empty.
        assert_eq!(
            unsafe { gfx_bvh_remove(h, proxies[0]) },
            BvhError::Ok as i32
        );
        assert_eq!(
            unsafe { gfx_bvh_remove(h, proxies[2]) },
            BvhError::Ok as i32
        );
        assert_eq!(unsafe { gfx_bvh_leaf_count(h) }, 0);
        let n = unsafe { gfx_bvh_query_aabb(h, &q_all, out.as_mut_ptr(), out.len() as u32) };
        assert_eq!(n, 0);

        // Re-insert after emptying (root recycle path).
        let p = unsafe { gfx_bvh_insert(h, &aabbs[0], 42) };
        assert!(p >= 0);
        let n = unsafe { gfx_bvh_query_aabb(h, &q, out.as_mut_ptr(), out.len() as u32) };
        assert_eq!(n, 1);
        assert_eq!(out[0], 42);

        unsafe { gfx_bvh_destroy(h) };
        assert_eq!(
            unsafe { gfx_bvh_leaf_count(h) },
            BvhError::InvalidHandle as i32
        );
    }

    #[test]
    fn bvh_ray_cast() {
        let h = unsafe { gfx_bvh_create() };
        assert_ne!(h, 0);

        // A wall at x = 10 spanning y/z [-1, 1].
        let wall = Aabb {
            min_x: 10.0,
            min_y: -1.0,
            min_z: -1.0,
            max_x: 11.0,
            max_y: 1.0,
            max_z: 1.0,
        };
        let proxy = unsafe { gfx_bvh_insert(h, &wall, 7) };
        assert!(proxy >= 0);

        // Ray from origin along +x hits the near face at t = 10.
        let mut hit = RayHit {
            payload: 0,
            t: 0.0,
            normal_x: 0.0,
            normal_y: 0.0,
            normal_z: 0.0,
        };
        let r = unsafe { gfx_bvh_ray_cast(h, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 100.0, &mut hit) };
        assert_eq!(r, 1);
        assert_eq!(hit.payload, 7);
        assert!((hit.t - 10.0).abs() < 1e-4, "t = {}", hit.t);
        assert!((hit.normal_x + 1.0).abs() < 1e-6);

        // Ray pointing away misses.
        let r = unsafe { gfx_bvh_ray_cast(h, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 100.0, &mut hit) };
        assert_eq!(r, 0);

        // Ray with max_dist shorter than the wall misses.
        let r = unsafe { gfx_bvh_ray_cast(h, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 5.0, &mut hit) };
        assert_eq!(r, 0);

        // Missed box above the ray.
        let roof = Aabb {
            min_x: 4.0,
            min_y: 3.0,
            min_z: -1.0,
            max_x: 6.0,
            max_y: 4.0,
            max_z: 1.0,
        };
        unsafe { gfx_bvh_insert(h, &roof, 8) };
        let r = unsafe { gfx_bvh_ray_cast(h, 5.0, 0.0, 0.0, 0.0, 1.0, 0.0, 100.0, &mut hit) };
        assert_eq!(r, 1);
        assert_eq!(hit.payload, 8);
        assert!((hit.t - 3.0).abs() < 1e-4);

        unsafe { gfx_bvh_destroy(h) };
    }

    #[test]
    fn bvh_invalid_handle() {
        let q = Aabb {
            min_x: 0.0,
            min_y: 0.0,
            min_z: 0.0,
            max_x: 1.0,
            max_y: 1.0,
            max_z: 1.0,
        };
        let mut out = [0u64; 4];
        assert_eq!(
            unsafe { gfx_bvh_query_aabb(9999, &q, out.as_mut_ptr(), 4) },
            BvhError::InvalidHandle as i32
        );
        assert_eq!(
            unsafe { gfx_bvh_remove(9999, 0) },
            BvhError::InvalidHandle as i32
        );
        assert_eq!(
            unsafe { gfx_bvh_insert(9999, &q, 1) },
            BvhError::InvalidHandle as i32
        );
        let mut hit = RayHit {
            payload: 0,
            t: 0.0,
            normal_x: 0.0,
            normal_y: 0.0,
            normal_z: 0.0,
        };
        assert_eq!(
            unsafe { gfx_bvh_ray_cast(9999, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 10.0, &mut hit) },
            BvhError::InvalidHandle as i32
        );
    }

    #[test]
    fn pworld_gravity_integration() {
        let h = unsafe { gfx_pworld_create() };
        assert_ne!(h, 0);

        let desc = BodyDesc {
            shape: SHAPE_SPHERE,
            px: 0.0,
            py: 10.0,
            pz: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            radius: 0.5,
            plane_d: 0.0,
            mass: 1.0,
            restitution: 0.0,
            friction: 0.0,
        };
        let id = unsafe { gfx_pworld_add_body(h, &desc) };
        assert_eq!(id, 0);
        assert_eq!(unsafe { gfx_pworld_body_count(h) }, 1);

        // One step of dt = 0.1: v = -0.98, py = 10 - 0.098.
        unsafe { gfx_pworld_step(h, 0.1, 4) };
        let mut s = BodyState {
            px: 0.0,
            py: 0.0,
            pz: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
        };
        assert_eq!(
            unsafe { gfx_pworld_get_body(h, id, &mut s) },
            PhysError::Ok as i32
        );
        assert!((s.vy - (-0.98)).abs() < 1e-4, "vy = {}", s.vy);
        assert!((s.py - (10.0 - 0.098)).abs() < 1e-4, "py = {}", s.py);

        unsafe { gfx_pworld_destroy(h) };
    }

    #[test]
    fn pworld_sphere_sphere_head_on() {
        let h = unsafe { gfx_pworld_create() };
        assert_ne!(h, 0);

        // Equal masses, e = 1: head-on collision swaps velocities.
        // After dt = 1.0 integration the centres are 0.8 apart (radii sum
        // 1.0), so the spheres overlap and must exchange velocities.
        let left = BodyDesc {
            shape: SHAPE_SPHERE,
            px: -1.4,
            py: 0.0,
            pz: 0.0,
            vx: 1.0,
            vy: 0.0,
            vz: 0.0,
            radius: 0.5,
            plane_d: 0.0,
            mass: 1.0,
            restitution: 1.0,
            friction: 0.0,
        };
        let right = BodyDesc {
            shape: SHAPE_SPHERE,
            px: 1.4,
            py: 0.0,
            pz: 0.0,
            vx: -1.0,
            vy: 0.0,
            vz: 0.0,
            radius: 0.5,
            plane_d: 0.0,
            mass: 1.0,
            restitution: 1.0,
            friction: 0.0,
        };
        let a = unsafe { gfx_pworld_add_body(h, &left) };
        let b = unsafe { gfx_pworld_add_body(h, &right) };
        assert!(a >= 0 && b >= 0);

        // Zero gravity for a clean momentum test.
        unsafe { gfx_pworld_set_gravity(h, 0.0, 0.0, 0.0) };
        // dt = 1.0 puts the spheres exactly touching (centres 1.0 apart,
        // radii 0.5 each): the solver must reverse both velocities.
        unsafe { gfx_pworld_step(h, 1.0, 8) };

        let mut sa = BodyState {
            px: 0.0,
            py: 0.0,
            pz: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
        };
        let mut sb = sa;
        assert_eq!(
            unsafe { gfx_pworld_get_body(h, a, &mut sa) },
            PhysError::Ok as i32
        );
        assert_eq!(
            unsafe { gfx_pworld_get_body(h, b, &mut sb) },
            PhysError::Ok as i32
        );
        // Velocities swapped (plus small separation from position correction).
        assert!(sa.vx < 0.0, "a.vx = {}", sa.vx);
        assert!(sb.vx > 0.0, "b.vx = {}", sb.vx);
        // Momentum conserved.
        let total = sa.vx + sb.vx;
        assert!(total.abs() < 1e-4, "momentum drift: {total}");

        unsafe { gfx_pworld_destroy(h) };
    }

    #[test]
    fn pworld_sphere_rests_on_plane() {
        let h = unsafe { gfx_pworld_create() };
        assert_ne!(h, 0);

        let ball = BodyDesc {
            shape: SHAPE_SPHERE,
            px: 0.0,
            py: 3.0,
            pz: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            radius: 0.5,
            plane_d: 0.0,
            mass: 1.0,
            restitution: 0.0,
            friction: 0.5,
        };
        let ground = BodyDesc {
            shape: SHAPE_STATIC_PLANE,
            px: 0.0,
            py: 0.0,
            pz: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            radius: 0.0,
            plane_d: 0.0,
            mass: 0.0, // static
            restitution: 0.0,
            friction: 0.5,
        };
        let id = unsafe { gfx_pworld_add_body(h, &ball) };
        assert_eq!(unsafe { gfx_pworld_add_body(h, &ground) }, 1);

        // Run long enough to settle.
        for _ in 0..300 {
            unsafe { gfx_pworld_step(h, 1.0 / 60.0, 8) };
        }
        let mut s = BodyState {
            px: 0.0,
            py: 0.0,
            pz: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
        };
        assert_eq!(
            unsafe { gfx_pworld_get_body(h, id, &mut s) },
            PhysError::Ok as i32
        );
        // Resting on the plane at y = radius (within slop + correction slack).
        assert!(
            (s.py - 0.5).abs() < 0.02,
            "sphere should rest at y ~= 0.5, got {}",
            s.py
        );
        assert!(
            s.vy.abs() < 0.05,
            "resting velocity should be ~0, got {}",
            s.vy
        );

        unsafe { gfx_pworld_destroy(h) };
    }

    #[test]
    fn pworld_restitution_bounce() {
        let h = unsafe { gfx_pworld_create() };
        assert_ne!(h, 0);

        let ball = BodyDesc {
            shape: SHAPE_SPHERE,
            px: 0.0,
            py: 2.0,
            pz: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            radius: 0.5,
            plane_d: 0.0,
            mass: 1.0,
            restitution: 1.0,
            friction: 0.0,
        };
        let ground = BodyDesc {
            shape: SHAPE_STATIC_PLANE,
            px: 0.0,
            py: 0.0,
            pz: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            radius: 0.0,
            plane_d: 0.0,
            mass: 0.0,
            restitution: 1.0,
            friction: 0.0,
        };
        let id = unsafe { gfx_pworld_add_body(h, &ball) };
        unsafe { gfx_pworld_add_body(h, &ground) };

        // Step until the first contact resolves; the ball must then move up.
        let mut bounced_up = false;
        let mut s = BodyState {
            px: 0.0,
            py: 0.0,
            pz: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
        };
        for _ in 0..120 {
            unsafe { gfx_pworld_step(h, 1.0 / 60.0, 8) };
            unsafe { gfx_pworld_get_body(h, id, &mut s) };
            if s.vy > 0.5 {
                bounced_up = true;
                break;
            }
        }
        assert!(bounced_up, "e=1 ball must bounce off the plane");

        unsafe { gfx_pworld_destroy(h) };
    }

    #[test]
    fn pworld_invalid_inputs() {
        let h = unsafe { gfx_pworld_create() };
        assert_ne!(h, 0);

        // Bad shape rejected.
        let bad = BodyDesc {
            shape: 99,
            px: 0.0,
            py: 0.0,
            pz: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            radius: 1.0,
            plane_d: 0.0,
            mass: 1.0,
            restitution: 0.0,
            friction: 0.0,
        };
        assert_eq!(
            unsafe { gfx_pworld_add_body(h, &bad) },
            PhysError::InvalidDesc as i32
        );

        // Sphere needs a positive radius.
        let no_radius = BodyDesc {
            radius: 0.0,
            shape: SHAPE_SPHERE,
            ..bad
        };
        assert_eq!(
            unsafe { gfx_pworld_add_body(h, &no_radius) },
            PhysError::InvalidDesc as i32
        );

        // Null descriptor rejected.
        assert_eq!(
            unsafe { gfx_pworld_add_body(h, std::ptr::null()) },
            PhysError::InvalidDesc as i32
        );

        // Out-of-range body id.
        let mut s = BodyState {
            px: 0.0,
            py: 0.0,
            pz: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
        };
        assert_eq!(
            unsafe { gfx_pworld_get_body(h, 42, &mut s) },
            PhysError::InvalidBody as i32
        );

        // Invalid world handle.
        assert_eq!(
            unsafe { gfx_pworld_body_count(9999) },
            PhysError::InvalidHandle as i32
        );
        assert_eq!(
            unsafe { gfx_pworld_step(9999, 0.1, 1) },
            PhysError::InvalidHandle as i32
        );

        unsafe { gfx_pworld_destroy(h) };
    }

    #[test]
    fn avoid_single_agent_keeps_velocity() {
        let h = unsafe { gfx_nav_avoid_create() };
        assert_ne!(h, 0);

        let id = unsafe { gfx_nav_avoid_add_agent(h, 0.0, 0.0, 0.5, 2.0) };
        assert_eq!(id, 0);
        assert_eq!(unsafe { gfx_nav_avoid_agent_count(h) }, 1);

        assert_eq!(
            unsafe { gfx_nav_avoid_set_pref(h, id, 1.0, 0.0) },
            PhysError::Ok as i32
        );
        assert_eq!(
            unsafe { gfx_nav_avoid_compute(h, 2.0) },
            PhysError::Ok as i32
        );
        let mut vx = 0.0f32;
        let mut vy = 0.0f32;
        assert_eq!(
            unsafe { gfx_nav_avoid_get_velocity(h, id, &mut vx, &mut vy) },
            PhysError::Ok as i32
        );
        assert!((vx - 1.0).abs() < 1e-5, "vx = {vx}");
        assert!(vy.abs() < 1e-5, "vy = {vy}");

        unsafe { gfx_nav_avoid_destroy(h) };
    }

    #[test]
    fn avoid_head_on_never_collides() {
        let h = unsafe { gfx_nav_avoid_create() };
        assert_ne!(h, 0);

        // Two agents walking straight at each other must turn away.
        let a = unsafe { gfx_nav_avoid_add_agent(h, 0.0, 0.0, 0.5, 1.0) };
        let b = unsafe { gfx_nav_avoid_add_agent(h, 4.0, 0.0, 0.5, 1.0) };
        assert!(a >= 0 && b >= 0);
        unsafe { gfx_nav_avoid_set_pref(h, a, 1.0, 0.0) };
        unsafe { gfx_nav_avoid_set_pref(h, b, -1.0, 0.0) };
        unsafe { gfx_nav_avoid_compute(h, 2.0) };

        let (mut avx, mut avy) = (0.0f32, 0.0f32);
        let (mut bvx, mut bvy) = (0.0f32, 0.0f32);
        unsafe { gfx_nav_avoid_get_velocity(h, a, &mut avx, &mut avy) };
        unsafe { gfx_nav_avoid_get_velocity(h, b, &mut bvx, &mut bvy) };
        assert!(
            avy.abs() > 1e-3 || bvy.abs() > 1e-3 || avx.abs() < 0.9 || bvx.abs() < 0.9,
            "at least one agent must deviate: a=({avx},{avy}) b=({bvx},{bvy})"
        );

        // Simulate 240 steps; the agents must never overlap.
        let dt = 1.0 / 60.0;
        let (mut ax, mut ay) = (0.0f32, 0.0f32);
        let (mut bx, mut by) = (4.0f32, 0.0f32);
        for _ in 0..240 {
            unsafe { gfx_nav_avoid_set_pos(h, a, ax, ay) };
            unsafe { gfx_nav_avoid_set_pos(h, b, bx, by) };
            unsafe { gfx_nav_avoid_set_pref(h, a, 1.0, 0.0) };
            unsafe { gfx_nav_avoid_set_pref(h, b, -1.0, 0.0) };
            unsafe { gfx_nav_avoid_compute(h, 2.0) };
            unsafe { gfx_nav_avoid_get_velocity(h, a, &mut avx, &mut avy) };
            unsafe { gfx_nav_avoid_get_velocity(h, b, &mut bvx, &mut bvy) };
            ax += avx * dt;
            ay += avy * dt;
            bx += bvx * dt;
            by += bvy * dt;
            let dx = bx - ax;
            let dy = by - ay;
            let dist = (dx * dx + dy * dy).sqrt();
            assert!(
                dist >= 0.99,
                "agents overlapped: dist = {dist} at a=({ax},{ay}) b=({bx},{by})"
            );
        }

        unsafe { gfx_nav_avoid_destroy(h) };
    }

    #[test]
    fn avoid_speed_clamped() {
        let h = unsafe { gfx_nav_avoid_create() };
        assert_ne!(h, 0);
        let id = unsafe { gfx_nav_avoid_add_agent(h, 0.0, 0.0, 0.5, 1.0) };
        unsafe { gfx_nav_avoid_set_pref(h, id, 10.0, 0.0) };
        unsafe { gfx_nav_avoid_compute(h, 2.0) };
        let mut vx = 0.0f32;
        let mut vy = 0.0f32;
        unsafe { gfx_nav_avoid_get_velocity(h, id, &mut vx, &mut vy) };
        let speed = (vx * vx + vy * vy).sqrt();
        assert!(speed <= 1.0 + 1e-5, "speed = {speed}");

        unsafe { gfx_nav_avoid_destroy(h) };
    }

    #[test]
    fn avoid_standing_agent_stays() {
        let h = unsafe { gfx_nav_avoid_create() };
        assert_ne!(h, 0);
        // A stationary agent must not start moving on its own, even with a
        // walker nearby.
        let stand = unsafe { gfx_nav_avoid_add_agent(h, 0.0, 0.0, 0.5, 1.0) };
        let walker = unsafe { gfx_nav_avoid_add_agent(h, 3.0, 0.0, 0.5, 1.0) };
        unsafe { gfx_nav_avoid_set_pref(h, walker, -1.0, 0.0) };
        unsafe { gfx_nav_avoid_compute(h, 2.0) };
        let (mut vx, mut vy) = (0.0f32, 0.0f32);
        unsafe { gfx_nav_avoid_get_velocity(h, stand, &mut vx, &mut vy) };
        assert!(
            vx.abs() < 1e-6 && vy.abs() < 1e-6,
            "standing agent moved: ({vx},{vy})"
        );

        unsafe { gfx_nav_avoid_destroy(h) };
    }

    #[test]
    fn avoid_invalid_inputs() {
        let h = unsafe { gfx_nav_avoid_create() };
        assert_ne!(h, 0);

        // Bad radius / speed rejected.
        assert_eq!(
            unsafe { gfx_nav_avoid_add_agent(h, 0.0, 0.0, 0.0, 1.0) },
            PhysError::InvalidDesc as i32
        );
        assert_eq!(
            unsafe { gfx_nav_avoid_add_agent(h, 0.0, 0.0, f32::NAN, 1.0) },
            PhysError::InvalidDesc as i32
        );

        // Bad agent id.
        let mut vx = 0.0f32;
        let mut vy = 0.0f32;
        assert_eq!(
            unsafe { gfx_nav_avoid_get_velocity(h, 42, &mut vx, &mut vy) },
            PhysError::InvalidBody as i32
        );
        assert_eq!(
            unsafe { gfx_nav_avoid_set_pref(h, 42, 1.0, 0.0) },
            PhysError::InvalidBody as i32
        );

        // Bad handle.
        assert_eq!(
            unsafe { gfx_nav_avoid_agent_count(9999) },
            PhysError::InvalidHandle as i32
        );
        assert_eq!(
            unsafe { gfx_nav_avoid_compute(9999, 2.0) },
            PhysError::InvalidHandle as i32
        );

        unsafe { gfx_nav_avoid_destroy(h) };
        assert_eq!(
            unsafe { gfx_nav_avoid_agent_count(h) },
            PhysError::InvalidHandle as i32
        );
    }
}
