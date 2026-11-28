//! Shared handle and POD types, plus scene-tree hot paths (batch 2D transform
//! propagation). Keep this crate dependency-free.

/// Opaque resource id. Mirrors Godot's RID (u64).
#[repr(transparent)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Rid(pub u64);

impl Rid {
    pub const INVALID: Rid = Rid(0);
    pub fn is_valid(self) -> bool {
        self.0 != 0
    }
}

// ---------------------------------------------------------------------------
// Scene2D: flat node array with parent/child links and batched transform
// propagation. Mirrors Godot's Node2D notify_transform hot path: callers set
// local transforms per frame and call one propagate() instead of walking the
// tree through script/Variant code.
// ---------------------------------------------------------------------------

/// 2D transform (POD), matching Godot's Transform2D column layout:
/// x-axis (a, b), y-axis (c, d), origin (tx, ty).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Xform2D {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Xform2D {
    pub const IDENTITY: Xform2D = Xform2D {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    /// Compose `parent * local`, matching Godot's `Transform2D::operator*`
    /// (godot/core/math/transform_2d.cpp).
    pub fn mul(&self, local: &Xform2D) -> Xform2D {
        Xform2D {
            a: self.a * local.a + self.c * local.b,
            b: self.b * local.a + self.d * local.b,
            c: self.a * local.c + self.c * local.d,
            d: self.b * local.c + self.d * local.d,
            tx: self.a * local.tx + self.c * local.ty + self.tx,
            ty: self.b * local.tx + self.d * local.ty + self.ty,
        }
    }
}

/// Sentinel for "no node" in parent/child links.
pub const SCENE2D_NONE: u32 = u32::MAX;

#[derive(Debug, Clone, Copy)]
struct Scene2DNode {
    parent: u32,
    first_child: u32,
    next_sibling: u32,
    local: Xform2D,
    global: Xform2D,
    dirty: bool,
    /// Last propagate() stamp that touched this node.
    visit: u64,
}

impl Scene2DNode {
    fn new() -> Self {
        Scene2DNode {
            parent: SCENE2D_NONE,
            first_child: SCENE2D_NONE,
            next_sibling: SCENE2D_NONE,
            local: Xform2D::IDENTITY,
            global: Xform2D::IDENTITY,
            dirty: false,
            visit: 0,
        }
    }
}

#[derive(Debug, Default)]
struct Scene2D {
    nodes: Vec<Scene2DNode>,
    free: Vec<u32>,
    dirty_nodes: Vec<u32>,
    stamp: u64,
}

impl Scene2D {
    fn node_alive(&self, id: u32) -> bool {
        (id as usize) < self.nodes.len() && !self.free.contains(&id)
    }

    fn add_node(&mut self, parent: i32) -> i32 {
        let parent_idx = if parent < 0 {
            SCENE2D_NONE
        } else {
            parent as u32
        };
        if parent_idx != SCENE2D_NONE && !self.node_alive(parent_idx) {
            return -1;
        }

        let id = match self.free.pop() {
            Some(i) => {
                self.nodes[i as usize] = Scene2DNode::new();
                i
            }
            None => {
                self.nodes.push(Scene2DNode::new());
                (self.nodes.len() - 1) as u32
            }
        };

        if parent_idx != SCENE2D_NONE {
            let sibling = self.nodes[parent_idx as usize].first_child;
            self.nodes[id as usize].next_sibling = sibling;
            self.nodes[parent_idx as usize].first_child = id;
            self.nodes[id as usize].parent = parent_idx;
        }
        id as i32
    }

