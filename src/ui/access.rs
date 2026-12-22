//! Lets screen readers (and Windows' own automation tools) see and press what's drawn in the window. Costs nothing
//! until one of them asks.

use super::view::{Role as Kind, Spot};
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use accesskit_windows::{Adapter, QueuedEvents, HWND, LPARAM, LRESULT, WPARAM};
use std::hash::{DefaultHasher, Hash, Hasher};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Sent to the window when a screen reader presses something. wParam is the [`id`] of the spot.
pub const MSG_PRESS: u32 = WM_APP + 30;
const ROOT: NodeId = NodeId(1);

pub struct Access(Adapter);

/// The same thing keeps the same number from one paint to the next.
pub fn id(s: &Spot) -> u64 {
    let mut h = DefaultHasher::new();
    format!("{:?}", s.act).hash(&mut h);
    (h.finish() >> 1).max(2)
}

struct Press(usize);
impl ActionHandler for Press {
    fn do_action(&mut self, r: ActionRequest) {
        if r.action == Action::Click {
            unsafe { PostMessageW(self.0 as _, MSG_PRESS, r.target_node.0 as usize, 0) };
        }
    }
}

struct First(Vec<Spot>, f32);
impl ActivationHandler for First {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        Some(tree(&self.0, self.1))
    }
}

fn tree(spots: &[Spot], scale: f32) -> TreeUpdate {
    let mut nodes = vec![];
    for s in spots.iter().filter(|s| !s.name.is_empty()) {
        let key = NodeId(id(s));
        if nodes.iter().any(|(k, _)| *k == key) {
            continue;
        }
        let mut n = Node::new(match s.role {
            Kind::Button => Role::Button,
            Kind::Tab => Role::Tab,
            Kind::Switch => Role::Switch,
            Kind::Radio => Role::RadioButton,
        });
        n.set_label(s.name.clone());
        let px = |v: f32| (v * scale) as f64;
        n.set_bounds(Rect { x0: px(s.at.x), y0: px(s.at.y), x1: px(s.at.right()), y1: px(s.at.bottom()) });
        n.add_action(Action::Click);
        match s.role {
            Kind::Switch | Kind::Radio => n.set_toggled(if s.on { Toggled::True } else { Toggled::False }),
            Kind::Tab => n.set_selected(s.on),
            Kind::Button => {}
        }
        nodes.push((key, n));
    }
    let mut root = Node::new(Role::Window);
    root.set_children(nodes.iter().map(|(k, _)| *k).collect::<Vec<_>>());
    root.set_label("PureFrame");
    nodes.push((ROOT, root));
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus: ROOT }
}

impl Access {
    pub fn new(hwnd: usize) -> Access {
        Access(Adapter::new(HWND(hwnd as _), false, Press(hwnd)))
    }

    pub fn update(&mut self, spots: &[Spot], focus: Option<&Spot>, scale: f32) -> Option<QueuedEvents> {
        self.0.update_if_active(|| {
            let mut t = tree(spots, scale);
            if let Some(f) = focus.filter(|f| !f.name.is_empty()) {
                t.focus = NodeId(id(f));
            }
            t
        })
    }

    pub fn focused(&mut self, yes: bool) -> Option<QueuedEvents> {
        self.0.update_window_focus_state(yes)
    }

    /// Answers Windows' "what's in this window?".
    pub fn answer(&mut self, w: usize, l: isize, spots: &[Spot], scale: f32) -> Option<impl FnOnce() -> isize + use<>> {
        let r = self.0.handle_wm_getobject(WPARAM(w), LPARAM(l), &mut First(spots.to_vec(), scale))?;
        // Turning it into an answer calls back into the window, so that has to wait until the app is free again.
        Some(move || {
            let r: LRESULT = r.into();
            r.0
        })
    }
}