    /// Remove a node and its whole subtree (matching Godot's `free()`).
    fn remove_node(&mut self, id: u32) -> bool {
        if !self.node_alive(id) {
            return false;
        }
        // Detach from the parent's child list.
        let parent = self.nodes[id as usize].parent;
        if parent != SCENE2D_NONE {
            let mut cur = self.nodes[parent as usize].first_child;
            let mut prev = SCENE2D_NONE;
            while cur != SCENE2D_NONE {
                if cur == id {
                    let next = self.nodes[id as usize].next_sibling;
                    if prev == SCENE2D_NONE {
                        self.nodes[parent as usize].first_child = next;
                    } else {
                        self.nodes[prev as usize].next_sibling = next;
                    }
                    break;
                }
                prev = cur;
                cur = self.nodes[cur as usize].next_sibling;
            }
        }
        // Free the subtree iteratively.
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let mut c = self.nodes[n as usize].first_child;
            while c != SCENE2D_NONE {
                stack.push(c);
                c = self.nodes[c as usize].next_sibling;
            }
            self.nodes[n as usize] = Scene2DNode::new();
            self.free.push(n);
        }
        true
    }

    fn set_local(&mut self, id: u32, xf: &Xform2D) -> bool {
        if !self.node_alive(id) {
            return false;
        }
        let node = &mut self.nodes[id as usize];
        node.local = *xf;
        if !node.dirty {
            node.dirty = true;
            self.dirty_nodes.push(id);
        }
        true
    }

    /// Recompute globals for every dirty subtree. Returns the number of nodes
    /// updated. A dirty parent covers its dirty descendants in one walk.
    fn propagate(&mut self) -> u32 {
        if self.dirty_nodes.is_empty() {
            return 0;
        }
        let dirty = std::mem::take(&mut self.dirty_nodes);
        self.stamp += 1;
        let stamp = self.stamp;
        let mut updated = 0u32;

        for d in dirty {
            if !self.node_alive(d) {
                continue;
            }
            // Find the topmost dirty, unvisited ancestor: walking its subtree
            // covers this node too.
            let mut top = d;
            let mut cur = self.nodes[d as usize].parent;
            while cur != SCENE2D_NONE && self.nodes[cur as usize].visit != stamp {
                if self.nodes[cur as usize].dirty {
                    top = cur;
                }
                cur = self.nodes[cur as usize].parent;
            }

            let mut stack = vec![top];
            while let Some(n) = stack.pop() {
                if self.nodes[n as usize].visit == stamp {
                    continue;
                }
                self.nodes[n as usize].visit = stamp;
                let (parent, local) = {
                    let node = &self.nodes[n as usize];
                    (node.parent, node.local)
                };
                let global = match parent {
                    SCENE2D_NONE => local,
                    p => self.nodes[p as usize].global.mul(&local),
                };
                let node = &mut self.nodes[n as usize];
                node.global = global;
                node.dirty = false;
                updated += 1;
                let mut c = node.first_child;
                while c != SCENE2D_NONE {
                    stack.push(c);
                    c = self.nodes[c as usize].next_sibling;
                }
            }
        }
        updated
    }
}

// ---------------------------------------------------------------------------
// FFI: Scene2D hot path. Only gdx_ffi exports the C ABI; these are plain
// internal functions wrapped there.
// ---------------------------------------------------------------------------

type Scene2DMap = std::collections::HashMap<u64, Scene2D>;

static SCENES: std::sync::OnceLock<std::sync::Mutex<Scene2DMap>> = std::sync::OnceLock::new();

fn scenes() -> &'static std::sync::Mutex<std::collections::HashMap<u64, Scene2D>> {
    SCENES.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

static NEXT_SCENE_HANDLE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_scene_handle() -> u64 {
    NEXT_SCENE_HANDLE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Error codes for the scene layer.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum SceneError {
    Ok = 0,
    InvalidHandle = -1,
    InvalidNode = -2,
}

/// Create a Scene2D graph. Returns a handle or 0 on failure.
///
/// # Safety
/// Caller must eventually call `gfx_scene2d_destroy`.
pub unsafe extern "C" fn gfx_scene2d_create() -> u64 {
    let handle = next_scene_handle();
    scenes().lock().unwrap().insert(handle, Scene2D::default());
    handle
}

/// Destroy a Scene2D graph.
///
/// # Safety
/// `handle` must have been returned by `gfx_scene2d_create`.
pub unsafe extern "C" fn gfx_scene2d_destroy(handle: u64) {
    scenes().lock().unwrap().remove(&handle);
}

/// Add a node under `parent` (-1 for the scene root). Returns the node id
/// (>= 0) or a negative `SceneError`.
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_scene2d_add_node(handle: u64, parent: i32) -> i32 {
    let mut scenes = match scenes().lock() {
        Ok(s) => s,
        Err(_) => return SceneError::InvalidHandle as i32,
    };
    match scenes.get_mut(&handle) {
        Some(s) => s.add_node(parent),
        None => SceneError::InvalidHandle as i32,
    }
}

/// Remove a node and its descendants. Returns 0 on success.
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_scene2d_remove_node(handle: u64, node: i32) -> i32 {
    if node < 0 {
        return SceneError::InvalidNode as i32;
    }
    let mut scenes = match scenes().lock() {
        Ok(s) => s,
        Err(_) => return SceneError::InvalidHandle as i32,
    };
    match scenes.get_mut(&handle) {
        Some(s) => {
            if s.remove_node(node as u32) {
                SceneError::Ok as i32
            } else {
                SceneError::InvalidNode as i32
            }
        }
        None => SceneError::InvalidHandle as i32,
    }
}

/// Set a node's local transform and mark it dirty for the next propagate.
///
/// # Safety
/// `xf` must be a valid readable pointer.
pub unsafe extern "C" fn gfx_scene2d_set_local(handle: u64, node: i32, xf: *const Xform2D) -> i32 {
    if xf.is_null() || node < 0 {
        return SceneError::InvalidNode as i32;
    }
    let xf = unsafe { *xf };
    let mut scenes = match scenes().lock() {
        Ok(s) => s,
        Err(_) => return SceneError::InvalidHandle as i32,
    };
    match scenes.get_mut(&handle) {
        Some(s) => {
            if s.set_local(node as u32, &xf) {
                SceneError::Ok as i32
            } else {
                SceneError::InvalidNode as i32
            }
        }
        None => SceneError::InvalidHandle as i32,
    }
}

/// Read a node's global (world) transform.
///
/// # Safety
/// `out` must be a valid writable pointer.
pub unsafe extern "C" fn gfx_scene2d_get_global(handle: u64, node: i32, out: *mut Xform2D) -> i32 {
    if out.is_null() || node < 0 {
        return SceneError::InvalidNode as i32;
    }
    let scenes = match scenes().lock() {
        Ok(s) => s,
        Err(_) => return SceneError::InvalidHandle as i32,
    };
    let scene = match scenes.get(&handle) {
        Some(s) => s,
        None => return SceneError::InvalidHandle as i32,
    };
    match scene.nodes.get(node as usize) {
        Some(n) if scene.node_alive(node as u32) => {
            unsafe { *out = n.global };
            SceneError::Ok as i32
        }
        _ => SceneError::InvalidNode as i32,
    }
}

/// Propagate all dirty local transforms to globals. Returns the number of
/// nodes updated (0 when nothing was dirty).
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_scene2d_propagate(handle: u64) -> i32 {
    let mut scenes = match scenes().lock() {
        Ok(s) => s,
        Err(_) => return SceneError::InvalidHandle as i32,
    };
    match scenes.get_mut(&handle) {
        Some(s) => s.propagate() as i32,
        None => SceneError::InvalidHandle as i32,
    }
}

/// Number of live nodes in the scene.
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_scene2d_node_count(handle: u64) -> i32 {
    let scenes = match scenes().lock() {
        Ok(s) => s,
        Err(_) => return SceneError::InvalidHandle as i32,
    };
    match scenes.get(&handle) {
        Some(s) => (s.nodes.len() - s.free.len()) as i32,
        None => SceneError::InvalidHandle as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rid_validity() {
        assert!(!Rid::INVALID.is_valid());
        assert!(Rid(7).is_valid());
    }

    fn xf(a: f32, b: f32, c: f32, d: f32, tx: f32, ty: f32) -> Xform2D {
        Xform2D { a, b, c, d, tx, ty }
    }

    #[test]
    fn xform_mul_matches_godot() {
        // Rotation 90 deg CCW: x-axis (0,1), y-axis (-1,0).
        let rot90 = xf(0.0, 1.0, -1.0, 0.0, 10.0, 0.0);
        let t = xf(1.0, 0.0, 0.0, 1.0, 1.0, 0.0); // translate (1, 0)
        let g = rot90.mul(&t);
        // Godot: rot90.xform(Vector2(1, 0)) = (0, 1) + origin (10, 0).
        assert!((g.tx - 10.0).abs() < 1e-6, "tx = {}", g.tx);
        assert!((g.ty - 1.0).abs() < 1e-6, "ty = {}", g.ty);
        assert!((g.a - 0.0).abs() < 1e-6 && (g.b - 1.0).abs() < 1e-6);
    }

    #[test]
    fn scene2d_global_composition() {
        let h = unsafe { gfx_scene2d_create() };
        assert_ne!(h, 0);

        let parent = unsafe { gfx_scene2d_add_node(h, -1) };
        let child = unsafe { gfx_scene2d_add_node(h, parent) };
        let grandchild = unsafe { gfx_scene2d_add_node(h, child) };
        assert!(parent >= 0 && child >= 0 && grandchild >= 0);

        // parent: translate (10, 5); child: translate (1, 2); grandchild: identity.
        unsafe { gfx_scene2d_set_local(h, parent, &xf(1.0, 0.0, 0.0, 1.0, 10.0, 5.0)) };
        unsafe { gfx_scene2d_set_local(h, child, &xf(1.0, 0.0, 0.0, 1.0, 1.0, 2.0)) };

        let updated = unsafe { gfx_scene2d_propagate(h) };
        // The walk from the dirty parent covers the whole subtree:
        // parent + child + grandchild (whose global depends on the parent).
        assert_eq!(updated, 3, "dirty parent covers its subtree, got {updated}");

        let mut g = Xform2D::IDENTITY;
        assert_eq!(
            unsafe { gfx_scene2d_get_global(h, child, &mut g) },
            SceneError::Ok as i32
        );
        assert!((g.tx - 11.0).abs() < 1e-6 && (g.ty - 7.0).abs() < 1e-6);

        // A second parent change must again cover the whole subtree.
        unsafe { gfx_scene2d_set_local(h, parent, &xf(1.0, 0.0, 0.0, 1.0, 20.0, 5.0)) };
        let updated = unsafe { gfx_scene2d_propagate(h) };
        assert!(
            updated >= 3,
            "subtree walk must cover grandchild, got {updated}"
        );
        unsafe { gfx_scene2d_get_global(h, grandchild, &mut g) };
        assert!((g.tx - 21.0).abs() < 1e-6 && (g.ty - 7.0).abs() < 1e-6);

        // Nothing dirty now.
        assert_eq!(unsafe { gfx_scene2d_propagate(h) }, 0);

        unsafe { gfx_scene2d_destroy(h) };
    }

    #[test]
    fn scene2d_dirty_parent_and_child_single_walk() {
        let h = unsafe { gfx_scene2d_create() };
        assert_ne!(h, 0);
        let parent = unsafe { gfx_scene2d_add_node(h, -1) };
        let child = unsafe { gfx_scene2d_add_node(h, parent) };

        unsafe { gfx_scene2d_set_local(h, parent, &xf(2.0, 0.0, 0.0, 2.0, 0.0, 0.0)) };
        unsafe { gfx_scene2d_set_local(h, child, &xf(1.0, 0.0, 0.0, 1.0, 3.0, 0.0)) };
        let updated = unsafe { gfx_scene2d_propagate(h) };
        assert_eq!(updated, 2);

        let mut g = Xform2D::IDENTITY;
        unsafe { gfx_scene2d_get_global(h, child, &mut g) };
        // parent scale 2 * child translate 3 = 6.
        assert!((g.tx - 6.0).abs() < 1e-6, "tx = {}", g.tx);

        unsafe { gfx_scene2d_destroy(h) };
    }

    #[test]
    fn scene2d_remove_subtree() {
        let h = unsafe { gfx_scene2d_create() };
        assert_ne!(h, 0);
        let parent = unsafe { gfx_scene2d_add_node(h, -1) };
        let child = unsafe { gfx_scene2d_add_node(h, parent) };
        let _grand = unsafe { gfx_scene2d_add_node(h, child) };
        assert_eq!(unsafe { gfx_scene2d_node_count(h) }, 3);

        assert_eq!(
            unsafe { gfx_scene2d_remove_node(h, child) },
            SceneError::Ok as i32
        );
        assert_eq!(unsafe { gfx_scene2d_node_count(h) }, 1);

        let mut g = Xform2D::IDENTITY;
        assert_eq!(
            unsafe { gfx_scene2d_get_global(h, child, &mut g) },
            SceneError::InvalidNode as i32
        );
        assert_eq!(
            unsafe { gfx_scene2d_get_global(h, parent, &mut g) },
            SceneError::Ok as i32
        );

        // Slot reuse: add after remove reuses the freed id.
        let reused = unsafe { gfx_scene2d_add_node(h, parent) };
        assert!(reused >= 0);
        unsafe { gfx_scene2d_destroy(h) };
    }

    #[test]
    fn scene2d_invalid_inputs() {
        let h = unsafe { gfx_scene2d_create() };
        assert_ne!(h, 0);

        // Parent must exist.
        assert_eq!(unsafe { gfx_scene2d_add_node(h, 42) }, -1);

        let mut g = Xform2D::IDENTITY;
        assert_eq!(
            unsafe { gfx_scene2d_get_global(h, 42, &mut g) },
            SceneError::InvalidNode as i32
        );
        assert_eq!(
            unsafe { gfx_scene2d_set_local(h, 42, &g) },
            SceneError::InvalidNode as i32
        );
        assert_eq!(
            unsafe { gfx_scene2d_remove_node(h, 42) },
            SceneError::InvalidNode as i32
        );

        // Bad handle.
        assert_eq!(
            unsafe { gfx_scene2d_add_node(9999, -1) },
            SceneError::InvalidHandle as i32
        );
        assert_eq!(
            unsafe { gfx_scene2d_propagate(9999) },
            SceneError::InvalidHandle as i32
        );

        unsafe { gfx_scene2d_destroy(h) };
    }
}
