use egui::{RichText, Ui};
use egui_dock::{DockArea, DockState, Node, NodeIndex, SplitNode, TabViewer, Tree};
use td_render::Renderer;

use crate::CliArgs;
use crate::camera::ViewKind;
use crate::commands::{self, Action, ModelImport};
use crate::dialogs::{CommandPalette, KeymapWindow, LinkDialog, ShapeDialog, TerrainDialog};
use crate::help::{self, Topic};
use crate::i18n::{Msg, en, msg, msg_n, tr, tr_n, trf};
use crate::icons;
use crate::mcp::tools::{Deferred, HeldDrag, InputScript};
use crate::mcp::{McpHost, ToolExecutor, switch, token, transport};
use crate::mesh_tool::MeshOp;
use crate::panels::{self, PanelState};
use crate::scene::SceneCache;
use crate::state::{EditorState, Prefs, SelectMode, Shade};
use crate::tools::{self, ToolKind};
use crate::toolset::ToolSet;
use crate::viewport::{ViewCtx, Viewport};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Tab {
    View(usize),
    Outliner,
    Inspector,
    Materials,
    Models,
    Entities,
    History,
    Issues,
    Logic,
    Uv,
    Reference,
    Scatter,
    Prefabs,
}

/// A dockable side panel, used to map panels to tabs and to show a hover tooltip on each tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    Outliner,
    Inspector,
    Materials,
    Entities,
    History,
    Issues,
    Logic,
    Uv,
    Reference,
    Scatter,
    Prefabs,
}

impl Panel {
    pub const ALL: [Panel; 11] = [
        Panel::Outliner,
        Panel::Inspector,
        Panel::Materials,
        Panel::Entities,
        Panel::History,
        Panel::Issues,
        Panel::Logic,
        Panel::Uv,
        Panel::Reference,
        Panel::Scatter,
        Panel::Prefabs,
    ];

    /// The tab tooltip: [`Panel::help`] with the key that renames, which the keymap can change.
    pub fn tooltip(self, ctx: &egui::Context, prefs: &Prefs) -> String {
        match commands::shortcut_text(ctx, prefs, &Action::Rename).filter(|_| self == Panel::Outliner) {
            Some(keys) => trf!("{help} {keys} renames the selected object.", help = tr(self.help()), keys),
            None => tr(self.help()).into(),
        }
    }

    /// One short sentence on what the panel is for.
    pub fn help(self) -> &'static str {
        match self {
            Panel::Outliner => en!("Every layer, group, brush, mesh and entity in the map as a tree."),
            Panel::Inspector => en!("Edits what is selected, or the map's own settings when nothing is."),
            Panel::Materials => en!("The textures and materials of the Godot project, click one to apply it to the selection."),
            Panel::Entities => en!("Entity classes from the game config, drag one into a view or double click to place it."),
            Panel::History => en!("Every edit in order, click an older entry to undo back to it."),
            Panel::Issues => en!("Problems found in the map, click one to select the object."),
            Panel::Logic => en!("The map's entity I/O as a graph, drag from an output pin to an input pin to connect."),
            Panel::Uv => en!("Edits the UVs of selected mesh faces directly."),
            Panel::Scatter => en!("The active scatter set as model cards, with the surfaces it paints onto and the brush."),
            Panel::Prefabs => en!("Ready made pieces to paste, click one to paste it at the pointer."),
            Panel::Reference => en!("How to use the selected entity from GDScript and C#."),
        }
    }
}

pub struct App {
    pub(crate) state: EditorState,
    pub(crate) renderer: Renderer,
    pub(crate) scene: SceneCache,
    pub(crate) viewports: Vec<Viewport>,
    dock: DockState<Tab>,
    pub(crate) panels: PanelState,
    pub(crate) tools: ToolSet,
    actions: Vec<Action>,
    pub(crate) project_generation: u64,
    confirm_close: bool,
    offscreen: bool,
    mouse_look: Option<MouseLook>,
    /// The keymap preset the last frame ran with, see `App::settle_keymap_change`.
    keymap_seen: String,
    /// Presses that ended mouse look, held back from the UI until their buttons come up.
    held_presses: usize,
    /// Asking whether to save the active map before its tab closes.
    confirm_tab_close: bool,
    allow_close: bool,
    show_prefs: bool,
    title: String,
    pub(crate) mcp: Option<McpHost>,
    mcp_http: Option<transport::HttpServer>,
    /// The port the HTTP server listens on, or would while MCP is off.
    mcp_http_port: Option<u16>,
    mcp_tokens: token::Tokens,
    /// TRENCHDOT_DISABLE_MCP turned MCP off for this run.
    mcp_env_off: bool,
    /// An MCP call turned MCP off, the servers stop at this time so its answer still goes out first.
    pub(crate) mcp_off_at: Option<std::time::Instant>,
    /// Where the MCP settings in Preferences are, reported by get_state like `open_windows`.
    pub(crate) mcp_pref_rects: Vec<(&'static str, egui::Rect)>,
    /// Whether the fonts the context holds put the Japanese Han forms first, see [`crate::fonts::cjk_order`].
    japanese_first: bool,
    pub(crate) input_script: Option<InputScript>,
    pub(crate) held_drag: Option<HeldDrag>,
    /// A held drag that was dropped, egui hears its button and modifiers go up on the next frame.
    pub(crate) dropped_drag: Option<HeldDrag>,
    pub(crate) deferred: Vec<Deferred>,
    palette: CommandPalette,
    shape_dialog: ShapeDialog,
    trim_dialog: crate::trim::TrimDialog,
    sweep_dialog: crate::sweep_dialog::SweepDialog,
    array_dialog: crate::array_dialog::ArrayDialog,
    bevel_dialog: crate::bevel_dialog::BevelDialog,
    roof_dialog: crate::roof_dialog::RoofDialog,
    auto_materials_dialog: crate::auto_materials_dialog::AutoMaterialsDialog,
    transform_dialog: crate::transform_dialog::TransformDialog,
    find_dialog: crate::find_dialog::FindDialog,
    spline_dialog: crate::spline_dialog::SplineDialog,
    fill_dialog: crate::random_fill::RandomFillDialog,
    terrain_dialog: TerrainDialog,
    terrain3d_dialog: crate::terrain3d::dialog::LinkDialog,
    keymap: KeymapWindow,
    pub(crate) hotspot_editor: crate::hotspot_editor::HotspotEditor,
    link_dialog: LinkDialog,
    export_dialog: crate::export3d::dialog::ExportDialog,
    pub(crate) bake_dialog: crate::bake::dialog::BakeDialog,
    keep_prefs: bool,
    /// The live link and hot reload ports given on the command line, each with the stored port it replaced for the run.
    run_ports: [Option<(u16, u16)>; 2],
    mcp_saved: crate::mcp::Saved,
    window_fitted: bool,
    toolbar_fit: ToolbarFit,
    /// Height of the tool options bar contents last frame.
    tool_options_height: f32,
    /// Scale shown while its slider is dragged, applied on release so the slider does not move under the pointer.
    ui_scale_draft: Option<f32>,
    /// The product logo drawn at the left of the menu bar.
    logo: egui::TextureHandle,
    /// Last single scatter set the selection settled on, so selecting one activates it for painting only on change.
    last_selected_scatter: Option<td_core::NodeId>,
    /// Tool of the last frame, so picking the scatter tool can bring up the Scatter panel once.
    last_tool: ToolKind,
    /// The layout from before Maximize View, restored when it is toggled off.
    maximized: Option<DockState<Tab>>,
    /// Where the pointer is as this frame's shortcuts run, which can be further on than the views' hover state.
    pointer: Option<egui::Pos2>,
    /// A menu, popup or window covers the pointer, so a view's rect under it does not count as hovered.
    pointer_over_window: bool,
    /// The view last under the pointer, the one Maximize View fills the area with.
    active_view: usize,
    project_maps: crate::welcome::ProjectMaps,
    /// A widget had the keyboard focus at the end of the last frame, see `key_scope`.
    ui_had_focus: bool,
    /// Floating windows shown this frame and where, reported by get_state so input scripts can click into them.
    pub(crate) open_windows: Vec<(&'static str, egui::Rect)>,
    /// The toolbar's tool buttons and where, reported by get_state like the windows.
    pub(crate) tool_buttons: Vec<(ToolKind, egui::Rect)>,
    /// The first run card in the 3D view this frame, reported by get_state.
    pub(crate) first_run: Option<crate::welcome::FirstRun>,
    /// The manual page of what the pointer was over at the end of the last frame, for F1.
    manual_under_pointer: Option<String>,
    pub(crate) content_wizard: crate::content_wizard::ContentWizard,
    pub(crate) updater: crate::updater::Updater,
    pub(crate) trust: crate::trust::TrustPrompt,
    /// Where the Restricted Mode chip is in the status bar, reported by get_state like `open_windows`.
    pub(crate) trust_chip: Option<egui::Rect>,
    face_chip: FaceChipCache,
    /// project_content calls waiting for the running install.
    pub(crate) content_replies: Vec<std::sync::mpsc::Sender<crate::mcp::ToolResult>>,
    /// Godot screenshots and walkability bakes that MCP calls wait for.
    pub(crate) godot_replies: Vec<crate::mcp::tools::GodotReply>,
    /// Where the tool options bar is, reported by get_state like `open_windows`.
    pub(crate) tool_options_rect: egui::Rect,
}

const WINDOW_TITLES: [&str; 21] = [
    "Shape Generator",
    "Add Trim",
    "Sweep Faces",
    "Array Copies",
    "Bevel Edges",
    "Add Roof",
    "Auto Materials",
    "Transform Selection",
    "Find and Replace",
    "Place Along Path",
    "Random Fill",
    "Create Terrain",
    "Link Terrain3D",
    "Keyboard Shortcuts",
    "Link Entities",
    "Hotspot Editor",
    "Preferences",
    crate::export3d::dialog::TITLE,
    crate::export3d::dialog::PROGRESS_TITLE,
    crate::bake::dialog::TITLE,
    crate::bake::dialog::PROGRESS_TITLE,
];

/// Who this frame's keys belong to. Decided before any widget runs, so it reads what egui knew at the end of the last
/// frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyScope {
    /// A text or number field or an open menu takes every key.
    Ui,
    /// The pointer is over a floating window, or a widget such as a number field is being dragged. Only save, undo
    /// and redo run, so a key meant for the window cannot delete, convert or reselect anything in the map.
    WindowHovered,
    Editor,
}

/// `had_focus` is whether a widget had the keyboard at the end of the last frame. egui drops the focus on Escape
/// before the frame starts, so without it the Escape that leaves a field would also clear the selection.
pub(crate) fn key_scope(ctx: &egui::Context, had_focus: bool, view_hovered: bool, is_view: impl Fn(egui::Id) -> bool) -> KeyScope {
    if had_focus || ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) {
        return KeyScope::Ui;
    }

    // A field clicked this frame only takes the focus once it is drawn, after the shortcuts ran. On a slow frame the
    // Ctrl+A typed right after the click arrives with it.
    let clicked = ctx.interaction_snapshot(|i| i.clicked.or(i.drag_started).or(i.drag_stopped));
    if clicked.is_some_and(|id| !is_view(id)) {
        return KeyScope::Ui;
    }

    match ctx.dragged_id() {
        Some(id) if is_view(id) => return KeyScope::Editor,
        Some(_) => return KeyScope::WindowHovered,
        None => {}
    }

    let over_window = ctx.pointer_hover_pos().and_then(|p| ctx.layer_id_at(p)).is_some_and(|layer| layer.order != egui::Order::Background);
    if over_window && !view_hovered { KeyScope::WindowHovered } else { KeyScope::Editor }
}

const PREFS_LABEL_WIDTH: f32 = 180.0;
const PREFS_PATH_WIDTH: f32 = 220.0;
const GRID_COMBO_WIDTH: f32 = 56.0;
const UI_SCALE_PRESETS: [f32; 6] = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

const PANEL_TABS: [Tab; 12] = [
    Tab::Outliner,
    Tab::Inspector,
    Tab::Materials,
    Tab::Models,
    Tab::Prefabs,
    Tab::Entities,
    Tab::History,
    Tab::Issues,
    Tab::Logic,
    Tab::Uv,
    Tab::Reference,
    Tab::Scatter,
];

fn tab_title(tab: Tab) -> &'static str {
    match tab {
        Tab::View(_) => en!("View"),
        Tab::Outliner => en!("Outliner"),
        Tab::Inspector => en!("Inspector"),
        Tab::Materials => en!("Materials"),
        Tab::Models => en!("Models"),
        Tab::Entities => en!("Entities"),
        Tab::History => en!("History"),
        Tab::Issues => en!("Issues"),
        Tab::Logic => en!("Logic"),
        Tab::Uv => en!("UV Editor"),
        Tab::Reference => en!("Reference"),
        Tab::Scatter => en!("Scatter"),
        Tab::Prefabs => en!("Prefabs"),
    }
}

fn panel_tab(panel: Panel) -> Tab {
    match panel {
        Panel::Outliner => Tab::Outliner,
        Panel::Inspector => Tab::Inspector,
        Panel::Materials => Tab::Materials,
        Panel::Entities => Tab::Entities,
        Panel::History => Tab::History,
        Panel::Issues => Tab::Issues,
        Panel::Logic => Tab::Logic,
        Panel::Uv => Tab::Uv,
        Panel::Reference => Tab::Reference,
        Panel::Scatter => Tab::Scatter,
        Panel::Prefabs => Tab::Prefabs,
    }
}

/// The open panel tabs by English title and whether each is the front tab of its dock, views left out.
fn open_panels(dock: &DockState<Tab>) -> Vec<(&'static str, bool)> {
    dock.iter_all_tabs().filter(|(_, tab)| !matches!(tab, Tab::View(_))).map(|(_, tab)| (tab_title(*tab), tab_shown(dock, tab))).collect()
}

fn tab_panel(tab: Tab) -> Option<Panel> {
    Panel::ALL.into_iter().find(|p| panel_tab(*p) == tab)
}

const TOOLBAR_ID: &str = "toolbar";
const TOOL_OPTIONS_ID: &str = "tool_options";

/// Tallest the tool options bar can be dragged, unless its contents wrap into more rows.
const TOOL_OPTIONS_MAX_HEIGHT: f32 = 48.0;
/// Room kept between the toolbar icons and the project button on the right.
const PROJECT_BUTTON_GAP: f32 = 16.0;

/// Contents of a top bar the user can drag taller, centered vertically in the extra height. Returns their height.
fn bar_contents(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) -> f32 {
    let id = ui.id().with("bar_content_height");
    let content_height = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or_else(|| ui.available_height());
    ui.add_space(((ui.available_height() - content_height) * 0.5).floor().max(0.0));
    let height = ui.scope(add_contents).response.rect.height();
    // A resizable panel keeps the size its contents fill, without this the dragged height snaps back on release.
    ui.take_available_space();
    if (height - content_height).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(id, height));
        ui.ctx().request_repaint();
    }

    height
}

/// Frame margins and separator line a top panel adds around its contents.
fn bar_margin(style: &egui::Style) -> f32 {
    egui::Frame::side_top_panel(style).total_margin().sum().y + style.visuals.widgets.noninteractive.bg_stroke.width.round()
}

/// What the toolbar measured last frame, used to size its icons for the next one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ToolbarFit {
    icon: f32,
    icons: usize,
    /// Width of the icon groups, without the project button.
    tools_width: f32,
    project_width: f32,
    content_height: f32,
}

impl ToolbarFit {
    /// Icons follow the bar height between the default and the maximum size, and shrink when they would no longer fit on one
    /// row. Every icon button adds the same width, so the size that fits follows from last frame's measurement.
    fn icon_size(&self, bar_height: f32, width: f32, padding: f32) -> f32 {
        let from_height = bar_height - padding;
        let fitting = match self.icons {
            0 => icons::TOOLBAR,
            n => self.icon + (width - self.project_width - PROJECT_BUTTON_GAP - self.tools_width) / n as f32,
        };
        from_height.min(fitting).clamp(icons::TOOLBAR, icons::TOOLBAR_MAX).floor()
    }

    /// Tallest the bar can be dragged: a row of the largest icons, or the wrapped rows of the smallest ones.
    fn max_height(&self, padding: f32) -> f32 {
        let wrapped = if self.icon <= icons::TOOLBAR { self.content_height } else { 0.0 };
        (icons::TOOLBAR_MAX + padding).max(wrapped)
    }
}

/// Smallest width or height a view keeps while the grid corner is dragged.
const MIN_VIEW_SIZE: f32 = 80.0;
const GRID_CORNER_GRAB: f32 = 14.0;

fn split_node(node: &Node<Tab>) -> Option<&SplitNode> {
    match node {
        Node::Horizontal(s) | Node::Vertical(s) => Some(s),
        _ => None,
    }
}

/// The 2x2 view grid: a left and right split whose sides are each split top and bottom into views.
/// Returns that split followed by the splits of its left and right column.
fn view_grid(tree: &Tree<Tab>) -> Option<[NodeIndex; 3]> {
    let views = |i: NodeIndex| i.0 < tree.len() && tree[i].tabs().is_some_and(|t| !t.is_empty() && t.iter().all(|t| matches!(t, Tab::View(_))));
    let columns = |i: NodeIndex| i.0 < tree.len() && matches!(tree[i], Node::Vertical(_)) && views(i.left()) && views(i.right());
    (0..tree.len())
        .map(NodeIndex)
        .find(|h| matches!(tree[*h], Node::Horizontal(_)) && columns(h.left()) && columns(h.right()))
        .map(|h| [h, h.left(), h.right()])
}

fn split_point(split: &SplitNode, vertical: bool) -> f32 {
    let (min, size) = if vertical { (split.rect.min.y, split.rect.height()) } else { (split.rect.min.x, split.rect.width()) };
    min + size * split.fraction
}

/// Split fraction that puts the separator at `pos`, keeping both sides at least `MIN_VIEW_SIZE`.
fn fraction_at(min: f32, size: f32, pos: f32) -> f32 {
    if size <= MIN_VIEW_SIZE * 2.0 {
        return 0.5;
    }

    (pos - min).clamp(MIN_VIEW_SIZE, size - MIN_VIEW_SIZE) / size
}

/// The dock splits by fraction, so a high interface scale on a small screen would leave a panel beside the views too
/// narrow for its rows. Such a panel keeps `PANEL_MIN_WIDTH`, or a third of its split when even that does not fit.
fn keep_panels_wide(tree: &mut Tree<Tab>) {
    let panel = |i: NodeIndex| i.0 < tree.len() && tree[i].tabs().is_some_and(|t| !t.is_empty() && !t.iter().any(|t| matches!(t, Tab::View(_))));
    let sides: Vec<(NodeIndex, bool, bool)> = (0..tree.len()).map(NodeIndex).map(|h| (h, panel(h.left()), panel(h.right()))).collect();
    for (h, left, right) in sides {
        let Node::Horizontal(s) = &mut tree[h] else { continue };
        let width = s.rect.width();
        if left == right || width <= 0.0 {
            continue;
        }

        let min = PANEL_MIN_WIDTH.min(width / 3.0) / width;
        s.fraction = if left { s.fraction.max(min) } else { s.fraction.min(1.0 - min) };
    }
}

const PANEL_MIN_WIDTH: f32 = 280.0;

/// Handle where the view separators cross, dragging it resizes all four views at once.
fn view_grid_corner(ui: &mut Ui, dock: &mut DockState<Tab>) {
    let tree = dock.main_surface_mut();
    let Some([h, left, right]) = view_grid(tree) else { return };
    let (Some(hs), Some(ls), Some(rs)) = (split_node(&tree[h]), split_node(&tree[left]), split_node(&tree[right])) else { return };
    // The two columns can have their separators at different heights, the handle sits between them and aligns both.
    let corner = egui::pos2(split_point(hs, false), (split_point(ls, true) + split_point(rs, true)) * 0.5);
    let response = ui
        .interact(egui::Rect::from_center_size(corner, egui::Vec2::splat(GRID_CORNER_GRAB)), ui.id().with("view_grid_corner"), egui::Sense::drag())
        .on_hover_and_drag_cursor(egui::CursorIcon::Move)
        .on_hover_text(tr("Drag to resize all four views"));
    if response.hovered() || response.dragged() {
        ui.painter().circle_filled(corner, 4.0, ui.visuals().selection.bg_fill);
    }

    if !response.dragged() {
        return;
    }

    let Some(pointer) = response.interact_pointer_pos() else { return };
    if let Node::Horizontal(s) = &mut tree[h] {
        s.fraction = fraction_at(s.rect.min.x, s.rect.width(), pointer.x);
    }

    for column in [left, right] {
        if let Node::Vertical(s) = &mut tree[column] {
            s.fraction = fraction_at(s.rect.min.y, s.rect.height(), pointer.y);
        }
    }

    ui.ctx().request_repaint();
}

/// Focuses a panel tab, reopening it next to `beside` when it was closed.
fn reveal_tab(dock: &mut DockState<Tab>, tab: Tab, beside: Tab) {
    ensure_tab(dock, tab, beside);
    show_tab(dock, tab);
}

/// Brings the panel a tool works through to the front when the tool becomes active.
fn reveal_for_tool(dock: &mut DockState<Tab>, tool: ToolKind) {
    match tool {
        ToolKind::Scatter => reveal_tab(dock, Tab::Scatter, Tab::Inspector),
        ToolKind::Texture => open_panel(dock, Tab::Inspector),
        _ => {}
    }
}

/// The panel a closed panel reopens beside, none for one that goes wherever the focus is.
fn panel_home(tab: Tab) -> Option<Tab> {
    match tab {
        Tab::Outliner | Tab::History => Some(Tab::Issues),
        Tab::Issues => Some(Tab::Outliner),
        Tab::Inspector => Some(Tab::Entities),
        Tab::Entities | Tab::Uv | Tab::Scatter => Some(Tab::Inspector),
        Tab::Materials => Some(Tab::Models),
        Tab::Models | Tab::Prefabs | Tab::Logic => Some(Tab::Materials),
        Tab::Reference | Tab::View(_) => None,
    }
}

/// Focuses a panel tab, reopening it beside its home when it was closed.
fn open_panel(dock: &mut DockState<Tab>, tab: Tab) {
    match panel_home(tab) {
        Some(home) => reveal_tab(dock, tab, home),
        None => show_tab(dock, tab),
    }
}

/// Closes an open panel tab, or opens a closed one like View > Panels does.
fn toggle_panel(dock: &mut DockState<Tab>, tab: Tab) {
    if let Some(path) = dock.find_tab(&tab) {
        dock.remove_tab(path);
    } else if tab == Tab::Logic {
        // The graph needs room: it opens in the wide bottom dock, grown to about half the middle.
        open_panel(dock, tab);
        make_room(dock, tab);
    } else {
        open_panel(dock, tab);
    }
}

/// Focuses a panel tab, reopening it in the focused dock leaf when it was closed.
fn show_tab(dock: &mut DockState<Tab>, tab: Tab) {
    if let Some(found) = dock.find_tab(&tab) {
        let _ = dock.set_active_tab(found);
    } else {
        dock.push_to_focused_leaf(tab);
    }
}

/// Mesh operations grouped for the Mesh menu.
const MESH_OP_GROUPS: [(&str, &[MeshOp]); 4] = [
    (en!("Topology"), &[MeshOp::Subdivide, MeshOp::Triangulate, MeshOp::Solidify, MeshOp::Fill, MeshOp::MergeCenter, MeshOp::MergeByDistance]),
    (en!("Components"), &[MeshOp::SelectLinked, MeshOp::Duplicate, MeshOp::Separate, MeshOp::Dissolve, MeshOp::Delete]),
    (en!("Normals and Shading"), &[MeshOp::ShadeSmooth, MeshOp::ShadeFlat, MeshOp::Flip]),
    (en!("Transform"), &[MeshOp::Mirror(0), MeshOp::Mirror(1), MeshOp::Mirror(2), MeshOp::Smooth, MeshOp::SnapToGrid]),
];

const MENU_WIDTH: f32 = 230.0;

/// A menu label, the English text that names its manual page and the text drawn.
trait MenuLabel {
    fn parts(&self) -> (&str, &str);
}

impl MenuLabel for &str {
    fn parts(&self) -> (&str, &str) {
        (self, tr(self))
    }
}

impl MenuLabel for &Msg {
    fn parts(&self) -> (&str, &str) {
        (&self.en, &self.shown)
    }
}

struct MenuCx<'a> {
    ctx: egui::Context,
    shortcuts: Vec<(egui::KeyboardShortcut, Action)>,
    actions: &'a mut Vec<Action>,
}

impl MenuCx<'_> {
    fn shortcut(&self, action: &Action) -> Option<String> {
        self.shortcuts.iter().find(|(_, a)| a == action).map(|(s, _)| self.ctx.format_shortcut(s))
    }

    fn push_if_clicked(&mut self, ui: &mut Ui, en: &str, button: egui::Button, action: Action) {
        if with_help(ui.add(button), &action, en).clicked() {
            self.actions.push(action);
            ui.close();
        }
    }

    fn item(&mut self, ui: &mut Ui, icon: Option<icons::Icon>, label: impl MenuLabel, action: Action) {
        let (en, shown) = label.parts();
        let shortcut = self.shortcut(&action);
        self.push_if_clicked(ui, en, menu_button(icon, shown, shortcut), action);
    }

    /// Menu item that is greyed out with `why` on hover when `enabled` is false.
    fn item_enabled(&mut self, ui: &mut Ui, icon: Option<icons::Icon>, label: impl MenuLabel, action: Action, enabled: bool, why: &str) {
        let (en, shown) = label.parts();
        let shortcut = self.shortcut(&action);
        let response = with_help(ui.add_enabled(enabled, menu_button(icon, shown, shortcut)), &action, en).on_disabled_hover_text(why);
        if response.clicked() {
            self.actions.push(action);
            ui.close();
        }
    }

    /// Menu item for actions driven by OS clipboard events instead of key bindings.
    fn item_keys(&mut self, ui: &mut Ui, icon: Option<icons::Icon>, label: impl MenuLabel, keys: &str, action: Action) {
        let (en, shown) = label.parts();
        self.push_if_clicked(ui, en, menu_button(icon, shown, Some(keys.to_string())), action);
    }

    fn toggle(&mut self, ui: &mut Ui, label: impl MenuLabel, on: bool, action: Action) {
        let (en, shown) = label.parts();
        let shortcut = self.shortcut(&action);
        self.push_if_clicked(ui, en, menu_button(on.then_some(icons::CHECK), shown, shortcut), action);
    }

    fn toggle_enabled(&mut self, ui: &mut Ui, label: impl MenuLabel, on: bool, action: Action, enabled: bool, why: &str) {
        let (en, shown) = label.parts();
        let shortcut = self.shortcut(&action);
        if with_help(ui.add_enabled(enabled, menu_button(on.then_some(icons::CHECK), shown, shortcut)), &action, en).on_disabled_hover_text(why).clicked() {
            self.actions.push(action);
            ui.close();
        }
    }

    fn point_entities(&mut self, ui: &mut Ui, game: &td_formats::game::GameConfig, classes: &[&str]) {
        let mut any = false;
        for class in classes.iter().copied().filter(|c| game.entity(c).is_some()) {
            any = true;
            self.item(ui, None, class, Action::CreatePointEntity { classname: class.to_string(), at: None });
        }

        if !any {
            empty_hint(ui, tr("Not defined by this game config"));
        }
    }
}

/// The action's explanation on hover, and F1 for the manual page of the English `label` when it has one.
fn with_help(response: egui::Response, action: &Action, label: &str) -> egui::Response {
    let topic = Topic::Menu(label);
    help::register(&response, topic);
    match action.help().map(tr) {
        Some(text) if help::page(topic).is_some() => response.on_hover_ui(|ui| {
            ui.label(text);
            help::hint(ui, tr(help::F1_HINT));
        }),
        Some(text) => response.on_hover_text(text),
        None => response,
    }
}

fn menu_button<'a>(icon: Option<icons::Icon>, label: &str, shortcut: Option<String>) -> egui::Button<'a> {
    let button = egui::Button::new((icons::atom(icon, icons::SMALL), label.to_string())).image_tint_follows_text_color(true);
    match shortcut {
        Some(s) => button.shortcut_text(s),
        None => button,
    }
}

/// A menu item for one of several choices, highlighted while it is the current one. egui draws a shortcut in the weak
/// text color, which fades into the selection fill, so the current one draws it like its label.
fn menu_choice<'a>(ui: &Ui, icon: Option<icons::Icon>, label: &str, shortcut: Option<String>, selected: bool) -> egui::Button<'a> {
    if !selected {
        return menu_button(icon, label, shortcut);
    }

    let button = menu_button(icon, label, None).selected(true);
    match shortcut {
        Some(s) => button.shortcut_text(RichText::new(s).color(ui.visuals().selection.stroke.color)),
        None => button,
    }
}

fn menu<R>(ui: &mut Ui, title: &'static str, add_contents: impl FnOnce(&mut Ui) -> R) {
    let response = ui.menu_button(tr(title), add_contents).response;
    help::register(&response, Topic::Menu(title));
}

fn groups_menu(ui: &mut Ui, m: &mut MenuCx<'_>, state: &mut EditorState) {
    m.item(ui, None, en!("Group"), Action::Group);
    m.item(ui, None, en!("Ungroup"), Action::Ungroup);
    ui.separator();
    m.item(ui, None, en!("Open Group"), Action::OpenGroup);
    m.item(ui, None, en!("Close Group"), Action::CloseGroup);
    ui.separator();
    m.item(ui, None, en!("Duplicate Linked"), Action::DuplicateLinked);
    m.item(ui, None, en!("Select Linked Groups"), Action::SelectLinkedGroups);
    m.item(ui, None, en!("Separate Linked Groups"), Action::UnlinkGroups);
    ui.separator();
    let any = !state.doc.selection.nodes.is_empty();
    for axis in 0..3 {
        let label = msg!("Mirror Linked {axis}", axis = commands::axis_name(axis));
        m.item_enabled(ui, None, &label, Action::MirrorLinked { axis, gap: 0.0 }, any, tr("Select objects or groups to mirror linked"));
    }

    let mirrored = !td_doc::mirror::selection_planes(&state.doc.map, &state.doc.selection).is_empty();
    let apply = Action::ApplyMirror { distance: td_doc::symmetry::MIRROR_TOLERANCE };
    m.item_enabled(ui, None, en!("Apply Mirror"), apply, mirrored, tr("Select one half of a mirrored pair"));
    sub_menu(ui, None, en!("Mirror Plane"), |ui| crate::symmetry::plane_rows(ui, &mut state.mirror_plane));
}

fn sub_menu<R>(ui: &mut Ui, icon: Option<icons::Icon>, label: impl MenuLabel, add_contents: impl FnOnce(&mut Ui) -> R) {
    use egui::containers::menu::SubMenuButton;
    let (en, shown) = label.parts();
    let button =
        egui::Button::new((icons::atom(icon, icons::SMALL), shown.to_string())).right_text(SubMenuButton::RIGHT_ARROW).image_tint_follows_text_color(true);
    let (response, _) = SubMenuButton::from_button(button).ui(ui, |ui| {
        ui.set_min_width(MENU_WIDTH * 0.8);
        add_contents(ui)
    });
    help::register(&response, Topic::Menu(en));
}

fn empty_hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).weak().italics());
}

/// The map's counts for the status bar, without the kinds it has none of.
fn stats_text(s: &crate::scene::SceneStats) -> String {
    let mut parts = Vec::new();
    if s.brushes > 0 {
        parts.push(tr_n!(s.brushes, "{n} brush", "{n} brushes"));
    }

    if s.meshes > 0 {
        parts.push(tr_n!(s.meshes, "{n} mesh", "{n} meshes"));
    }

    if s.terrains > 0 {
        parts.push(tr_n!(s.terrains, "{n} terrain", "{n} terrains"));
    }

    if s.entities > 0 {
        parts.push(tr_n!(s.entities, "{n} entity", "{n} entities"));
    }

    if s.triangles > 0 {
        parts.push(trf!("{n} tris", n = s.triangles));
    }

    parts.join("  ")
}

/// Blender preset only: the Object and Face buttons at the end of the tool row. Returns the action a click asked for
/// and the space the buttons take, empty with any other preset.
fn select_mode_switch(ui: &mut Ui, preset: &str, mode: SelectMode, tip: impl Fn(&str, &Action) -> String) -> (Option<Action>, egui::Rect) {
    let mut asked = None;
    let mut rect = egui::Rect::NOTHING;
    if preset != "blender" {
        return (asked, rect);
    }

    for (label, action, picks) in [(en!("Object"), Action::ObjectMode, SelectMode::Object), (en!("Face"), Action::FaceMode, SelectMode::Face)] {
        let resp = ui.selectable_label(mode == picks, tr(label)).on_hover_text(tip(&action.title(), &action));
        rect |= resp.rect;
        if resp.clicked() {
            asked = Some(action);
        }
    }

    (asked, rect)
}

type FaceChipKey = (usize, u64, usize, Option<(td_doc::NodeId, usize)>, Option<(td_doc::NodeId, usize)>, crate::i18n::Lang);

/// The status bar chip, worked out again only when the selection changes, since Face mode can hold every face of a
/// big map.
#[derive(Default)]
pub(crate) struct FaceChipCache(Option<(FaceChipKey, Option<String>)>);

impl FaceChipCache {
    fn get(&mut self, state: &EditorState) -> Option<String> {
        let faces = &state.doc.selection.faces;
        let key = (state.active_tab, state.doc.revision, faces.len(), faces.first().copied(), faces.last().copied(), crate::i18n::current());
        match &self.0 {
            Some((k, chip)) if *k == key => chip.clone(),
            _ => {
                let chip = face_chip(&state.doc.map, &state.doc.selection);
                self.0 = Some((key, chip.clone()));
                chip
            }
        }
    }
}

/// "4 faces on 1 brush" for the status bar, or None while no faces are selected.
fn face_chip(map: &td_doc::Map, sel: &td_doc::Selection) -> Option<String> {
    if !sel.has_faces() {
        return None;
    }

    let owners: std::collections::BTreeSet<_> = sel.faces.iter().map(|(id, _)| *id).collect();
    let brushes = owners.iter().filter(|id| map.brush(**id).is_some()).count();
    let meshes = owners.iter().filter(|id| map.mesh(**id).is_some()).count();
    let faces = tr_n!(sel.faces.len(), "{n} face", "{n} faces");
    let owners = match (brushes, meshes) {
        (n, 0) => tr_n!(n, "{n} brush", "{n} brushes"),
        (0, n) => tr_n!(n, "{n} mesh", "{n} meshes"),
        _ => tr_n!(owners.len(), "{n} object", "{n} objects"),
    };
    Some(trf!("{faces} on {owners}", faces = faces, owners = owners))
}

/// The mouse lines of Help > Mouse and Keys, with the click that selects faces named after the keymap preset.
fn mouse_help(preset: &str) -> String {
    [
        tr(if preset == "trenchbroom" {
            en!("3D: right drag looks, WASD flies, Q and X go up and down, middle drag pans, Alt+right drag orbits")
        } else {
            en!("3D: right drag looks, WASD flies, Q and E go down and up, middle drag pans, Alt+left drag orbits")
        })
        .to_string(),
        tr("2D: right or middle drag pans, the wheel zooms, drag a selection edge to resize").to_string(),
        tr(if preset == "hammer" {
            en!("Click selects an object or a whole group, double click opens a group. Drag empty space in 2D to draw a selection box")
        } else {
            en!("Click selects an object or a whole group, double click opens a group. Drag empty space to draw a brush")
        })
        .to_string(),
        tr("3D gizmo: arrows and squares move, rings rotate, boxes scale").to_string(),
        if preset == "hammer" {
            tr("Shift+A opens the Texture tool, click picks a face, Ctrl+click adds one. Shift+drag copies the selection").to_string()
        } else if preset == "blender" {
            trf!(
                "{click} selects faces and E extrudes them into new brushes. Shift+drag a face pushes it, Ctrl+Shift+drag extrudes",
                click = crate::mouse_map::chord_label(preset, crate::mouse_map::ClickRule::ReplaceFace)
            )
        } else {
            trf!(
                "{click} selects faces, Shift+drag a face pushes it, Ctrl+Shift+drag extrudes",
                click = crate::mouse_map::chord_label(preset, crate::mouse_map::ClickRule::ReplaceFace)
            )
        },
        tr("Tab edits meshes Blender style: 1/2/3 modes, G/R/S, E extrude, I inset, Ctrl+R loop cut, K knife").to_string(),
    ]
    .join("\n")
}

/// Help menu entries that open the manual in the browser.
fn help_menu_links(ui: &mut Ui, preset: &str) {
    let mouse = mouse_help(preset);
    let manual = trf!("F1 over a tool, panel tab, menu or Inspector section opens its manual page, so does {click} on a tool", click = help::MANUAL_CLICK);
    let link = |ui: &mut Ui, label: &str, tip: &str| {
        if ui.add(menu_button(None, tr(label), None)).on_hover_text(tip).clicked() {
            help::open(ui.ctx(), Topic::Menu(label));
            ui.close();
        }
    };
    link(ui, en!("Build Your First Room"), &crate::welcome::getting_started_url());
    if ui.add(menu_button(None, tr("Discord Server"), None)).on_hover_text(tr("Ask questions and share ideas with other TrenchDot users")).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(crate::welcome::DISCORD_URL));
        ui.close();
    }

    link(ui, en!("Tips"), tr("Short tips that save time in the editor and in Godot"));
    link(ui, en!("Manual"), &manual);
    link(ui, en!("Mouse and Keys"), &mouse);
}

/// A drag value's word before its number, with the space the number needs.
fn prefix(word: &str) -> String {
    format!("{} ", tr(word))
}

/// `Falloff::label` words the curve "smooth", which needs its own translation next to the blend mode of that name.
pub(crate) fn falloff_name(falloff: td_doc::blend::Falloff) -> &'static str {
    match falloff {
        td_doc::blend::Falloff::Smooth => en!("smooth#falloff"),
        other => other.label(),
    }
}

const DOCK_KEY: &str = "dock";
/// Layouts saved before this key existed carry 0 and get the panels added since, once.
const DOCK_VERSION_KEY: &str = "dock_version";
const DOCK_VERSION: u32 = 1;

/// A saved layout from an older build can name views that no longer exist or list a tab twice.
fn valid_dock(dock: &DockState<Tab>) -> bool {
    let tabs: Vec<Tab> = dock.iter_all_tabs().map(|(_, tab)| *tab).collect();
    let unique = tabs.iter().enumerate().all(|(i, t)| !tabs[..i].contains(t));
    unique && tabs.iter().all(|t| !matches!(t, Tab::View(n) if *n >= 4)) && tabs.iter().any(|t| matches!(t, Tab::View(_)))
}

/// Adds a panel tab a restored layout is missing, next to `beside` (or the default dock's copy of it).
/// Layouts saved before a panel existed do not carry it, so this brings it in on the next launch.
fn ensure_tab(dock: &mut DockState<Tab>, tab: Tab, beside: Tab) {
    if dock.find_tab(&tab).is_some() {
        return;
    }

    if let Some(path) = dock.find_tab(&beside) {
        dock[path.surface][path.node].append_tab(tab);
    } else {
        dock.push_to_focused_leaf(tab);
    }
}

/// Grows the dock below the views to at least `BOTTOM_ROOM` of the height they share when `tab` is in it.
fn make_room(dock: &mut DockState<Tab>, tab: Tab) {
    let Some(path) = dock.find_tab(&tab) else { return };
    let Some(parent) = path.node.parent() else { return };
    if path.node == parent.right()
        && let Node::Vertical(split) = &mut dock[path.surface][parent]
    {
        split.fraction = split.fraction.min(1.0 - BOTTOM_ROOM);
    }
}

const BOTTOM_ROOM: f32 = 0.55;

/// A running mouse look, see `App::drive_mouse_look`.
struct MouseLook {
    /// Where the cursor was when the look started, it goes back there afterwards.
    from: Option<egui::Pos2>,
    /// Where the hidden cursor really is, which the UI no longer sees, see `App::hold_pointer_in_mouse_look`.
    cursor: Option<egui::Pos2>,
}

/// Whether `tab` is open and the one showing in its leaf.
fn tab_shown(dock: &DockState<Tab>, tab: &Tab) -> bool {
    dock.find_tab(tab).is_some_and(|p| dock.leaf(egui_dock::NodePath { surface: p.surface, node: p.node }).is_ok_and(|leaf| leaf.active == p.tab))
}

/// The views shown in the dock.
fn open_views(dock: &DockState<Tab>) -> Vec<usize> {
    dock.iter_all_tabs()
        .filter_map(|(_, t)| match t {
            Tab::View(i) => Some(*i),
            _ => None,
        })
        .collect()
}

/// Views keep a close button while another view stays open, the dock always shows at least one.
fn view_closeable(tab: &Tab, views_open: usize) -> bool {
    !matches!(tab, Tab::View(_)) || views_open > 1
}

/// What the Terrain3D regions are loaded for: every view that has been laid out.
pub(crate) fn terrain3d_views(viewports: &[Viewport]) -> Vec<crate::terrain3d::residency::View> {
    use crate::terrain3d::residency::View;
    use td_core::DVec2;

    viewports
        .iter()
        .filter(|v| v.rect.width() > 1.0 && v.rect.height() > 1.0)
        .map(|v| {
            let cam = &v.camera;
            if !cam.kind.is_2d() {
                return View::Eye { position: cam.position };
            }

            let (r0, r1, u0, u1) = cam.visible_range(v.rect);
            let (right, up, _) = cam.kind.axes();
            let (mut min, mut max) = (DVec2::splat(f64::NEG_INFINITY), DVec2::splat(f64::INFINITY));
            for (axis, lo, hi) in [(right, r0, r1), (up, u0, u1)] {
                // The ground is x and z, an axis that points along y says nothing about which regions show.
                let (index, sign) = if axis.x != 0.0 {
                    (0, axis.x)
                } else if axis.z != 0.0 {
                    (1, axis.z)
                } else {
                    continue;
                };
                let (a, b) = if sign > 0.0 { (lo, hi) } else { (-hi, -lo) };
                min[index] = a;
                max[index] = b;
            }

            View::Flat { min, max, zoom: cam.zoom }
        })
        .collect()
}

/// Shows exactly `views` where the views were: one fills the area, two sit side by side, three put the second
/// beside the other two stacked, four make the 2x2 grid of the default layout.
fn set_views(dock: &mut DockState<Tab>, views: &[usize]) {
    let Some(&first) = views.first() else { return };
    let Some(anchor) = dock.iter_all_tabs().find_map(|(_, t)| matches!(t, Tab::View(_)).then_some(*t)) else { return };
    while let Some(path) = dock.find_tab_from(|t| matches!(t, Tab::View(_)) && *t != anchor) {
        dock.remove_tab(path);
    }

    let Some(path) = dock.find_tab(&anchor) else { return };
    if let Some(tabs) = dock[path.surface][path.node].tabs_mut() {
        tabs[path.tab.0] = Tab::View(first);
    }

    let _ = dock.set_active_tab(path);
    let tree = &mut dock[path.surface];
    let tab = |k: usize| vec![Tab::View(views[k])];
    match views.len() {
        1 => {}
        2 => {
            tree.split_right(path.node, 0.5, tab(1));
        }
        3 => {
            let [left, _] = tree.split_right(path.node, 0.5, tab(1));
            tree.split_below(left, 0.5, tab(2));
        }
        _ => {
            let [left, right] = tree.split_right(path.node, 0.5, tab(1));
            tree.split_below(left, 0.5, tab(2));
            tree.split_below(right, 0.5, tab(3));
        }
    }
}

/// The saved layout, or the default when there is none. Only a layout from before `DOCK_VERSION` gets Models, Scatter
/// and Prefabs added, so a panel closed since then stays closed.
fn restore_dock(saved: Option<DockState<Tab>>, version: u32) -> DockState<Tab> {
    let Some(mut dock) = saved else { return default_dock() };
    if version < DOCK_VERSION {
        ensure_tab(&mut dock, Tab::Models, Tab::Materials);
        ensure_tab(&mut dock, Tab::Scatter, Tab::Inspector);
        ensure_tab(&mut dock, Tab::Prefabs, Tab::Models);
    }

    dock
}

fn default_dock() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::View(0)]);
    let surface = dock.main_surface_mut();
    let [center, _right] = surface.split_right(NodeIndex::root(), 0.78, vec![Tab::Inspector, Tab::Entities]);
    let [center, _left] = surface.split_left(center, 0.2, vec![Tab::Outliner, Tab::Issues]);
    let [views, _bottom] = surface.split_below(center, 0.72, vec![Tab::Materials]);
    let [left_col, right_col] = surface.split_right(views, 0.5, vec![Tab::View(1)]);
    surface.split_below(left_col, 0.5, vec![Tab::View(2)]);
    surface.split_below(right_col, 0.5, vec![Tab::View(3)]);
    dock
}

fn start_mcp_http(port: u16, tokens: &mut token::Tokens, require: bool, host: &McpHost) -> Result<transport::HttpServer, String> {
    let exec: std::sync::Arc<dyn ToolExecutor> = std::sync::Arc::new(host.bridge.clone());
    let started = tokens
        .wanted(require)
        .map_err(|e| format!("MCP HTTP server failed: {e}"))
        .and_then(|token| transport::spawn_http(port, token, exec, host.gate().clone()).map_err(|e| format!("MCP HTTP server failed on port {port}: {e}")));
    match &started {
        Ok(server) => {
            let needs = if server.token().is_some() { ", File > Preferences shows the token it needs" } else { "" };
            eprintln!("TrenchDot MCP server listening on http://{}/mcp{needs}", server.addr());
        }
        Err(e) => eprintln!("TrenchDot: {e}"),
    }

    started
}

impl App {
    /// The open panels for get_state, see `open_panels`.
    pub(crate) fn panel_states(&self) -> Vec<(&'static str, bool)> {
        open_panels(&self.dock)
    }

    pub fn new(cc: &eframe::CreationContext, args: CliArgs) -> Self {
        let render_state = cc.wgpu_render_state.as_ref().expect("TrenchDot requires the wgpu renderer");
        let gpu = render_state.adapter.get_info();
        crate::run_log::line(&format!("graphics: {} ({:?}, {:?}), driver {} {}", gpu.name, gpu.backend, gpu.device_type, gpu.driver, gpu.driver_info));
        let mut prefs: Prefs = if args.default_prefs { Prefs::default() } else { cc.storage.and_then(|s| eframe::get_value(s, "prefs")).unwrap_or_default() };
        let keep_prefs = !args.default_prefs;
        let run_ports = [(args.live_link_port, &mut prefs.live_link_port), (args.hot_reload_port, &mut prefs.hot_reload_port)]
            .map(|(given, port)| given.map(|given| (given, std::mem::replace(port, given))));
        let mcp_saved = crate::mcp::Saved::new(crate::mcp_saved_dir(args.default_prefs));
        prefs.mcp_require_token = mcp_saved.get(token::REQUIRE_FILE);
        prefs.mcp_enabled = !mcp_saved.get(switch::OFF_FILE);
        let lang = prefs.lang();
        crate::i18n::set(lang);
        let mut state = EditorState::new(prefs);
        state.stdio_mcp = args.mcp_stdio;
        let project = args.project.clone().or_else(|| state.prefs.recent_projects.first().cloned());
        let root = project.as_deref().and_then(td_formats::game::find_project_root);
        state.prefs.seed_trust(root.as_deref());
        // A project named on the command line was chosen there, and tests and agents start the editor that way.
        if let Some(given) = args.project.as_deref().and_then(td_formats::game::find_project_root) {
            state.trust_for_session(&given);
        }

        state.code_scans.set_repaint(cc.egui_ctx.clone());
        let mut updater = crate::updater::Updater::default();
        crate::commands::set_native_dialogs(!args.offscreen);
        let automated =
            args.default_prefs || args.offscreen || args.mcp_stdio || args.mcp_http.is_some() || std::env::var_os("CI").is_some_and(|v| !v.is_empty());
        updater.startup(&mut state.prefs, automated, cc.egui_ctx.clone());
        if let Some(root) = root {
            state.load_project(&root);
        }

        state.materials.watch(cc.egui_ctx.clone());
        state.watch_game_config(cc.egui_ctx.clone());
        let startup = switch::startup(args.mcp_stdio, args.mcp_http, &state.prefs, crate::legacy::env_var_os(switch::DISABLE_ENV).as_deref());
        let mut mcp = None;
        let mut mcp_http = None;
        let mut mcp_tokens = token::Tokens::new(args.mcp_token.clone(), crate::legacy::env_var(token::ENV), crate::mcp_token_file(args.default_prefs));
        if startup.stdio || startup.http.is_some() {
            let host = McpHost::new(cc.egui_ctx.clone(), startup.off);
            if startup.stdio {
                transport::spawn_stdio(std::sync::Arc::new(host.bridge.clone()), host.gate().clone());
            }

            if let Some(port) = startup.serve_http() {
                match start_mcp_http(port, &mut mcp_tokens, state.prefs.mcp_require_token, &host) {
                    Ok(server) => mcp_http = Some(server),
                    Err(e) => state.set_status(e),
                }
            }

            mcp = Some(host);
        }

        let mcp_off_note = startup.note();
        if let Some(note) = &mcp_off_note {
            eprintln!("TrenchDot: {note}");
        }

        let mut map_failed = false;
        if let Some(path) = args.map
            && let Err(e) = state.open_map(&path)
        {
            state.set_status(msg!("Could not open {path}: {e}", path = path.display(), e));
            map_failed = true;
        }

        state.godot.refresh(&state.prefs.godot_path, state.game.project_root.as_deref());
        if !state.godot.found() {
            let warning = Msg::key(commands::GODOT_NOT_FOUND_AT_START);
            // A --project start is usually scripted (MCP, tests), where this is expected and would spam the log
            // every run, so only log it there when it is worth a person's attention: an interactive session.
            if args.project.is_none() {
                eprintln!("TrenchDot: info: {}", warning.en);
            }

            if !map_failed {
                state.set_status(warning);
            }
        } else if !map_failed {
            let autosaves = state.recoverable_autosaves().len();
            if autosaves > 0 {
                state.set_status(msg_n!(
                    autosaves,
                    "Found {n} autosaved untitled map, File > Open Recent lists it for recovery",
                    "Found {n} autosaved untitled maps, File > Open Recent lists them for recovery"
                ));
            }
        }

        if let Some(note) = mcp_off_note
            && !map_failed
        {
            state.set_status(note);
        }

        state.link = Some(crate::live_link::LiveLink::start(Some(cc.egui_ctx.clone())));
        let dock: Option<DockState<Tab>> = if keep_prefs { cc.storage.and_then(|s| eframe::get_value(s, DOCK_KEY)).filter(valid_dock) } else { None };
        crate::theme::install(&cc.egui_ctx);
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        cc.egui_ctx.set_fonts(crate::fonts::definitions(lang));
        // UI scale shortcuts go through the keymap so they are rebindable and saved in the preferences.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        icons::install(&cc.egui_ctx);

        let mut viewports =
            vec![Viewport::new(ViewKind::Perspective), Viewport::new(ViewKind::Top), Viewport::new(ViewKind::Front), Viewport::new(ViewKind::Side)];
        for v in &mut viewports[1..] {
            v.camera.zoom = 0.6;
        }

        let dock_version = cc.storage.and_then(|s| eframe::get_value(s, DOCK_VERSION_KEY)).unwrap_or(0);
        let dock = restore_dock(dock, dock_version);
        Self {
            state,
            renderer: Renderer::new(render_state),
            scene: SceneCache::default(),
            viewports,
            dock,
            panels: PanelState::default(),
            tools: ToolSet::default(),
            actions: Vec::new(),
            project_generation: 1,
            confirm_close: false,
            offscreen: args.offscreen,
            mouse_look: None,
            keymap_seen: String::new(),
            held_presses: 0,
            confirm_tab_close: false,
            allow_close: false,
            show_prefs: false,
            title: String::new(),
            mcp,
            mcp_http_port: mcp_http.as_ref().map(|s| s.addr().port()).or(startup.http),
            mcp_http,
            mcp_tokens,
            mcp_env_off: startup.off == Some(switch::OffBy::Env),
            mcp_off_at: None,
            mcp_pref_rects: Vec::new(),
            japanese_first: crate::fonts::cjk_order(lang),
            input_script: None,
            held_drag: None,
            dropped_drag: None,
            deferred: Vec::new(),
            palette: CommandPalette::default(),
            shape_dialog: ShapeDialog::default(),
            trim_dialog: Default::default(),
            sweep_dialog: Default::default(),
            array_dialog: Default::default(),
            bevel_dialog: Default::default(),
            roof_dialog: Default::default(),
            auto_materials_dialog: Default::default(),
            transform_dialog: Default::default(),
            find_dialog: Default::default(),
            spline_dialog: Default::default(),
            fill_dialog: Default::default(),
            terrain_dialog: TerrainDialog::default(),
            terrain3d_dialog: Default::default(),
            keymap: KeymapWindow::default(),
            hotspot_editor: Default::default(),
            link_dialog: Default::default(),
            export_dialog: Default::default(),
            bake_dialog: Default::default(),
            keep_prefs,
            run_ports,
            mcp_saved,
            window_fitted: false,
            toolbar_fit: ToolbarFit::default(),
            tool_options_height: 0.0,
            ui_scale_draft: None,
            logo: crate::brand::texture(&cc.egui_ctx),
            last_selected_scatter: None,
            last_tool: ToolKind::Select,
            maximized: None,
            pointer: None,
            pointer_over_window: false,
            active_view: 0,
            project_maps: Default::default(),
            ui_had_focus: false,
            open_windows: Vec::new(),
            tool_buttons: Vec::new(),
            first_run: None,
            manual_under_pointer: None,
            content_wizard: Default::default(),
            updater,
            trust: Default::default(),
            trust_chip: None,
            face_chip: FaceChipCache::default(),
            content_replies: Vec::new(),
            godot_replies: Vec::new(),
            tool_options_rect: egui::Rect::NOTHING,
        }
    }

    /// Selecting a single scatter set makes it the active paint target. Tracked on change so it does not fight a
    /// "new set on a new layer" that clears the active set while a set stays selected.
    fn sync_active_scatter(&mut self) {
        let mut it = self.state.doc.selection.nodes.iter().copied();
        let selected = match (it.next(), it.next()) {
            (Some(id), None) => self.state.doc.map.scatter(id).is_some().then_some(id),
            _ => None,
        };
        if selected != self.last_selected_scatter {
            self.last_selected_scatter = selected;
            if let Some(id) = selected {
                self.state.active_scatter = Some(id);
            }
        }
    }

    fn collect_input_actions(&mut self, ctx: &egui::Context) {
        self.pointer = ctx.input(|i| i.pointer.latest_pos());
        help::open_on_f1(ctx, self.manual_under_pointer.as_deref());
        let pointer = self.pointer;
        let open = open_views(&self.dock);
        // A dialog floats over the views, so the pointer inside a view's rect only counts when no window is on top.
        let over_window = pointer.and_then(|p| ctx.layer_id_at(p)).is_some_and(|layer| layer.order != egui::Order::Background);
        self.pointer_over_window = over_window;
        let view_hovered =
            self.viewports.iter().enumerate().any(|(i, v)| v.hovered || (!over_window && open.contains(&i) && pointer.is_some_and(|p| v.rect.contains(p))));
        let scope =
            key_scope(ctx, self.ui_had_focus || self.keymap.open || self.content_wizard.open, view_hovered, |id| self.viewports.iter().any(|v| v.id == id));
        if scope == KeyScope::Ui {
            return;
        }

        // Mouse look flies with plain keys, which ToolSet::keys swallows, so its own keys are taken first.
        if self.viewports.iter().any(|v| v.mouse_look) {
            let toggled = commands::shortcuts(&self.state.prefs)
                .into_iter()
                .filter(|(_, a)| *a == Action::ToggleMouseLook)
                .any(|(s, _)| ctx.input_mut(|i| commands::consume_shortcut(i, &s)));
            if toggled || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.viewports.iter_mut().for_each(|v| v.mouse_look = false);
                return;
            }
        }

        if scope == KeyScope::Editor {
            // Tab belongs to the tools and shortcuts here. Left to egui it would also move the keyboard focus into a
            // panel, and every key after it would go there.
            if ctx.input(|i| i.key_pressed(egui::Key::Tab)) {
                ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            }

            // A face drag takes Tab with whatever modifiers its chord still holds, so neither Ctrl+Tab nor Shift+Tab
            // shortcuts fire on top of it.
            if ctx.input(|i| i.key_pressed(egui::Key::Tab)) && self.viewports.iter_mut().any(|v| v.cycle_face_drag(&mut self.state)) {
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { key: egui::Key::Tab, .. })));
                return;
            }

            // While a view flies with WASD, Q and E, ToolSet::keys swallows plain keys so no single key shortcut fires.
            self.tools.flying |= self.viewports.iter().any(|v| v.is_flying());
            if self.panels.uv.take_escape(ctx) || self.panels.logic.take_keys(ctx, &mut self.state) || self.tools.keys(ctx, &mut self.state) {
                return;
            }

            if ctx.input(|i| i.key_pressed(egui::Key::Escape) && i.modifiers.is_none()) && self.viewports.iter_mut().any(|v| v.cancel_drag(&mut self.state)) {
                ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                self.state.set_status(msg!("Cancelled"));
                return;
            }

            let events = ctx.input(|i| i.events.clone());
            for e in events {
                match e {
                    egui::Event::Copy => self.actions.push(Action::Copy),
                    egui::Event::Cut => self.actions.push(Action::Cut),
                    // Over the graph the pointer has no place in the world, the last one in a view would be far away.
                    egui::Event::Paste(text) if self.panels.logic.hovered() => self.actions.push(Action::PasteBeside(text)),
                    egui::Event::Paste(text) => self.actions.push(Action::Paste(text)),
                    _ => {}
                }
            }
        }

        let mut shortcuts = commands::shortcuts(&self.state.prefs);
        shortcuts.retain(|(_, action)| scope == KeyScope::Editor || matches!(action, Action::Save | Action::SaveAs | Action::Undo | Action::Redo));
        // Most specific modifier combinations first, so Ctrl+Shift+Z is not taken by Ctrl+Z.
        shortcuts.sort_by_key(|(s, _)| std::cmp::Reverse(s.modifiers.shift as u8 + s.modifiers.command as u8 + s.modifiers.alt as u8));
        for (shortcut, action) in shortcuts {
            if ctx.input_mut(|i| commands::consume_shortcut(i, &shortcut)) {
                self.actions.push(action);
            }
        }
    }

    /// Runs actions that need the app's viewports, tools or dialogs. Returns the actions left for `commands::execute`.
    pub(crate) fn run_app_action(&mut self, action: Action) -> Option<Action> {
        match action {
            Action::ShowCommandPalette => self.palette.toggle(),
            Action::ShowToolsPopup => self.palette.open_tools(),
            Action::ShowShapeDialog => self.shape_dialog.open = true,
            Action::ShowTrimDialog => self.trim_dialog.open = true,
            Action::ShowSweepDialog => self.sweep_dialog.open = true,
            Action::ShowArrayDialog => self.array_dialog.open = true,
            Action::ShowBevelDialog => self.bevel_dialog.open = true,
            Action::ShowRoofDialog => self.roof_dialog.open = true,
            Action::ShowAutoMaterialsDialog => self.auto_materials_dialog.open = true,
            Action::ShowTransformDialog => self.transform_dialog.toggle(),
            Action::TieToEntity => {
                if let Some(class) = commands::tie_to_entity_check(&mut self.state) {
                    self.palette.open_class_picker(&self.state, &class);
                }
            }
            Action::FlipHorizontal | Action::FlipVertical => {
                let view = self.view_to_maximize();
                let axis = self.viewports.get(view).map_or(0, |v| v.camera.flip_axis(action == Action::FlipHorizontal));
                return Some(Action::Flip { axis });
            }
            Action::ShowFindDialog => self.find_dialog.open = true,
            Action::ShowSplineDialog => self.spline_dialog.open = true,
            Action::ShowRandomFillDialog => self.fill_dialog.open = true,
            Action::ShowTerrainDialog => self.terrain_dialog.open = true,
            Action::ShowTerrain3DDialog if self.state.prefs.terrain3d => self.terrain3d_dialog.open(&self.state),
            Action::ShowTerrain3DDialog => self.state.set_status(msg!("Terrain3D is experimental, turn it on in File > Preferences")),
            Action::ExportGlb => self.export_dialog.open_for(crate::export3d::Format::Glb, &mut self.state),
            Action::ExportObj => self.export_dialog.open_for(crate::export3d::Format::Obj, &mut self.state),
            Action::BakeLighting => self.bake_dialog.open(&mut self.state),
            Action::ShowKeymap => self.keymap.open = true,
            Action::ShowScatterPanel => reveal_tab(&mut self.dock, Tab::Scatter, Tab::Inspector),
            Action::ShowLogicGraph => {
                if self.dock.find_tab(&Tab::Logic).is_some() {
                    show_tab(&mut self.dock, Tab::Logic);
                } else {
                    toggle_panel(&mut self.dock, Tab::Logic);
                }
            }
            Action::ShowLinkDialog => {
                self.link_dialog.open_for(&self.state);
                if !self.link_dialog.open {
                    self.state.set_status(msg!("Select exactly two entities to link"));
                }
            }
            Action::ShowReference => show_tab(&mut self.dock, Tab::Reference),
            Action::ShowPreferences => self.show_prefs = true,
            Action::CheckForUpdates => self.updater.check_from_menu(),
            Action::ShowProjectContent => self.content_wizard.open_from_menu(&mut self.state, None),
            Action::ShowAddonSetup => self.content_wizard.open_addon_from_menu(&mut self.state),
            Action::InstallNatureModels => self.content_wizard.open_from_menu(&mut self.state, Some(crate::content::Choice::Nature)),
            Action::ToggleMaximizeView => self.toggle_maximize(),
            Action::ToggleMouseLook => self.toggle_mouse_look(),
            Action::ViewLayout(n) => {
                self.maximized = None;
                let views: Vec<usize> = if n <= 1 { vec![self.view_to_maximize()] } else { (0..(n as usize).min(self.viewports.len())).collect() };
                set_views(&mut self.dock, &views);
            }
            Action::ToggleView(view) => self.toggle_view(view),
            Action::ShowUvEditor => open_panel(&mut self.dock, Tab::Uv),
            Action::Rename => {
                if self.state.doc.selection.nodes.len() == 1 {
                    open_panel(&mut self.dock, Tab::Outliner);
                }

                return Some(action);
            }
            Action::ExtrudeFaces => self.tools.extrude.start(&mut self.state),
            Action::MeshOp(op) => {
                if self.state.tool != ToolKind::Mesh {
                    self.state.tool = ToolKind::Mesh;
                    self.tools.sync(&self.state);
                }

                self.tools.mesh.prune(&self.state);
                if self.tools.mesh.selection.values().all(|s| s.is_empty()) && !matches!(op, MeshOp::ShadeSmooth | MeshOp::ShadeFlat) {
                    self.tools.mesh.select_all(&self.state);
                }

                self.tools.mesh.run(&mut self.state, op);
            }
            Action::ShowHotspotEditor => {
                let material = crate::texture_ops::target_faces(&self.state)
                    .first()
                    .and_then(|(id, f)| crate::texture_ops::face_info(&self.state.doc.map, *id, *f))
                    .map(|i| i.material)
                    .unwrap_or_else(|| self.state.current_material.clone());
                self.hotspot_editor.open_for(&material);
            }
            Action::EditHotspots(material) => self.hotspot_editor.open_for(&material),
            Action::CloseTab if self.state.doc.is_modified() => self.confirm_tab_close = true,
            Action::AlignTextureToView => {
                let cam = &self.viewports[0].camera;
                let (right, up) = (cam.right(), cam.up());
                let faces = crate::texture_ops::target_faces(&self.state);
                let n = crate::texture_ops::align_to_view(&mut self.state, &faces, right, up);
                self.state.set_status(msg_n!(n, "Aligned {n} face to the 3D view", "Aligned {n} faces to the 3D view"));
            }
            Action::MeshUv(kind) => {
                let cam = &self.viewports[0].camera;
                let view = (cam.right(), cam.up());
                let faces = crate::texture_ops::target_faces(&self.state);
                let n = crate::texture_ops::mesh_uv(&mut self.state, &faces, kind, view);
                self.state.set_status(if n == 0 {
                    msg!("Select mesh faces or meshes first")
                } else {
                    Msg {
                        en: msg_n!(n, "{kind} UVs on {n} mesh face", "{kind} UVs on {n} mesh faces", kind = kind.label()).en,
                        shown: tr_n!(n, "{kind} UVs on {n} mesh face", "{kind} UVs on {n} mesh faces", kind = tr(kind.label())),
                    }
                });
            }
            Action::StoreCamera(slot) => {
                let cam = &self.viewports[0].camera;
                let bookmark = td_doc::map::CameraBookmark { position: cam.position, yaw: cam.yaw, pitch: cam.pitch };
                self.state.doc.edit("Store Camera Bookmark", |m, _| m.editor.cameras.insert(slot, bookmark));
                self.state.set_status(msg!("Stored camera bookmark {slot}", slot));
            }
            Action::RecallCamera(slot) => match self.state.doc.map.editor.cameras.get(&slot).copied() {
                Some(b) => {
                    let cam = &mut self.viewports[0].camera;
                    cam.position = b.position;
                    cam.yaw = b.yaw;
                    cam.pitch = b.pitch;
                    self.state.set_status(msg!("Camera bookmark {slot}", slot));
                }
                None => {
                    let store = commands::shortcut_hint(&self.state.prefs, &Action::StoreCamera(slot));
                    self.state.set_status(match store {
                        Some(keys) => msg!("Camera bookmark {slot} is empty, {keys} stores it", slot, keys),
                        None => msg!("Camera bookmark {slot} is empty, View > Camera Bookmarks stores it", slot),
                    });
                }
            },
            other => return Some(other),
        }

        None
    }

    /// The shown view under the pointer, which is where a shortcut was pressed, else the one last clicked or
    /// scrolled in, else the first shown view, the 3D view when it is open.
    fn view_to_maximize(&self) -> usize {
        let open = open_views(&self.dock);
        self.view_under_pointer().or(open.contains(&self.active_view).then_some(self.active_view)).unwrap_or_else(|| open.iter().copied().min().unwrap_or(0))
    }

    fn view_under_pointer(&self) -> Option<usize> {
        // A key pressed in the frame the pointer arrives comes before the view has seen it hover.
        let under = |v: &crate::viewport::Viewport| under_pointer(v.hovered, v.rect, self.pointer, self.pointer_over_window);
        open_views(&self.dock).into_iter().find(|i| self.viewports.get(*i).is_some_and(under))
    }

    /// Ends the selection box and mouse look once the keymap preset changed, by any of the Preferences, the Keyboard
    /// Shortcuts window, the first start card or MCP. The keys that would end them may not exist in the new preset.
    pub(crate) fn settle_keymap_change(&mut self) {
        if self.keymap_seen == self.state.prefs.keymap_preset {
            return;
        }

        self.keymap_seen.clone_from(&self.state.prefs.keymap_preset);
        self.state.drop_selection_box();
        if self.viewports.iter().any(|v| v.mouse_look) {
            self.viewports.iter_mut().for_each(|v| v.mouse_look = false);
            self.state.clear_status();
        }
    }

    /// Starts mouse look in the 3D view under the pointer, or the shown 3D view when the pointer is on no view, as from
    /// a menu. Ends it when it runs.
    fn toggle_mouse_look(&mut self) {
        if self.viewports.iter().any(|v| v.mouse_look) {
            self.viewports.iter_mut().for_each(|v| v.mouse_look = false);
            return;
        }

        let shown_3d = || self.viewports.iter().position(|v| !v.kind().is_2d()).filter(|i| tab_shown(&self.dock, &Tab::View(*i)));
        match self.view_under_pointer().or_else(shown_3d) {
            Some(i) if !self.viewports[i].kind().is_2d() => {
                self.viewports[i].start_mouse_look();
                self.state.set_status(msg!("Mouse look: move the mouse to look, WASD flies, Esc or a click stops"));
            }
            _ => self.state.fail_status(msg!("Mouse look works in the 3D view")),
        }
    }

    /// Keeps the cursor of a running mouse look hidden in the middle of its view, ends the look when the window loses
    /// focus or the view goes away, and puts the cursor back where it was afterwards. An offscreen editor leaves the
    /// system cursor alone.
    fn drive_mouse_look(&mut self, ctx: &egui::Context) {
        let unfocused = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false))));
        for (i, v) in self.viewports.iter_mut().enumerate() {
            if v.mouse_look && (unfocused || !tab_shown(&self.dock, &Tab::View(i))) {
                v.mouse_look = false;
            }
        }

        let center = self.viewports.iter().find(|v| v.mouse_look).map(|v| v.rect.center());
        match (center, self.mouse_look.is_some()) {
            (Some(center), started) => {
                if !started {
                    self.mouse_look = Some(MouseLook { from: self.pointer, cursor: self.pointer });
                    if !self.offscreen {
                        ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(egui::viewport::CursorGrab::Confined));
                    }
                }

                ctx.set_cursor_icon(egui::CursorIcon::None);
                // Where the window cannot confine the cursor, this keeps it from wandering out of the window.
                let cursor = self.mouse_look.as_ref().and_then(|m| m.cursor);
                if !self.offscreen && cursor.is_none_or(|p| p.distance(center) > 1.0) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CursorPosition(center));
                }
            }
            (None, true) => {
                let from = self.mouse_look.take().and_then(|m| m.from);
                if !self.offscreen {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(egui::viewport::CursorGrab::None));
                    if let Some(from) = from {
                        ctx.send_viewport_cmd(egui::ViewportCommand::CursorPosition(from));
                    }
                }

                self.state.set_status(msg!("Mouse look off"));
            }
            (None, false) => {}
        }
    }

    /// While mouse look runs the UI sees the pointer stay where the look started and gets no buttons. winit on Windows
    /// holds a hidden grabbed cursor in the middle of the window, which may lie over another view or a panel. A press
    /// ends the look and is held back with its release.
    fn hold_pointer_in_mouse_look(&mut self, raw: &mut egui::RawInput) {
        let looking = self.viewports.iter().any(|v| v.mouse_look);
        let (mut cursor, mut ended, held) = (None, false, &mut self.held_presses);
        raw.events.retain(|e| match e {
            egui::Event::PointerMoved(p) if looking => {
                cursor = Some(*p);
                false
            }
            egui::Event::PointerButton { pressed: true, .. } if looking || *held > 0 => {
                ended |= looking;
                *held += 1;
                false
            }
            egui::Event::PointerButton { pressed: false, .. } if *held > 0 => {
                *held -= 1;
                false
            }
            egui::Event::WindowFocused(false) => {
                *held = 0;
                true
            }
            _ => true,
        });

        if let Some(look) = self.mouse_look.as_mut()
            && cursor.is_some()
        {
            look.cursor = cursor;
        }

        if ended {
            self.viewports.iter_mut().for_each(|v| v.mouse_look = false);
        }
    }

    fn toggle_maximize(&mut self) {
        if let Some(saved) = self.maximized.take() {
            self.dock = saved;
            return;
        }

        if open_views(&self.dock).len() < 2 {
            self.state.set_status(msg!("Only one view is shown, View > Views brings the others back"));
            return;
        }

        let view = self.view_to_maximize();
        self.maximized = Some(self.dock.clone());
        set_views(&mut self.dock, &[view]);
    }

    fn toggle_view(&mut self, view: usize) {
        let mut open = open_views(&self.dock);
        // With one view shown, naming another one swaps it in, the way a single pane is used.
        if open.len() == 1 && !open.contains(&view) && view < self.viewports.len() {
            set_views(&mut self.dock, &[view]);
            self.active_view = view;
            return;
        }

        self.maximized = None;
        if open.contains(&view) {
            if open.len() == 1 {
                self.state.set_status(msg!("The last view stays open"));
            } else if let Some(path) = self.dock.find_tab(&Tab::View(view)) {
                self.dock.remove_tab(path);
            }
        } else if view < self.viewports.len() {
            open.push(view);
            open.sort_unstable();
            set_views(&mut self.dock, &open);
        }
    }

    fn menu_bar(&mut self, ui: &mut Ui) {
        use crate::entity_wizards::{DoorKind, HingeSide, SlideDirection};
        let mut m = MenuCx { ctx: ui.ctx().clone(), shortcuts: commands::shortcuts(&self.state.prefs), actions: &mut self.actions };
        let logo = self.logo.clone();
        egui::MenuBar::new().ui(ui, |ui| {
            // Product logo, scaled down to sit alongside the menus, with a left gutter so it does not
            // jam against the window edge and read as off-centre.
            ui.add_space(6.0);
            let logo_size = egui::Vec2::splat(icons::SMALL + 6.0);
            ui.add(egui::Image::new(&logo).fit_to_exact_size(logo_size)).on_hover_text(tr("TrenchDot"));
            ui.add_space(6.0);
            menu(ui, en!("File"), |ui| {
                ui.set_min_width(MENU_WIDTH);
                m.item(ui, Some(icons::NEW), en!("New Map"), Action::NewMap);
                m.item(ui, Some(icons::OPEN), en!("Open Map…"), Action::OpenMap);
                sub_menu(ui, Some(icons::RECENT), en!("Open Recent"), |ui| {
                    let recent = self.state.prefs.recent_files.clone();
                    if recent.is_empty() {
                        empty_hint(ui, tr("No recent maps"));
                    }

                    let autosaves: Vec<std::path::PathBuf> = self.state.recoverable_autosaves().into_iter().take(8).collect();
                    let first_autosave = recent.len();
                    for (i, path) in recent.into_iter().chain(autosaves).enumerate() {
                        if i == first_autosave {
                            ui.separator();
                            empty_hint(ui, tr("Autosaved untitled maps"));
                        }

                        if ui.button(path.display().to_string()).clicked() {
                            if let Err(e) = commands::open_map_in_tab(&mut self.state, &path) {
                                self.state.set_status(msg!("Open failed: {e}", e));
                            }

                            self.project_generation += 1;
                            ui.close();
                        }
                    }
                });
                sub_menu(ui, None, en!("Maps in Project"), |ui| {
                    let root = self.state.game.project_root.clone();
                    let maps = self.project_maps.get(ui.ctx(), root.as_deref());
                    crate::welcome::maps_menu(ui, root.as_deref(), maps, m.actions);
                });
                ui.separator();
                m.item(ui, Some(icons::SAVE), en!("Save"), Action::Save);
                m.item(ui, None, en!("Save As…"), Action::SaveAs);
                ui.separator();
                sub_menu(ui, None, en!("Tabs"), |ui| {
                    m.item(ui, Some(icons::PLUS), en!("New Tab"), Action::NewTab);
                    m.item(ui, None, en!("Next Tab"), Action::NextTab);
                    m.item(ui, None, en!("Close Tab"), Action::CloseTab);
                });
                sub_menu(ui, Some(icons::IMPORT), en!("Import"), |ui| {
                    m.item(ui, None, en!(".map (TrenchBroom, Quake)…"), Action::ImportQuakeMap);
                    m.item(ui, None, en!(".vmf (Hammer)…"), Action::ImportVmf);
                    m.item(ui, None, en!("Convert Textures (VTF/VMT, WAD, WAL)…"), Action::ConvertTextures);
                    ui.separator();
                    m.item(ui, None, en!("Model Prop (.bbmodel, .glb)…"), Action::ImportModel(ModelImport::Prop));
                    m.item(ui, None, en!("Blockbench Model as Mesh…"), Action::ImportModel(ModelImport::Mesh));
                    m.item(ui, None, en!("Blockbench Model as Brushes…"), Action::ImportModel(ModelImport::Brushes));
                });
                sub_menu(ui, Some(icons::EXPORT), en!("Export"), |ui| {
                    m.item(ui, None, en!(".map (Valve 220)…"), Action::ExportQuakeMap);
                    m.item(ui, None, en!(".map, cordon only…"), Action::ExportQuakeMapCordon);
                    ui.separator();
                    m.item(ui, None, en!("glTF Binary (.glb) for Blender and other 3D tools…"), Action::ExportGlb);
                    m.item(ui, None, en!("Wavefront OBJ (.obj)…"), Action::ExportObj);
                });
                ui.separator();
                m.item(ui, Some(icons::SETTINGS), en!("Preferences…"), Action::ShowPreferences);
            });
            menu(ui, en!("Edit"), |ui| {
                ui.set_min_width(MENU_WIDTH);
                m.item(ui, Some(icons::UNDO), en!("Undo"), Action::Undo);
                m.item(ui, Some(icons::REDO), en!("Redo"), Action::Redo);
                ui.separator();
                m.item_keys(ui, None, en!("Cut"), "Ctrl+X", Action::Cut);
                m.item_keys(ui, Some(icons::COPY), en!("Copy"), "Ctrl+C", Action::Copy);
                if ui.add(menu_button(Some(icons::PASTE), tr("Paste"), Some("Ctrl+V".into()))).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                    ui.close();
                }

                m.item(ui, None, en!("Duplicate"), Action::Duplicate);
                m.item(ui, None, en!("Array Copies…"), Action::ShowArrayDialog);
                m.item(ui, None, en!("Rename"), Action::Rename);
                m.item(ui, Some(icons::DELETE), en!("Delete"), Action::Delete);
                ui.separator();
                m.item_keys(ui, None, en!("Find and Replace…"), "Ctrl+F", Action::ShowFindDialog);
                sub_menu(ui, Some(icons::SELECT), en!("Select"), |ui| {
                    m.item(ui, None, en!("All"), Action::SelectAll);
                    m.item(ui, None, en!("None"), Action::SelectNone);
                    m.item(ui, None, en!("Inverse"), Action::SelectInverse);
                    m.item(ui, None, en!("Brush Faces"), Action::SelectBrushFaces);
                    ui.separator();
                    m.toggle(ui, en!("Box Select"), self.state.prefs.box_select, Action::ToggleBoxSelect);
                    m.toggle(ui, en!("X-Ray"), self.state.prefs.box_xray, Action::ToggleXray);
                    ui.separator();
                    m.item(ui, None, en!("Touching"), Action::SelectTouching);
                    m.item(ui, None, en!("Inside"), Action::SelectInside);
                    m.item(ui, None, en!("Siblings"), Action::SelectSiblings);
                    m.item(ui, None, en!("Same Material"), Action::SelectSameMaterial);
                });
                sub_menu(ui, Some(icons::GROUP), en!("Groups"), |ui| groups_menu(ui, &mut m, &mut self.state));
                sub_menu(ui, Some(icons::INSTANCE), en!("Prefabs"), |ui| {
                    m.item(ui, None, en!("Create from Selection…"), Action::CreatePrefab);
                    m.item(ui, None, en!("Insert Prefab…"), Action::InsertPrefab);
                    ui.separator();
                    m.item(ui, None, en!("Open Prefab"), Action::OpenPrefab);
                    m.item(ui, None, en!("Explode Instance"), Action::ExplodeInstances);
                });
                sub_menu(ui, Some(icons::LAYER), en!("Layers"), |ui| {
                    m.item(ui, Some(icons::PLUS), en!("Add Layer"), Action::AddLayer);
                    ui.separator();
                    for layer in self.state.doc.map.layers.clone() {
                        if let Some(name) = self.state.doc.map.get(layer).map(|n| n.name()) {
                            m.item(ui, None, &msg!("Move Selection to {name}", name), Action::MoveToLayer(layer));
                        }
                    }
                });
                ui.separator();
                sub_menu(ui, Some(icons::EYE), en!("Hide and Lock"), |ui| {
                    m.item(ui, Some(icons::EYE_OFF), en!("Hide Selected"), Action::HideSelected);
                    m.item(ui, None, en!("Isolate Selected"), Action::IsolateSelected);
                    m.item(ui, Some(icons::EYE), en!("Show All"), Action::UnhideAll);
                    ui.separator();
                    m.item(ui, Some(icons::LOCK), en!("Lock Selected"), Action::LockSelected);
                    m.item(ui, Some(icons::UNLOCK), en!("Unlock All"), Action::UnlockAll);
                });
                m.item(ui, None, en!("Repeat Last"), Action::RepeatLast);
            });
            menu(ui, en!("Brush"), |ui| {
                ui.set_min_width(MENU_WIDTH);
                m.item(ui, Some(icons::SHAPES), en!("Shape Generator…"), Action::ShowShapeDialog);
                m.item(ui, None, en!("Add Trim…"), Action::ShowTrimDialog);
                m.item(ui, None, en!("Bevel Edges…"), Action::ShowBevelDialog);
                m.item(ui, None, en!("Add Roof…"), Action::ShowRoofDialog);
                m.item(ui, None, en!("Bridge Faces"), Action::BridgeFaces);
                m.item(ui, None, en!("Sweep Faces…"), Action::ShowSweepDialog);
                m.item(ui, None, en!("Place Along Path…"), Action::ShowSplineDialog);
                m.item(ui, None, en!("Random Fill…"), Action::ShowRandomFillDialog);
                m.item(ui, Some(icons::BRUSH), en!("Box from Last Bounds"), Action::CreateBrushFromBounds);
                ui.separator();
                sub_menu(ui, Some(icons::CSG_SUBTRACT), en!("CSG"), |ui| {
                    m.item(ui, Some(icons::CSG_SUBTRACT), en!("Subtract"), Action::CsgSubtract);
                    ui.horizontal(|ui| {
                        ui.add_space(icons::SMALL + ui.spacing().item_spacing.x);
                        let mut keep = self.state.carve_material == td_geom::csg::CarveMaterial::Target;
                        if ui
                            .checkbox(&mut keep, tr("Carved faces keep the target's material"))
                            .on_hover_text(tr("Off: the cut faces take the cutter's material"))
                            .changed()
                        {
                            self.state.carve_material = if keep { td_geom::csg::CarveMaterial::Target } else { td_geom::csg::CarveMaterial::Cutter };
                        }
                    });
                    m.item(ui, Some(icons::CSG_MERGE), en!("Convex Merge"), Action::CsgMerge);
                    m.item(ui, Some(icons::CSG_INTERSECT), en!("Intersect"), Action::CsgIntersect);
                    ui.separator();
                    m.item(ui, Some(icons::CSG_HOLLOW), en!("Hollow"), Action::CsgHollow);
                    ui.horizontal(|ui| {
                        ui.add_space(icons::SMALL + ui.spacing().item_spacing.x);
                        ui.label(tr("Wall thickness"));
                        ui.add(egui::DragValue::new(&mut self.state.hollow_thickness).range(0.125..=1024.0).suffix(" u"));
                    });
                });
                sub_menu(ui, Some(icons::ROTATE), en!("Transform"), |ui| {
                    for axis in 0..3 {
                        let a = commands::axis_name(axis);
                        m.item(ui, None, &msg!("Rotate {a} +90°", a), Action::Rotate { axis, degrees: 90.0 });
                        m.item(ui, None, &msg!("Rotate {a} -90°", a), Action::Rotate { axis, degrees: -90.0 });
                    }

                    ui.separator();
                    m.item(ui, None, en!("Transform Selection…"), Action::ShowTransformDialog);
                    m.item(ui, None, en!("Flip Horizontal"), Action::FlipHorizontal);
                    m.item(ui, None, en!("Flip Vertical"), Action::FlipVertical);
                    for axis in 0..3 {
                        m.item(ui, None, &msg!("Flip {axis}", axis = commands::axis_name(axis)), Action::Flip { axis });
                    }

                    ui.separator();
                    sub_menu(ui, None, en!("Align"), |ui| {
                        for axis in 0..3 {
                            let a = commands::axis_name(axis);
                            m.item(ui, None, &msg!("Align {axis} Min", axis = a), Action::Align { axis, to: td_doc::ops::AlignTo::Min });
                            m.item(ui, None, &msg!("Align {axis} Center", axis = a), Action::Align { axis, to: td_doc::ops::AlignTo::Center });
                            m.item(ui, None, &msg!("Align {axis} Max", axis = a), Action::Align { axis, to: td_doc::ops::AlignTo::Max });
                        }
                    });
                    sub_menu(ui, None, en!("Distribute"), |ui| {
                        for axis in 0..3 {
                            m.item(ui, None, &msg!("Distribute {axis}", axis = commands::axis_name(axis)), Action::Distribute { axis });
                        }
                    });
                    m.item(ui, None, en!("Drop to Floor"), Action::DropToFloor);
                    m.item(ui, None, en!("Snap to Wall"), Action::SnapToWall);

                    ui.separator();
                    sub_menu(ui, None, en!("Nudge by Grid"), |ui| {
                        for axis in 0..3 {
                            for sign in [1.0, -1.0] {
                                let mut offset = td_core::DVec3::ZERO;
                                offset[axis] = sign * self.state.grid;
                                let label = format!("{}{}", if sign > 0.0 { "+" } else { "-" }, commands::axis_name(axis));
                                m.item(ui, None, &Msg::from(label), Action::Nudge(offset));
                            }
                        }
                    });
                    m.item(ui, Some(icons::GRID), en!("Snap Vertices to Grid"), Action::SnapVertices);
                });
                sub_menu(ui, Some(icons::TERRAIN), en!("Displacement"), |ui| {
                    for power in [2u8, 3, 4] {
                        let size = (1 << power) + 1;
                        m.item(ui, None, &msg!("Create, Power {power} ({size}x{size})", power, size), Action::CreateDisplacement(power));
                    }

                    ui.separator();
                    m.item(ui, None, en!("Sew Displacements"), Action::SewDisplacements);
                    m.item(ui, None, en!("Remove Displacement"), Action::RemoveDisplacement);
                });
                ui.separator();
                let has_brushes = !td_doc::ops::brush_entity_geometry(&self.state.doc.map, &self.state.doc.selection).is_empty();
                ui.add_enabled_ui(has_brushes, |ui| {
                    sub_menu(ui, Some(icons::ENTITY), en!("Brush Entity"), |ui| {
                        let defs: Vec<(String, String)> = self.state.game.solid_entities().map(|d| (d.classname.clone(), d.description.clone())).collect();
                        if defs.is_empty() {
                            empty_hint(ui, tr("No brush entities, open a Godot project"));
                        }

                        for (class, description) in defs {
                            let resp = ui.add(menu_button(None, &class, None));
                            if resp.clicked() {
                                m.actions.push(Action::CreateBrushEntity(class));
                                ui.close();
                            } else if !description.is_empty() {
                                resp.on_hover_text(description);
                            }
                        }
                    });
                });
                m.item(ui, None, en!("Tie to Entity"), Action::TieToEntity);
                m.item(ui, None, en!("Move Brushes to World"), Action::MoveToWorld);
            });
            menu(ui, en!("Mesh"), |ui| {
                ui.set_min_width(MENU_WIDTH);
                m.item(ui, Some(icons::MESH), en!("Edit Mesh"), Action::EditMesh);
                ui.separator();
                m.item(ui, None, en!("Convert Brushes to Mesh"), Action::ConvertToMesh);
                m.item(ui, None, en!("Convert Meshes to Brushes"), Action::ConvertToBrushes);
                m.item(ui, None, en!("Join Meshes"), Action::JoinMeshes);
                ui.separator();
                for (label, ops) in MESH_OP_GROUPS {
                    sub_menu(ui, None, label, |ui| {
                        for op in ops {
                            m.item(ui, None, op.label(), Action::MeshOp(*op));
                        }
                    });
                }
            });
            menu(ui, en!("Texture"), |ui| {
                ui.set_min_width(MENU_WIDTH);
                m.item(ui, Some(icons::TEXTURE), en!("Texture Tool"), Action::SetTool(ToolKind::Texture));
                m.item(ui, None, en!("UV Editor"), Action::ShowUvEditor);
                m.item(ui, None, en!("Hotspot Editor…"), Action::ShowHotspotEditor);
                m.item(ui, None, en!("Auto Materials…"), Action::ShowAutoMaterialsDialog);
                ui.separator();
                m.toggle(ui, en!("UV Lock"), self.state.uv_lock, Action::ToggleUvLock);
                ui.separator();
                sub_menu(ui, None, en!("Justify"), |ui| {
                    for j in td_geom::Justify::ALL {
                        m.item(ui, None, j.label(), Action::Justify(j));
                    }

                    ui.separator();
                    m.toggle(ui, en!("Treat as One"), self.state.treat_as_one, Action::ToggleTreatAsOne);
                });
                sub_menu(ui, None, en!("Alignment"), |ui| {
                    m.item(ui, Some(icons::FOCUS), en!("Align to 3D View"), Action::AlignTextureToView);
                    m.item(ui, None, en!("Reset Alignment"), Action::ResetTexture);
                    ui.separator();
                    m.item(ui, Some(icons::COPY), en!("Copy Material and Alignment"), Action::CopyAlignment);
                    m.item(ui, Some(icons::PASTE), en!("Paste Alignment"), Action::PasteAlignment);
                });
                sub_menu(ui, None, en!("Texel Density"), |ui| {
                    for d in [0.125, 0.25, 0.5, 1.0, 2.0, 4.0] {
                        m.item(ui, None, &msg!("{d} units per pixel", d), Action::TexelDensity(d));
                    }
                });
                sub_menu(ui, None, en!("Mesh UVs"), |ui| {
                    for k in crate::texture_ops::MeshUvKind::ALL {
                        m.item(ui, None, k.label(), Action::MeshUv(k));
                    }
                });
                m.item(ui, None, en!("Hotspot Fit"), Action::HotspotTexture);
            });
            menu(ui, en!("Terrain"), |ui| {
                ui.set_min_width(MENU_WIDTH);
                m.item(ui, Some(icons::TERRAIN), en!("Create Terrain…"), Action::ShowTerrainDialog);
                if self.state.prefs.terrain3d {
                    m.item(ui, Some(icons::TERRAIN), en!("Link Terrain3D…"), Action::ShowTerrain3DDialog);
                }

                let linked = self.state.doc.map.has_terrain3d();
                m.item_enabled(ui, None, en!("Send Terrain3D to Godot"), Action::SendTerrain3D, linked, tr("The map links no Terrain3D"));
                ui.separator();
                sub_menu(ui, Some(icons::SCULPT), en!("Sculpt"), |ui| {
                    m.item(ui, Some(icons::SCULPT), en!("Sculpt Tool"), Action::SetTool(ToolKind::Sculpt));
                    ui.separator();
                    m.item(ui, None, en!("Flatten"), Action::TerrainFlatten);
                });
                sub_menu(ui, Some(icons::BLEND), en!("Blend"), |ui| {
                    m.item(ui, Some(icons::BLEND), en!("Blend Tool"), Action::SetTool(ToolKind::Blend));
                    ui.separator();
                    m.item(ui, None, en!("Auto Paint Layers"), Action::TerrainAutoPaint);
                    crate::dialogs::auto_paint_base_ui(ui, &mut self.state.auto_paint_base);
                    ui.separator();
                    m.item(ui, None, en!("Set Blend Material (current)"), Action::SetBlendMaterial);
                    m.item(ui, None, en!("Clear Blend Material"), Action::ClearBlendMaterial);
                });
                sub_menu(ui, Some(icons::SCATTER), en!("Scatter"), |ui| {
                    m.item(ui, Some(icons::SCATTER), en!("Scatter Tool"), Action::SetTool(ToolKind::Scatter));
                    m.item(ui, None, en!("Scatter Panel"), Action::ShowScatterPanel);
                    ui.separator();
                    m.item(ui, Some(icons::PLUS), en!("New Empty Scatter Set"), Action::NewScatterSet);
                    sub_menu(ui, None, en!("New Set from Preset"), |ui| {
                        for preset in td_doc::scatter::PRESETS {
                            m.item(ui, None, preset, Action::ScatterPreset(preset.to_string()));
                        }
                    });
                    m.item(ui, None, en!("Fill Scatter Targets"), Action::ScatterFill);
                    m.item(ui, None, en!("Scatter Sets to Entities"), Action::ScatterToEntities);
                    ui.separator();
                    m.item(ui, None, en!("Install Nature Models…"), Action::InstallNatureModels);
                });
            });
            menu(ui, en!("Gameplay"), |ui| {
                ui.set_min_width(MENU_WIDTH);
                let game = &self.state.game;
                let pack = &self.state.gameplay_pack;
                if !pack.installed && game.entity("func_door").is_none() {
                    empty_hint(ui, tr("Doors, triggers and logic need the pack"));
                    m.item(ui, Some(icons::PLUS), en!("Install Gameplay Entities"), Action::InstallGameplayEntities);
                    ui.separator();
                } else if pack.update() {
                    let files = pack.changes;
                    m.item(
                        ui,
                        None,
                        &msg_n!(files, "Update Gameplay Entities ({n} file)", "Update Gameplay Entities ({n} files)"),
                        Action::InstallGameplayEntities,
                    );
                    ui.separator();
                }

                sub_menu(ui, Some(icons::DOOR), en!("Doors and Movers"), |ui| {
                    empty_hint(ui, tr("From the selected brushes"));
                    let hinged = |side| DoorKind::Hinged { side, angle: 95.0 };
                    let sliding = |direction| DoorKind::Sliding { direction, lip: 4.0 };
                    m.item(ui, None, en!("Hinged Door, left hinge"), Action::MakeDoor { kind: hinged(HingeSide::Left), trigger: true });
                    m.item(ui, None, en!("Hinged Door, right hinge"), Action::MakeDoor { kind: hinged(HingeSide::Right), trigger: true });
                    m.item(ui, None, en!("Sliding Door, up"), Action::MakeDoor { kind: sliding(SlideDirection::Up), trigger: true });
                    m.item(ui, None, en!("Sliding Door, sideways"), Action::MakeDoor { kind: sliding(SlideDirection::Left), trigger: true });
                    ui.separator();
                    m.item(ui, None, en!("Lift, Moving Platform"), Action::MakePlatform);
                });
                sub_menu(ui, Some(icons::VOLUME), en!("Triggers"), |ui| {
                    m.item(ui, Some(icons::VOLUME), en!("Volume Tool"), Action::SetTool(ToolKind::Volume));
                    ui.separator();
                    empty_hint(ui, tr("Around the selection"));
                    for class in crate::volume_tool::VOLUME_CLASSES {
                        m.item(ui, None, class, Action::VolumeAroundSelection(class.to_string()));
                    }
                });
                sub_menu(ui, Some(icons::LINK), en!("Logic"), |ui| {
                    m.item(ui, Some(icons::LINK), en!("Link Two Selected Entities…"), Action::ShowLinkDialog);
                    m.item(ui, None, en!("Logic Graph"), Action::ShowLogicGraph);
                    ui.separator();
                    empty_hint(ui, tr("Place at the cursor"));
                    m.point_entities(
                        ui,
                        game,
                        &[
                            "logic_relay",
                            "logic_timer",
                            "logic_counter",
                            "logic_sequence",
                            "logic_branch",
                            "logic_gate",
                            "logic_random",
                            "logic_case",
                            "logic_flipflop",
                            "math_value",
                            "math_calc",
                            "math_compare",
                            "logic_call",
                            "logic_script",
                            "logic_animate",
                            "logic_auto",
                            "logic_debug",
                        ],
                    );
                });
                sub_menu(ui, Some(icons::ENTITY), en!("Spawning"), |ui| {
                    empty_hint(ui, tr("Place at the cursor"));
                    m.point_entities(ui, game, &["info_spawner", "info_teleport_destination"]);
                });
                sub_menu(ui, Some(icons::PATH), en!("Paths"), |ui| {
                    m.item(ui, Some(icons::PATH), en!("Path Tool"), Action::SetTool(ToolKind::Path));
                    ui.separator();
                    empty_hint(ui, tr("Place at the cursor"));
                    m.point_entities(ui, game, &["path_corner"]);
                });
            });
            menu(ui, en!("Tools"), |ui| {
                ui.set_min_width(MENU_WIDTH);
                for (i, group) in tools::FAMILIES.iter().flat_map(|family| family.iter()).enumerate() {
                    if i > 0 {
                        ui.separator();
                    }

                    for t in group.iter().copied() {
                        let shortcut = m.shortcut(&Action::SetTool(t));
                        let button = menu_choice(ui, Some(icons::tool(t)), &trf!("{tool} Tool", tool = tr(t.label())), shortcut, self.state.tool == t);
                        let response = ui.add(button);
                        help::register(&response, Topic::Tool(t));
                        if response.on_hover_text(help::tooltip(ui, panels::tool_help(t, &self.state.prefs.keymap_preset), help::F1_HINT)).clicked() {
                            m.actions.push(Action::SetTool(t));
                            ui.close();
                        }
                    }
                }
            });
            menu(ui, en!("View"), |ui| {
                ui.set_min_width(MENU_WIDTH);
                m.item(ui, Some(icons::FOCUS), en!("Focus Selection"), Action::FocusSelection);
                m.toggle(ui, en!("Transform Gizmo"), self.state.prefs.transform_gizmo, Action::ToggleTransformGizmo);
                m.toggle(ui, en!("Godot Overlays"), self.state.prefs.godot_overlays, Action::ToggleGodotOverlays);
                if self.state.prefs.terrain3d || self.state.doc.map.has_terrain3d() {
                    sub_menu(ui, None, en!("Terrain3D"), |ui| {
                        let no_textures = self.state.terrain3d_without_textures();
                        let p = &mut self.state.prefs;
                        let textures_tip = if no_textures {
                            tr("This Terrain3D has no textures, give its Terrain3DAssets textures in Godot")
                        } else {
                            tr("Off draws each texture as its average color")
                        };
                        let rows = [
                            (en!("Textures"), &mut p.terrain3d_textures, textures_tip),
                            (en!("World Background"), &mut p.terrain3d_background, tr("The hills or flat ground Terrain3D draws past its regions")),
                            (en!("Water"), &mut p.terrain3d_water, tr("The ocean of a Terrain3D node")),
                        ];
                        for (label, on, tip) in rows {
                            let (_, shown) = label.parts();
                            let response = ui.add(menu_button(on.then_some(icons::CHECK), shown, None)).on_hover_text(tip);
                            if response.clicked() {
                                *on = !*on;
                                ui.close();
                            }
                        }
                    });
                }

                m.toggle(ui, en!("Preview void culling"), self.state.prefs.preview_void_cull, Action::ToggleVoidPreview);
                m.toggle(ui, en!("Terrain Level of Detail"), self.state.prefs.terrain_lod, Action::ToggleTerrainLod);
                sub_menu(ui, None, en!("Walkable Area"), |ui| {
                    m.toggle(ui, en!("Show Walkable Area"), self.state.walkable.on, Action::ToggleWalkable);
                    ui.separator();
                    let a = &mut self.state.prefs.walk_agent;
                    egui::Grid::new("walk_agent").num_columns(2).show(ui, |ui| {
                        for (label, value, range, unit) in [
                            (en!("Radius"), &mut a.radius, 0.05..=10.0, " m"),
                            (en!("Height"), &mut a.height, 0.2..=20.0, " m"),
                            (en!("Max climb"), &mut a.max_climb, 0.0..=10.0, " m"),
                            (en!("Max slope"), &mut a.max_slope, 0.0..=89.0, "°"),
                        ] {
                            ui.label(tr(label));
                            ui.add(egui::DragValue::new(value).range(range).speed(0.05).suffix(unit));
                            ui.end_row();
                        }
                    });
                    ui.separator();
                    empty_hint(ui, &self.state.walkable.describe());
                });
                ui.separator();
                sub_menu(ui, None, en!("Views"), |ui| {
                    let open = open_views(&self.dock);
                    for (i, vp) in self.viewports.iter().enumerate() {
                        m.toggle(ui, vp.kind().label(), open.contains(&i), Action::ToggleView(i));
                    }

                    ui.separator();
                    for (n, label) in [(1u8, en!("Single View")), (2, en!("Two Views")), (4, en!("Four Views"))] {
                        let current = self.maximized.is_none() && open.len() == n as usize;
                        if ui.add(menu_button(current.then_some(icons::CHECK), tr(label), m.shortcut(&Action::ViewLayout(n)))).clicked() {
                            m.actions.push(Action::ViewLayout(n));
                            ui.close();
                        }
                    }

                    ui.separator();
                    m.toggle(ui, en!("Maximize View"), self.maximized.is_some(), Action::ToggleMaximizeView);
                    m.toggle(ui, en!("Mouse Look"), self.viewports.iter().any(|v| v.mouse_look), Action::ToggleMouseLook);
                });
                sub_menu(ui, Some(icons::shade(self.state.prefs.shade)), en!("Shading"), |ui| {
                    for s in Shade::ALL {
                        let shortcut = m.shortcut(&Action::SetShade(s));
                        if ui.add(menu_choice(ui, Some(icons::shade(s)), tr(s.title()), shortcut, self.state.prefs.shade == s)).clicked() {
                            m.actions.push(Action::SetShade(s));
                            ui.close();
                        }
                    }

                    ui.separator();
                    m.item(ui, None, en!("Cycle Shading"), Action::ToggleTextured);
                    sub_menu(ui, None, en!("Baked View"), |ui| {
                        for v in crate::bake::View::ALL {
                            let current = self.state.prefs.shade == Shade::Baked && self.state.prefs.bake_view == v;
                            if ui.add(menu_button(current.then_some(icons::CHECK), tr(v.label()), m.shortcut(&Action::SetBakeView(v)))).clicked() {
                                m.actions.push(Action::SetBakeView(v));
                                ui.close();
                            }
                        }
                    });
                });
                sub_menu(ui, Some(icons::GRID), en!("Grid"), |ui| {
                    m.item(ui, None, en!("Larger Grid"), Action::GridUp);
                    m.item(ui, None, en!("Smaller Grid"), Action::GridDown);
                    ui.separator();
                    m.toggle(ui, en!("Snap to Grid"), self.state.snap, Action::ToggleSnap);
                });
                sub_menu(ui, None, en!("Interface Scale"), |ui| {
                    m.item(ui, None, en!("Increase"), Action::UiScaleUp);
                    m.item(ui, None, en!("Decrease"), Action::UiScaleDown);
                    m.item(ui, None, en!("Reset"), Action::UiScaleReset);
                    ui.separator();
                    for scale in UI_SCALE_PRESETS {
                        let current = (self.state.prefs.ui_scale - scale).abs() < 0.001;
                        if ui.add(menu_button(current.then_some(icons::CHECK), &format!("{:.0}%", scale * 100.0), None)).clicked() {
                            self.state.prefs.ui_scale = scale;
                            ui.close();
                        }
                    }
                });
                sub_menu(ui, None, en!("Theme"), |ui| {
                    for t in crate::state::UiTheme::ALL {
                        let button = menu_choice(ui, None, tr(t.label()), m.shortcut(&Action::SetTheme(t)), self.state.prefs.theme == t);
                        if ui.add(button).clicked() {
                            m.actions.push(Action::SetTheme(t));
                            ui.close();
                        }
                    }
                });
                sub_menu(ui, None, en!("Cordon"), |ui| {
                    m.item(ui, None, en!("Set Cordon from Selection"), Action::SetCordonFromSelection);
                    m.toggle(ui, en!("Cordon Enabled"), self.state.doc.map.editor.cordon_enabled, Action::ToggleCordon);
                    m.item(ui, None, en!("Clear Cordon"), Action::ClearCordon);
                });
                sub_menu(ui, None, en!("Camera Bookmarks"), |ui| {
                    egui::Grid::new("camera_bookmarks").num_columns(2).show(ui, |ui| {
                        for n in 1..=9u8 {
                            let stored = self.state.doc.map.editor.cameras.contains_key(&n);
                            let recall = menu_button(None, &trf!("Go to {n}", n), m.shortcut(&Action::RecallCamera(n)));
                            if ui.add_enabled(stored, recall).clicked() {
                                m.actions.push(Action::RecallCamera(n));
                                ui.close();
                            }

                            if ui.add(egui::Button::new(trf!("Store {n}", n)).shortcut_text(m.shortcut(&Action::StoreCamera(n)).unwrap_or_default())).clicked()
                            {
                                m.actions.push(Action::StoreCamera(n));
                                ui.close();
                            }

                            ui.end_row();
                        }
                    });
                });
                ui.separator();
                sub_menu(ui, None, en!("Panels"), |ui| {
                    for tab in PANEL_TABS {
                        let open = self.dock.find_tab(&tab).is_some();
                        if ui.add(menu_button(open.then_some(icons::CHECK), tr(tab_title(tab)), None)).clicked() {
                            toggle_panel(&mut self.dock, tab);
                            ui.close();
                        }
                    }

                    ui.separator();
                    if ui.add(menu_button(None, tr("Reset Layout"), None)).clicked() {
                        self.dock = default_dock();
                        ui.close();
                    }
                });
            });
            menu(ui, en!("Godot"), |ui| {
                ui.set_min_width(MENU_WIDTH);
                let found = self.state.godot.found();
                let runs = found || self.state.godot_has_project();
                m.item_enabled(ui, Some(icons::PLAY), en!("Run Project"), Action::RunGodotProject, runs, tr(commands::GODOT_NOT_FOUND));
                m.item_enabled(ui, Some(icons::GODOT), en!("Open Project in Godot Editor"), Action::OpenGodotEditor, found, tr(commands::GODOT_NOT_FOUND));
                let open = self.state.godot_has_project();
                m.item_enabled(ui, None, en!("Build in Godot"), Action::BuildInGodot, open, tr("Needs the Godot editor with this project open"));
                m.item(ui, Some(icons::SHADE_BAKED), en!("Bake Lighting…"), Action::BakeLighting);
                let live = self.state.prefs.live_mode;
                m.toggle_enabled(ui, en!("Live Mode"), live, Action::ToggleLiveMode, live || self.state.prefs.live_link, tr(commands::LIVE_LINK_OFF));
                ui.separator();
                m.item(ui, Some(icons::OPEN), en!("Open Godot Project…"), Action::OpenProject);
                sub_menu(ui, Some(icons::RECENT), en!("Recent Projects"), |ui| {
                    let recent = self.state.prefs.recent_projects.clone();
                    if recent.is_empty() {
                        empty_hint(ui, tr("No recent projects"));
                    }

                    for path in recent {
                        if ui.button(path.display().to_string()).clicked() {
                            self.state.load_project(&path);
                            self.project_generation += 1;
                            ui.close();
                        }
                    }
                });
                let has_project = self.state.game.project_root.is_some();
                m.item_enabled(
                    ui,
                    Some(icons::IMPORT),
                    en!("Add Content to Project…"),
                    Action::ShowProjectContent,
                    has_project,
                    tr("Open a Godot project first"),
                );
                m.item_enabled(ui, None, en!("Install or Update Addon…"), Action::ShowAddonSetup, has_project, tr("Open a Godot project first"));
                ui.separator();
                sub_menu(ui, None, en!("Reload"), |ui| {
                    m.item(ui, None, en!("Game Config"), Action::ReloadProject);
                    m.item(ui, None, en!("Materials"), Action::ReloadMaterials);
                    m.item(ui, None, en!("Models"), Action::ReloadModels);
                });
            });
            menu(ui, en!("Help"), |ui| {
                ui.set_min_width(MENU_WIDTH);
                m.item(ui, Some(icons::COMMAND), en!("Command Palette"), Action::ShowCommandPalette);
                m.item(ui, None, en!("Tools at Cursor"), Action::ShowToolsPopup);
                m.item(ui, Some(icons::KEYBOARD), en!("Keyboard Shortcuts…"), Action::ShowKeymap);
                m.item(ui, None, en!("Entity and Code Reference"), Action::ShowReference);
                m.item(ui, None, en!("Check for Updates…"), Action::CheckForUpdates);
                help_menu_links(ui, &self.state.prefs.keymap_preset);
                ui.separator();
                ui.label(RichText::new(tr("TrenchDot, a level editor for Godot")).weak());
            });
        });
    }

    fn toolbar(&mut self, ui: &mut Ui, bar_height: f32) {
        let ctx = ui.ctx().clone();
        self.tool_buttons.clear();
        let size = self.toolbar_fit.icon_size(bar_height, ui.available_width(), ui.spacing().button_padding.y * 2.0);
        let mut icon_count = 0;
        let mut tools_rect = egui::Rect::NOTHING;
        let shortcuts = commands::shortcuts(&self.state.prefs);
        let tip = |label: &str, action: &Action| match shortcuts.iter().find(|(_, a)| a == action) {
            Some((s, _)) => format!("{label} ({})", ctx.format_shortcut(s)),
            None => label.to_string(),
        };
        let group_gap = |ui: &mut Ui| {
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let mut group = egui::Rect::NOTHING;
            for (icon, label, action) in
                [(icons::NEW, en!("New Map"), Action::NewMap), (icons::OPEN, en!("Open Map"), Action::OpenMap), (icons::SAVE, en!("Save"), Action::Save)]
            {
                let label = tr(label);
                let resp = icons::button(ui, icon, size, label, tip(label, &action));
                group |= resp.rect;
                icon_count += 1;
                if resp.clicked() {
                    self.actions.push(action);
                }
            }

            tools_rect |= group;
            group = egui::Rect::NOTHING;
            group_gap(ui);
            let history = [
                (icons::UNDO, en!("Undo"), Action::Undo, self.state.doc.history.can_undo()),
                (icons::REDO, en!("Redo"), Action::Redo, self.state.doc.history.can_redo()),
            ];
            for (icon, label, action, enabled) in history {
                let label = tr(label);
                let resp = ui.add_enabled_ui(enabled, |ui| icons::button(ui, icon, size, label, tip(label, &action))).inner;
                group |= resp.rect;
                icon_count += 1;
                if resp.clicked() {
                    self.actions.push(action);
                }
            }

            tools_rect |= group;
            group = egui::Rect::NOTHING;
            group_gap(ui);
            for (f, family) in tools::FAMILIES.iter().enumerate() {
                if f > 0 {
                    tools_rect |= group;
                    group = egui::Rect::NOTHING;
                    group_gap(ui);
                }

                for (i, sub) in family.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(6.0);
                    }

                    for t in sub.iter().copied() {
                        let text = format!(
                            "{}\n{}",
                            tip(&trf!("{tool} Tool", tool = tr(t.label())), &Action::SetTool(t)),
                            tr(panels::tool_help(t, &self.state.prefs.keymap_preset))
                        );
                        let tooltip = help::tooltip(ui, &text, tr(help::TOOL_HINT));
                        let resp = icons::toggle(ui, icons::tool(t), size, self.state.tool == t, tr(t.label()), tooltip);
                        group |= resp.rect;
                        icon_count += 1;
                        self.tool_buttons.push((t, resp.rect));
                        help::register(&resp, Topic::Tool(t));
                        if !help::open_on_ctrl_click(&resp, Topic::Tool(t)) && resp.clicked() {
                            self.actions.push(Action::SetTool(t));
                        }
                    }
                }
            }

            let (end_rect, end_icons) = self.tool_row_end(ui, size);
            group |= end_rect;
            icon_count += end_icons;
            tools_rect |= group;
            group = egui::Rect::NOTHING;
            group_gap(ui);
            // A combo box does not wrap on its own, it runs past the bar and pushes the Godot buttons off screen.
            if ui.available_size_before_wrap().x < size + GRID_COMBO_WIDTH + 2.0 * ui.spacing().button_padding.x + 24.0 {
                ui.end_row();
            }

            icon_count += 1;
            group |= ui.add(icons::GRID.image(size).tint(ui.visuals().text_color())).on_hover_text(tr("Grid size, [ and ] change it")).rect;
            group |= egui::ComboBox::from_id_salt("grid")
                .selected_text(format!("{}", self.state.grid))
                .width(GRID_COMBO_WIDTH)
                .show_ui(ui, |ui| {
                    for g in [0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0, 256.0, 512.0, 1024.0] {
                        ui.selectable_value(&mut self.state.grid, g, format!("{g}"));
                    }
                })
                .response
                .rect;
            ui.add_space(2.0);
            let snap = tr("Snap to Grid");
            let resp = icons::toggle(ui, icons::SNAP, size, self.state.snap, snap, tip(snap, &Action::ToggleSnap));
            group |= resp.rect;
            icon_count += 1;
            if resp.clicked() {
                self.actions.push(Action::ToggleSnap);
            }

            let uv_lock = tr("UV Lock");
            let uv_tip = format!("{}\n{}", tip(uv_lock, &Action::ToggleUvLock), tr("Textures stay fixed to faces while moving and rotating"));
            let resp = icons::toggle(ui, icons::UV_LOCK, size, self.state.uv_lock, uv_lock, uv_tip);
            group |= resp.rect;
            icon_count += 1;
            if resp.clicked() {
                self.actions.push(Action::ToggleUvLock);
            }

            tools_rect |= group;
            group = egui::Rect::NOTHING;
            group_gap(ui);
            for (icon, label, help, action) in [
                (icons::CSG_SUBTRACT, en!("CSG Subtract"), en!("Carve the selected brushes out of the brushes they touch"), Action::CsgSubtract),
                (icons::CSG_MERGE, en!("CSG Convex Merge"), en!("Merge the selected brushes into one convex brush"), Action::CsgMerge),
                (icons::CSG_INTERSECT, en!("CSG Intersect"), en!("Keep only the volume shared by the selected brushes"), Action::CsgIntersect),
                (icons::CSG_HOLLOW, en!("Hollow"), en!("Turn the selected brushes into walls (thickness in Brush > CSG)"), Action::CsgHollow),
            ] {
                let (label, help) = (tr(label), tr(help));
                let resp = icons::button(ui, icon, size, label, format!("{}\n{help}", tip(label, &action)));
                group |= resp.rect;
                icon_count += 1;
                if resp.clicked() {
                    self.actions.push(action);
                }
            }

            tools_rect |= group;
            group = egui::Rect::NOTHING;
            group_gap(ui);
            for s in Shade::ALL {
                let label = trf!("Shading: {name}", name = tr(s.title()));
                let resp = icons::toggle(ui, icons::shade(s), size, self.state.prefs.shade == s, &label, tip(&label, &Action::SetShade(s)));
                group |= resp.rect;
                icon_count += 1;
                if resp.clicked() {
                    self.actions.push(Action::SetShade(s));
                }
            }

            tools_rect |= group;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let godot_rect = self.godot_buttons(ui, size);
                let project = match &self.state.game.project_root {
                    Some(p) => format!("{} ({})", self.state.game.name, p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                    None => tr("Open Godot Project…").into(),
                };
                let button = egui::Button::image_and_text(icons::OPEN.image(icons::SMALL), RichText::new(project).color(crate::theme::colors().cyan))
                    .image_tint_follows_text_color(true);
                let resp = ui.add(button).on_hover_text(tr("Open a Godot project folder"));
                self.toolbar_fit.project_width = (resp.rect | godot_rect).width();
                if resp.clicked() {
                    self.actions.push(Action::OpenProject);
                }
            });
        });
        self.toolbar_fit.icon = size;
        self.toolbar_fit.icons = icon_count;
        self.toolbar_fit.tools_width = tools_rect.width();
    }

    /// The end of the tool block. A preset dependent widget, such as an Object or Face switch, goes here. It returns the rect it used and how many icons it added so the toolbar fit stays right.
    fn tool_row_end(&mut self, ui: &mut Ui, _size: f32) -> (egui::Rect, usize) {
        if self.state.prefs.keymap_preset != "blender" {
            return (egui::Rect::NOTHING, 0);
        }

        let ctx = ui.ctx().clone();
        let shortcuts = commands::shortcuts(&self.state.prefs);
        let tip = |label: &str, action: &Action| match shortcuts.iter().find(|(_, a)| a == action) {
            Some((s, _)) => format!("{label} ({})", ctx.format_shortcut(s)),
            None => label.to_string(),
        };
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);
        let (asked, rect) = select_mode_switch(ui, &self.state.prefs.keymap_preset, self.state.select_mode, tip);
        self.actions.extend(asked);
        (rect, 0)
    }

    /// Godot robot button (open the project in Godot, or show the editor that has it open) and the live mode toggle, laid
    /// out right to left. Returns the rect they cover.
    fn godot_buttons(&mut self, ui: &mut Ui, size: f32) -> egui::Rect {
        let s = &self.state;
        let open = s.godot_has_project();
        let (enabled, tip, action) = if s.game.project_root.is_none() {
            (false, tr("Open a Godot project first").to_string(), None)
        } else if open {
            let version = if s.link_state.godot.is_empty() { String::new() } else { format!(" {}", s.link_state.godot) };
            (true, trf!("Godot{version} has this project open, click to show it", version), Some(Action::FocusGodot))
        } else if s.godot.found() {
            let mut tip = tr("Open Project in Godot Editor").to_string();
            if s.link_state.outdated {
                tip = format!("{tip}\n{}", tr("The running Godot has an older addon, update it with Godot > Install or Update Addon"));
            }

            (true, tip, Some(Action::OpenGodotEditor))
        } else {
            (false, tr(commands::GODOT_NOT_FOUND).to_string(), None)
        };
        let tip =
            if enabled && s.restricted() { format!("{tip}\n{}", tr("The project is in Restricted Mode, so this asks you to trust it first")) } else { tip };
        let mut image = icons::GODOT.image(size).alt_text(tr("Open Project in Godot Editor"));
        if open {
            image = image.tint(crate::theme::colors().cyan);
        }

        let button = egui::Button::image(image).image_tint_follows_text_color(!open).frame_when_inactive(false);
        let resp = ui.add_enabled(enabled, button).on_hover_text(tip.as_str()).on_disabled_hover_text(tip.as_str());
        let mut rect = resp.rect;
        if resp.clicked()
            && let Some(action) = action
        {
            self.actions.push(action);
        }

        let live = s.prefs.live_mode;
        let live_tip = match (live, open, s.live_active()) {
            (true, _, true) => tr("Live mode on: edits reach Godot before you save. Click to turn it off"),
            (true, true, false) => tr("Live mode on, waiting for Godot to show a scene that uses this map"),
            (true, false, _) => tr("Live mode on, waiting for the Godot editor with this project"),
            (false, _, _) if !s.prefs.live_link => tr(commands::LIVE_LINK_OFF),
            (false, true, _) => tr("Live mode: send edits to Godot before saving"),
            (false, false, _) => tr("Live mode needs the Godot editor with this project open"),
        };
        let live_tip = match s.godot_unresolved() {
            Some(lacking) => format!("{live_tip}\n{lacking}"),
            None => live_tip.to_string(),
        };
        let toggle =
            ui.add_enabled_ui(live || (open && s.prefs.live_link), |ui| icons::toggle(ui, icons::LINK, size, live, tr("Live Mode"), live_tip.as_str())).inner;
        let toggle = toggle.on_disabled_hover_text(live_tip.as_str());
        rect |= toggle.rect;
        if toggle.clicked() {
            self.actions.push(Action::ToggleLiveMode);
        }

        if self.state.link_state.busy {
            rect |= ui.add(egui::Spinner::new().size(size * 0.8)).on_hover_text(tr("Godot is building")).rect;
        } else if self.state.link_state.stalled {
            let tip = tr("Godot: busy with a long task, it answers once that is done");
            rect |= ui.add(egui::Spinner::new().size(size * 0.8)).on_hover_text(tip).rect;
        }

        ui.add_space(PROJECT_BUTTON_GAP * 0.5);
        rect
    }

    fn tool_options(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let tool = self.state.tool;
            let preset = self.state.prefs.keymap_preset.clone();
            let details = |ui: &mut Ui| {
                ui.label(tr(panels::tool_help(tool, &preset)));
                help::hint(ui, tr(help::F1_HINT));
            };
            ui.add(icons::tool(tool).image(icons::SMALL).tint(ui.visuals().strong_text_color()));
            let name = ui.label(RichText::new(trf!("{tool} Tool", tool = tr(tool.label()))).strong());
            help::register(&name, Topic::Tool(tool));
            name.on_hover_ui(details);
            ui.separator();
            match tool {
                ToolKind::Sculpt | ToolKind::Paint => {
                    use td_doc::terrain::SculptMode;
                    if tool == ToolKind::Sculpt {
                        crate::widgets::sculpt_mode_combo(ui, &mut self.state.sculpt.mode);
                        if self.state.sculpt.mode == SculptMode::PaintLayer {
                            let terrain3d = crate::blend_tool::StrokeScope::of(&self.state).terrain3d;
                            if !terrain3d.is_empty() {
                                crate::terrain3d::brush::channel_picker(ui, &mut self.state, &terrain3d);
                            }

                            if terrain3d.is_empty() || self.state.doc.map.terrains().next().is_some() {
                                ui.add(egui::DragValue::new(&mut self.state.sculpt.layer).range(0..=3).prefix(prefix(en!("layer"))));
                            }
                        }

                        if self.state.sculpt.mode == SculptMode::Terrace {
                            ui.add(egui::DragValue::new(&mut self.state.sculpt.terrace_step).range(1.0..=1024.0).prefix(prefix(en!("step"))).suffix(" u"));
                        }
                    } else {
                        ui.label(tr("Color"));
                        ui.color_edit_button_rgba_unmultiplied(&mut self.state.paint_color);
                    }

                    ui.add(egui::DragValue::new(&mut self.state.sculpt.radius).range(1.0..=8192.0).prefix(prefix(en!("radius"))).suffix(" u"));
                    ui.add(egui::DragValue::new(&mut self.state.sculpt.strength).range(0.01..=256.0).speed(0.1).prefix(prefix(en!("strength"))))
                        .on_hover_text(tr("How fast the brush works. Raise and Lower move 8 units a second per point"));
                    if tool == ToolKind::Sculpt {
                        crate::symmetry::options(ui, &mut self.state, false);
                    }
                }
                ToolKind::Texture => {
                    ui.label(tr("Justify"));
                    for j in td_geom::Justify::ALL {
                        if ui.small_button(tr(j.label())).on_hover_text(tr("Justify the selected faces")).clicked() {
                            self.actions.push(Action::Justify(j));
                        }
                    }

                    ui.checkbox(&mut self.state.treat_as_one, tr("Treat as One"));
                    ui.separator();
                    if ui.small_button(tr("Align to View")).on_hover_text(tr("Project the selected faces along the 3D camera")).clicked() {
                        self.actions.push(Action::AlignTextureToView);
                    }

                    if ui.small_button(tr("Hotspot Fit")).on_hover_text(tr("Fit to the best rectangle of <texture>.hotspots.json")).clicked() {
                        self.actions.push(Action::HotspotTexture);
                    }
                }
                ToolKind::Scatter => {
                    let sets: Vec<(td_core::NodeId, String)> =
                        self.state.doc.map.scatters().map(|(id, s)| (id, format!("{} ({})", s.name, s.instances.len()))).collect();
                    let active = crate::scatter_tool::active_set(&self.state);
                    let current = active.and_then(|a| sets.iter().find(|(id, _)| *id == a)).map(|(_, n)| n.clone()).unwrap_or_else(|| tr("none").into());
                    ui.label(tr("Set"));
                    egui::ComboBox::from_id_salt("scatter_set").selected_text(current).width(140.0).show_ui(ui, |ui| {
                        for (id, name) in &sets {
                            if ui.selectable_label(active == Some(*id), name).clicked() {
                                self.actions.push(Action::ActivateScatter(*id));
                            }
                        }

                        ui.separator();
                        if ui.selectable_label(false, tr("New empty set")).clicked() {
                            self.actions.push(Action::NewScatterSet);
                        }
                    });
                    let erase = self.state.scatter_erase;
                    if ui.selectable_label(!erase, tr("Paint")).clicked() {
                        self.state.scatter_erase = false;
                    }

                    if ui.selectable_label(erase, tr("Erase")).clicked() {
                        self.state.scatter_erase = true;
                    }

                    let s = &mut self.state.prefs.scatter;
                    ui.add(egui::DragValue::new(&mut s.radius).range(8.0..=16384.0).prefix(prefix(en!("radius"))).suffix(" u"));
                    ui.add(egui::DragValue::new(&mut s.rules.density).range(0.01..=64.0).speed(0.05).prefix(prefix(en!("density"))));
                    ui.add(egui::DragValue::new(&mut s.rules.slope[1]).range(0.0..=90.0).prefix(prefix(en!("max slope"))).suffix("°"));
                    let mut follow = !s.rules.only_targets;
                    if ui
                        .checkbox(&mut follow, tr("Follow cursor"))
                        .on_hover_text(tr("Paint on any surface or scattered prop under the brush instead of the set's targets"))
                        .changed()
                    {
                        s.rules.only_targets = !follow;
                    }

                    let picking = self.state.scatter_eyedropper;
                    if icons::toggle(
                        ui,
                        icons::EYEDROPPER,
                        16.0,
                        picking,
                        tr("Pick target"),
                        tr("The next click in a view adds or removes a target, like Alt+click"),
                    )
                    .clicked()
                    {
                        self.state.scatter_eyedropper = !picking;
                    }

                    ui.separator();
                    if ui.small_button(tr("Scatter Panel")).on_hover_text(tr("Models, targets and brush of the active set")).clicked() {
                        self.actions.push(Action::ShowScatterPanel);
                    }

                    if ui.small_button(tr("Fill")).on_hover_text(tr("Fill the set's target surfaces")).clicked() {
                        self.actions.push(Action::ScatterFill);
                    }
                }
                ToolKind::Blend => {
                    use td_doc::blend::{BlendMode, Falloff};
                    let b = &mut self.state.blend;
                    egui::ComboBox::from_id_salt("blend_mode").selected_text(tr(b.mode.label())).width(80.0).show_ui(ui, |ui| {
                        for m in BlendMode::ALL {
                            ui.selectable_value(&mut b.mode, m, tr(m.label()));
                        }
                    });
                    egui::ComboBox::from_id_salt("blend_falloff").selected_text(tr(falloff_name(b.falloff))).width(80.0).show_ui(ui, |ui| {
                        for f in Falloff::ALL {
                            ui.selectable_value(&mut b.falloff, f, tr(falloff_name(f)));
                        }
                    });
                    ui.add(egui::DragValue::new(&mut b.layer).range(0..=3).prefix(prefix(en!("layer"))));
                    ui.add(egui::DragValue::new(&mut b.radius).range(2.0..=16384.0).prefix(prefix(en!("radius"))).suffix(" u"));
                    ui.add(egui::Slider::new(&mut b.strength, 0.01..=1.0).text(tr("strength")));
                    match b.mode {
                        BlendMode::Slope => {
                            ui.add(egui::DragValue::new(&mut b.slope[0]).range(0.0..=90.0).prefix(prefix(en!("slope"))).suffix("°"));
                            ui.add(egui::DragValue::new(&mut b.slope[1]).range(0.0..=90.0).prefix(prefix(en!("to"))).suffix("°"));
                        }
                        BlendMode::Height => {
                            ui.add(egui::DragValue::new(&mut b.height[0]).prefix(prefix(en!("from"))).suffix(" u"));
                            ui.add(egui::DragValue::new(&mut b.height[1]).prefix(prefix(en!("to"))).suffix(" u"));
                        }
                        BlendMode::Noise => {
                            ui.add(egui::DragValue::new(&mut b.noise_scale).range(4.0..=16384.0).prefix(prefix(en!("size"))).suffix(" u"));
                        }
                        _ => {}
                    }

                    crate::symmetry::options(ui, &mut self.state, true);
                    ui.separator();
                    if ui
                        .small_button(tr("Set Blend Material"))
                        .on_hover_text(tr("Use the current material as the second texture of the selected faces"))
                        .clicked()
                    {
                        self.actions.push(Action::SetBlendMaterial);
                    }

                    let p = &mut self.state.prefs;
                    ui.add(egui::DragValue::new(&mut p.blend_uv_scale).range(0.01..=64.0).speed(0.05).prefix(prefix(en!("repeat"))))
                        .on_hover_text(tr("How much more often the blend material repeats across the face"));
                    ui.add(egui::DragValue::new(&mut p.blend_detile).range(0.0..=1.0).speed(0.02).prefix(prefix(en!("detile"))))
                        .on_hover_text(tr("Turns and shifts every tile and blends the joins, so a path does not look repeated"));
                    ui.add(egui::DragValue::new(&mut p.blend_detile_sharpen).range(0.0..=1.0).speed(0.02).prefix(prefix(en!("sharpen"))))
                        .on_hover_text(tr("Keeps the de-tiled texture crisp, 0 is soft, 1 blends only at the joins"));
                    let (detile, uv_scale, sharpen) = (p.blend_detile, p.blend_uv_scale, p.blend_detile_sharpen);
                    if ui.small_button(tr("Apply Tiling")).on_hover_text(tr("Give the selected faces the repeat and de-tiling above")).clicked() {
                        self.actions.push(Action::SetBlendTiling { detile, uv_scale, sharpen });
                    }
                }
                ToolKind::Polygon => {
                    use crate::polygon_tool::PolygonMode;
                    use td_geom::outline::{TrimProfile, WallAlign};
                    let mode_name = |m: PolygonMode| match m {
                        PolygonMode::Outline => tr("Outline"),
                        PolygonMode::Walls => tr("Walls"),
                        PolygonMode::Trim => tr("Trim"),
                        PolygonMode::Strip => tr("Strip"),
                    };
                    let mode = &mut self.state.polygon_mode;
                    egui::ComboBox::from_id_salt("polygon_mode")
                        .selected_text(mode_name(*mode))
                        .width(80.0)
                        .show_ui(ui, |ui| {
                            for m in PolygonMode::ALL {
                                ui.selectable_value(mode, m, mode_name(m));
                            }
                        })
                        .response
                        .on_hover_text(tr("What the clicked corners make: one solid outline, walls, a trim or a raised strip along the path"));
                    let round = &mut self.state.polygon_round;
                    ui.add(egui::DragValue::new(&mut round.radius).range(0.0..=4096.0).prefix(prefix(en!("radius"))).suffix(" u"))
                        .on_hover_text(tr("Rounds every corner into an arc this big, 0 keeps the corners sharp"));
                    if round.radius > 0.0 {
                        ui.add(egui::DragValue::new(&mut round.segments).range(1..=td_geom::outline::MAX_ROUND_SEGMENTS).prefix(prefix(en!("segments"))))
                            .on_hover_text(tr("How many straight pieces each rounded corner is made of"));
                    }

                    let align_name = |a: WallAlign| match a {
                        WallAlign::Outside => tr("Outside"),
                        WallAlign::Center => tr("Centered"),
                        WallAlign::Inside => tr("Inside"),
                    };
                    let align_combo = |ui: &mut egui::Ui, id: &str, align: &mut WallAlign, tip: &str| {
                        egui::ComboBox::from_id_salt(id)
                            .selected_text(align_name(*align))
                            .width(80.0)
                            .show_ui(ui, |ui| {
                                for a in WallAlign::ALL {
                                    ui.selectable_value(align, a, align_name(a));
                                }
                            })
                            .response
                            .on_hover_text(tip);
                    };
                    match self.state.polygon_mode {
                        PolygonMode::Outline => {}
                        PolygonMode::Walls => {
                            let w = &mut self.state.walls;
                            ui.add(egui::DragValue::new(&mut w.thickness).range(1.0..=4096.0).prefix(prefix(en!("thickness"))).suffix(" u"));
                            ui.add(egui::DragValue::new(&mut w.height).range(1.0..=16384.0).prefix(prefix(en!("height"))).suffix(" u"));
                            align_combo(
                                ui,
                                "wall_align",
                                &mut w.align,
                                tr("Which side of the clicked path the walls grow on, Outside keeps a room's floor plan"),
                            );
                        }
                        PolygonMode::Trim => {
                            let t = &mut self.state.trim;
                            let profile_name = |p: TrimProfile| match p {
                                TrimProfile::Skirting => tr("Skirting"),
                                TrimProfile::Kerb => tr("Kerb"),
                                TrimProfile::Cornice => tr("Cornice"),
                                TrimProfile::Ledge => tr("Ledge"),
                            };
                            egui::ComboBox::from_id_salt("trim_profile")
                                .selected_text(profile_name(t.profile))
                                .width(90.0)
                                .show_ui(ui, |ui| {
                                    for p in TrimProfile::ALL {
                                        ui.selectable_value(&mut t.profile, p, profile_name(p));
                                    }
                                })
                                .response
                                .on_hover_text(tr("The cross section swept along the path"));
                            ui.add(egui::DragValue::new(&mut t.depth).range(1.0..=4096.0).prefix(prefix(en!("depth"))).suffix(" u"));
                            ui.add(egui::DragValue::new(&mut t.height).range(1.0..=16384.0).prefix(prefix(en!("height"))).suffix(" u"));
                            align_combo(ui, "trim_align", &mut t.align, tr("Which side of the clicked path the trim sticks out on, Inside lines a room"));
                        }
                        PolygonMode::Strip => {
                            let st = &mut self.state.strip;
                            ui.add(egui::DragValue::new(&mut st.width).range(1.0..=4096.0).prefix(prefix(en!("width"))).suffix(" u"));
                            ui.add(egui::DragValue::new(&mut st.height).range(1.0..=4096.0).prefix(prefix(en!("height"))).suffix(" u"));
                        }
                    }
                }
                ToolKind::Entity => {
                    let p = &mut self.state.prefs;
                    ui.label(tr("Class"));
                    egui::ComboBox::from_id_salt("entity_class").selected_text(p.entity_class.clone()).width(180.0).height(320.0).show_ui(ui, |ui| {
                        let mut classes: Vec<&str> = self.state.game.point_entities().map(|d| d.classname.as_str()).collect();
                        classes.sort_unstable();
                        for class in classes {
                            ui.selectable_value(&mut p.entity_class, class.to_string(), class);
                        }
                    });
                }
                ToolKind::Volume => {
                    let p = &mut self.state.prefs;
                    ui.label(tr("Class"));
                    egui::ComboBox::from_id_salt("volume_class").selected_text(p.volume_class.clone()).width(140.0).show_ui(ui, |ui| {
                        for class in crate::volume_tool::VOLUME_CLASSES {
                            ui.selectable_value(&mut p.volume_class, class.to_string(), class);
                        }
                    });
                    ui.add(egui::DragValue::new(&mut p.volume_height).range(1.0..=8192.0).prefix(prefix(en!("height"))).suffix(" u"));
                }
                ToolKind::Mesh => {
                    use crate::mesh_tool::Component;
                    for c in [Component::Vertex, Component::Edge, Component::Face] {
                        let name = match c {
                            Component::Vertex => tr("Vertex"),
                            Component::Edge => tr("Edge"),
                            Component::Face => tr("Face"),
                        };
                        if ui.selectable_label(self.tools.mesh.component == c, name).clicked() {
                            self.tools.mesh.component = c;
                        }
                    }

                    ui.separator();
                    for (label, op) in [
                        (en!("Subdivide"), MeshOp::Subdivide),
                        (en!("Merge"), MeshOp::MergeCenter),
                        (en!("Fill"), MeshOp::Fill),
                        (en!("Delete"), MeshOp::Delete),
                        (en!("Smooth"), MeshOp::ShadeSmooth),
                        (en!("Flat"), MeshOp::ShadeFlat),
                    ] {
                        if ui.small_button(tr(label)).on_hover_text(tr(op.label())).clicked() {
                            self.actions.push(Action::MeshOp(op));
                        }
                    }

                    ui.separator();
                    crate::symmetry::edit_options(ui, &mut self.state);
                }
                ToolKind::Vertex => {
                    crate::symmetry::edit_options(ui, &mut self.state);
                    if self.state.prefs.help_text {
                        let line = ui.label(RichText::new(tr(help::tool_line(tool, &self.state.prefs.keymap_preset))).weak());
                        help::register(&line, Topic::Tool(tool));
                        line.on_hover_ui(details);
                    }
                }
                _ => {
                    if self.state.prefs.help_text {
                        let line = ui.label(RichText::new(tr(help::tool_line(tool, &self.state.prefs.keymap_preset))).weak());
                        help::register(&line, Topic::Tool(tool));
                        line.on_hover_ui(details);
                    }
                }
            }
        });
    }

    fn tab_bar(&mut self, ui: &mut Ui) {
        let (titles, active) = self.state.tab_titles();
        if titles.len() < 2 {
            return;
        }

        ui.horizontal(|ui| {
            for (i, title) in titles.iter().enumerate() {
                if ui.selectable_label(i == active, title).clicked() && i != active {
                    self.state.switch_tab(i);
                }

                if ui.small_button("×").on_hover_text(trf!("Close {title}", title)).clicked() {
                    self.state.switch_tab(i);
                    self.actions.push(Action::CloseTab);
                }

                ui.add_space(6.0);
            }

            if ui.small_button("+").on_hover_text(tr("New tab")).clicked() {
                self.actions.push(Action::NewTab);
            }
        });
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let mut ask_trust = false;
        self.trust_chip = None;
        ui.horizontal(|ui| {
            let s = &mut self.state;
            let mut stats = self.scene.stats;
            if !s.terrain3d_clipmap.is_empty() {
                stats.triangles += self.renderer.clipmap_triangles();
            }

            stats.triangles += self.scene.terrain_clip_triangles();

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(stats_text(&stats));
                ui.separator();
                if let Some(c) = s.cursor_world {
                    ui.monospace(format!("{:8.1} {:8.1} {:8.1}", c.x, c.y, c.z));
                }

                ui.separator();
                let sel = &s.doc.selection;
                if let Some(chip) = self.face_chip.get(s) {
                    ui.label(chip);
                } else if !sel.nodes.is_empty() {
                    ui.label(trf!("{n} selected", n = sel.nodes.len()));
                }

                if s.doc.map.editor.cordon_enabled {
                    ui.separator();
                    ui.label(RichText::new(tr("cordon")).color(crate::theme::colors().yellow));
                }

                if !s.open_groups.is_empty() {
                    ui.separator();
                    ui.label(RichText::new(tr_n!(s.open_groups.len(), "{n} open group", "{n} open groups")).color(crate::theme::colors().cyan));
                }

                if let Some(version) = self.updater.available() {
                    ui.separator();
                    let chip = egui::Button::new(RichText::new(tr("Update available")).color(crate::theme::colors().cyan)).frame(false);
                    if ui.add(chip).on_hover_text(trf!("TrenchDot {version} is out. Click to update.", version)).clicked() {
                        self.updater.open = true;
                    }
                }

                if let Some((text, tip)) = crate::addon_wizard::status_warning(s) {
                    ui.separator();
                    let chip = egui::Button::new(RichText::new(text).color(crate::theme::colors().yellow)).frame(false);
                    if ui.add(chip).on_hover_text(tip).clicked() {
                        self.actions.push(Action::ShowAddonSetup);
                    }
                }

                if let Some(chip) = crate::trust::status_entry(ui, s) {
                    self.trust_chip = Some(chip.rect);
                    ask_trust = chip.clicked();
                }

                // The message gets the width the counts leave, so a long one is cut short instead of running under them.
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| crate::status_line::show(ui, s));
            });
        });
        if ask_trust && let Some(root) = self.state.game.project_root.clone() {
            self.state.trust_request = Some(crate::state::TrustRequest::Project(root));
        }
    }

    fn apply_ui_scale(&self, ctx: &egui::Context) {
        let Some(native) = ctx.native_pixels_per_point() else { return };
        let zoom = self.state.prefs.ui_zoom_factor(native);
        if (ctx.zoom_factor() - zoom).abs() > 0.001 {
            ctx.set_zoom_factor(zoom);
        }
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        use crate::state::UiTheme;
        let want = match self.state.prefs.theme {
            UiTheme::Dark => egui::ThemePreference::Dark,
            UiTheme::Light => egui::ThemePreference::Light,
            UiTheme::System => egui::ThemePreference::System,
        };
        if ctx.options(|o| o.theme_preference) != want {
            ctx.set_theme(want);
        }

        crate::theme::set_active(ctx.theme());
    }

    /// A saved or default window size can be larger than a scaled monitor, which pushes panels off screen.
    fn fit_window_to_monitor(&mut self, ctx: &egui::Context) {
        if self.window_fitted || !self.keep_prefs {
            return;
        }

        let (monitor, outer, maximized) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().outer_rect, i.viewport().maximized));
        let (Some(monitor), Some(outer)) = (monitor, outer) else { return };
        self.window_fitted = true;
        if maximized != Some(true) && (outer.width() > monitor.x * 0.98 || outer.height() > monitor.y * 0.95) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
    }

    fn theme_pref(&mut self, ui: &mut Ui) {
        use crate::state::UiTheme;
        let p = &mut self.state.prefs;
        let selected = match p.theme {
            UiTheme::System => trf!("System ({mode})", mode = if ui.visuals().dark_mode { tr("Dark") } else { tr("Light") }),
            theme => tr(theme.label()).to_string(),
        };
        ui.label(tr("Theme"));
        let combo = egui::ComboBox::from_id_salt("prefs_theme").selected_text(selected).show_ui(ui, |ui| {
            for theme in UiTheme::ALL {
                let item = ui.selectable_value(&mut p.theme, theme, tr(theme.label()));
                let name = match theme {
                    UiTheme::Dark => "theme_dark",
                    UiTheme::Light => "theme_light",
                    UiTheme::System => "theme_system",
                };
                self.mcp_pref_rects.push((name, item.rect));
            }
        });
        self.mcp_pref_rects.push(("theme", combo.response.rect));
        combo.response.on_hover_text(tr("Dark or light interface. System follows the operating system and changes with it. The 3D view stays dark either way"));
        ui.end_row();
    }

    fn ui_scale_prefs(&mut self, ui: &mut Ui) {
        self.theme_pref(ui);
        language_pref(ui, &mut self.state.prefs);
        let native = ui.ctx().native_pixels_per_point().unwrap_or(1.0);
        let p = &mut self.state.prefs;
        ui.label(tr("Interface scale"));
        ui.horizontal(|ui| {
            let mut value = self.ui_scale_draft.unwrap_or(p.ui_scale);
            let slider = egui::Slider::new(&mut value, crate::state::UI_SCALE_MIN..=crate::state::UI_SCALE_MAX)
                .step_by(0.05)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(|s| s.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0));
            let response = ui.add(slider);
            if response.dragged() {
                self.ui_scale_draft = Some(value);
            } else {
                if response.changed() || self.ui_scale_draft.is_some() {
                    p.ui_scale = value;
                }

                self.ui_scale_draft = None;
            }

            if ui.button(tr("Reset")).clicked() {
                p.ui_scale = 1.0;
                p.follow_display_scaling = true;
            }
        });
        ui.end_row();
        ui.label(tr("Display scaling"));
        let mut follow = p.follow_display_scaling;
        ui.checkbox(&mut follow, trf!("follow the monitor ({percent}%)", percent = format!("{:.0}", native * 100.0)))
            .on_hover_text(tr("When off, the interface scale is exact pixels per point, for monitors that report the wrong scaling"));
        p.set_follow_display_scaling(follow, native);
        ui.end_row();
    }

    fn prefs_window(&mut self, ctx: &egui::Context) {
        self.mcp_pref_rects.clear();
        let mut open = self.show_prefs;
        let max_height = (ctx.content_rect().height() - 96.0).max(160.0);
        crate::widgets::centered_window(en!("Preferences"), ctx).open(&mut open).resizable(false).show(ctx, |ui| {
            // egui's floating scroll bar is invisible until hovered, so a cut off window would not look scrollable.
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            egui::ScrollArea::vertical().max_height(max_height).min_scrolled_height(max_height).show(ui, |ui| {
                egui::Grid::new("prefs_ui").num_columns(2).min_col_width(PREFS_LABEL_WIDTH).show(ui, |ui| self.ui_scale_prefs(ui));
                ui.separator();
                let p = &mut self.state.prefs;
                egui::Grid::new("prefs").num_columns(2).min_col_width(PREFS_LABEL_WIDTH).show(ui, |ui| {
                    ui.label(tr("Fly speed"));
                    ui.add(egui::Slider::new(&mut p.fly_speed, 64.0..=8192.0).logarithmic(true));
                    ui.end_row();
                    ui.label(tr("Look sensitivity"));
                    ui.add(egui::Slider::new(&mut p.look_sensitivity, 0.001..=0.02));
                    ui.end_row();
                    ui.label(tr("Invert look Y"));
                    ui.checkbox(&mut p.invert_y, "");
                    ui.end_row();
                    ui.label(tr("Fly up and down"));
                    egui::ComboBox::from_id_salt("fly_keys")
                        .selected_text(tr(crate::mouse_map::fly_choice_label(&p.fly_keys)))
                        .show_ui(ui, |ui| {
                            for choice in crate::mouse_map::FLY_CHOICES {
                                ui.selectable_value(&mut p.fly_keys, choice.to_string(), tr(crate::mouse_map::fly_choice_label(choice)));
                            }
                        })
                        .response
                        .on_hover_text(tr("The keys that fly the camera up and down while the right mouse button is held"));
                    ui.end_row();
                    ui.label(tr("Box Select"));
                    ui.checkbox(&mut p.box_select, tr("the Select tool drags a selection box, not a brush"));
                    ui.end_row();
                    ui.label(tr("Tips on an empty map"));
                    ui.checkbox(&mut p.start_hints, "");
                    ui.end_row();
                    ui.label(tr("Help text"));
                    ui.checkbox(&mut p.help_text, "").on_hover_text(tr("Short guidance lines in the tool options bar and the panels"));
                    ui.end_row();
                    ui.label(tr("Grid opacity (3D)"));
                    ui.add(egui::Slider::new(&mut p.grid_alpha, 0.0..=1.0));
                    ui.end_row();
                    ui.label(tr("Texture filtering"));
                    let before = p.texture_filter;
                    egui::ComboBox::from_id_salt("prefs_filter").selected_text(tr(p.texture_filter.label())).show_ui(ui, |ui| {
                        use crate::state::TextureFilter;
                        for filter in [TextureFilter::Auto, TextureFilter::Nearest, TextureFilter::Linear] {
                            ui.selectable_value(&mut p.texture_filter, filter, tr(filter.label()));
                        }
                    });
                    if p.texture_filter != before {
                        self.state.material_reload = true;
                    }

                    ui.end_row();
                    ui.label(tr("Godot executable"));
                    ui.horizontal(|ui| {
                        let mut text = p.godot_path.to_string_lossy().into_owned();
                        if crate::widgets::path_edit(ui, "godot_path", &mut text, tr("auto (GODOT env or PATH)"), PREFS_PATH_WIDTH).changed() {
                            p.godot_path = std::path::PathBuf::from(text);
                        }

                        if ui.button("…").clicked()
                            && let Some(f) = crate::commands::file_dialog_in(None, rfd::FileDialog::pick_file)
                        {
                            p.godot_path = f;
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    match &self.state.godot.exe {
                        Some(exe) => {
                            let full = exe.display().to_string();
                            let shown = crate::widgets::elide_start(ui, &full, &egui::TextStyle::Body.resolve(ui.style()), PREFS_PATH_WIDTH);
                            ui.label(RichText::new(trf!("Using {path}", path = shown)).weak()).on_hover_text(full)
                        }
                        None => ui.label(
                            RichText::new(tr("Not found, Run Project and Open Project in Godot Editor are disabled")).color(crate::theme::colors().yellow),
                        ),
                    };
                    ui.end_row();
                    ui.label(tr("Autosave (minutes, 0 = off)"));
                    ui.add(egui::DragValue::new(&mut p.autosave_minutes).range(0.0..=60.0));
                    ui.end_row();
                    ui.label(tr("Editor updates"));
                    ui.checkbox(&mut p.update_check, tr("Look for a newer build once a day"));
                    ui.end_row();
                    ui.label(tr("Godot live link"));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut p.live_link, tr("rebuild maps in Godot on save"));
                        ui.add(egui::DragValue::new(&mut p.live_link_port).range(1024..=65535));
                    });
                    ui.end_row();
                    ui.label(tr("Godot live mode"));
                    ui.add_enabled_ui(p.live_link, |ui| ui.checkbox(&mut p.live_mode, tr("push edits to Godot before saving")))
                        .response
                        .on_hover_text(tr("Edits appear right away in a Godot scene that uses the map. Saving still rebuilds it fully"));
                    ui.end_row();
                    ui.label(tr("Running game hot reload"));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut p.hot_reload, tr("reload maps in a running game"));
                        ui.add(egui::DragValue::new(&mut p.hot_reload_port).range(1024..=65535));
                    });
                    ui.end_row();
                    ui.label(tr("Keymap preset"));
                    egui::ComboBox::from_id_salt("prefs_keymap").selected_text(commands::preset_label(&p.keymap_preset)).show_ui(ui, |ui| {
                        for preset in commands::PRESETS {
                            ui.selectable_value(&mut p.keymap_preset, preset.to_string(), commands::preset_label(preset));
                        }
                    });
                    ui.end_row();
                    ui.label(tr("New brush depth from selection"));
                    ui.checkbox(&mut p.draw_depth_from_selection, "")
                        .on_hover_text(tr("A brush drawn in a 2D view takes the depth of the selection, like in Hammer"));
                    ui.end_row();
                    ui.label(tr("Experimental"));
                    crate::terrain3d::experimental_toggle(ui, p);
                    ui.end_row();
                });
                ui.separator();
                let advanced = crate::widgets::collapsing(tr("Advanced")).id_salt("Advanced").default_open(false).show(ui, |ui| {
                    ui.label(tr("For scripts and AI tools that drive the editor over MCP. Off by default."));
                    self.mcp_prefs(ui);
                });
                self.mcp_pref_rects.push(("advanced", advanced.header_response.rect));

                ui.separator();
                crate::trust::trusted_list(ui, &mut self.state);
            });
        });
        self.show_prefs = open;
    }

    fn mcp_prefs(&mut self, ui: &mut Ui) {
        let p = &mut self.state.prefs;
        let mut switched = false;
        let mut token_changed = false;
        egui::Grid::new("prefs_mcp").num_columns(2).min_col_width(PREFS_LABEL_WIDTH).show(ui, |ui| {
            ui.label(tr("MCP"));
            let text = tr("let agents and scripts drive the editor");
            let response = if self.mcp_env_off {
                let mut on = false;
                ui.add_enabled(false, egui::Checkbox::new(&mut on, text))
                    .on_disabled_hover_text(trf!("Turned off for this run by {name}", name = switch::DISABLE_ENV))
            } else {
                let response = ui
                    .checkbox(&mut p.mcp_enabled, text)
                    .on_hover_text(tr("Off closes the MCP servers at once, and agents and scripts get an error until you turn it back on"));
                switched = response.changed();
                response
            };
            self.mcp_pref_rects.push(("mcp", response.rect));
            ui.end_row();
            if self.mcp_env_off || !p.mcp_enabled {
                ui.disable();
            }

            ui.label(tr("MCP server (HTTP, localhost)"));
            ui.horizontal(|ui| {
                ui.checkbox(&mut p.mcp_http, tr("enable on startup"));
                ui.add(egui::DragValue::new(&mut p.mcp_port).range(1024..=65535));
            });
            ui.end_row();
            ui.label(tr("Require a token"));
            let response = match self.mcp_tokens.given() {
                Some(given) => {
                    let mut on = true;
                    ui.add_enabled(false, egui::Checkbox::without_text(&mut on)).on_disabled_hover_text(trf!("Set for this run by {name}", name = given.name()))
                }
                None => {
                    let response = ui
                        .checkbox(&mut p.mcp_require_token, "")
                        .on_hover_text(tr("MCP HTTP clients must send the token below. Without it, any program on this computer can connect"));
                    token_changed = response.changed();
                    response
                }
            };
            self.mcp_pref_rects.push(("require_token", response.rect));
            ui.end_row();
        });
        if switched {
            self.switch_mcp();
        }

        if token_changed {
            self.apply_mcp_token();
        }

        if self.mcp_env_off || !self.state.prefs.mcp_enabled {
            ui.add_enabled(false, egui::Label::new(tr("MCP is off, agents and scripts cannot reach the editor.")));
            return;
        }

        match &self.mcp_http {
            Some(server) => {
                let addr = server.addr();
                let url = format!("http://{addr}/mcp");
                let (running, command) = match server.token() {
                    Some(token) => (
                        trf!("MCP running at {url}, clients must send its token", url),
                        format!("claude mcp add --transport http trenchdot {url} --header \"Authorization: Bearer {token}\""),
                    ),
                    None => (trf!("MCP running at {url}", url), format!("claude mcp add --transport http trenchdot {url}")),
                };
                ui.horizontal(|ui| {
                    ui.label(running);
                    if ui.button(tr("Copy command")).on_hover_text(tr("Copies the command that connects Claude Code")).clicked() {
                        ui.ctx().copy_text(command.clone());
                        self.state.set_status(msg!("Copied to the clipboard"));
                    }
                });
                ui.code(command);
            }
            None => {
                ui.label(tr("MCP HTTP server is not running. Enable it and restart, or launch with --mcp-http."));
            }
        }
    }

    /// Follows the MCP switch in the preferences. Off closes the HTTP server and answers every waiting call with an
    /// error, on starts the server again where it was.
    pub(crate) fn switch_mcp(&mut self) {
        self.mcp_off_at = None;
        self.follow_mcp_switch();
        // Last, so that a failure to save it shows over the status the switch set.
        self.save_mcp_setting(switch::OFF_FILE, !self.state.prefs.mcp_enabled);
    }

    fn follow_mcp_switch(&mut self) {
        let off = switch::off_by(self.state.prefs.mcp_enabled, self.mcp_env_off);
        let Some(host) = &self.mcp else { return };
        host.gate().set(off);
        match off {
            Some(by) => {
                if let Some(server) = self.mcp_http.take() {
                    server.stop();
                }

                self.refuse_mcp_calls(&by.refusal());
                self.state.set_status(msg!("MCP is off, agents and scripts cannot reach the editor"));
            }
            None => match self.mcp_http_port.filter(|_| self.mcp_http.is_none()) {
                Some(port) => match start_mcp_http(port, &mut self.mcp_tokens, self.state.prefs.mcp_require_token, host) {
                    Ok(server) => {
                        self.state.set_status(msg!("MCP is on, the server listens on http://{addr}/mcp", addr = server.addr()));
                        self.mcp_http = Some(server);
                    }
                    Err(e) => self.state.fail_status(e),
                },
                None => self.state.set_status(msg!("MCP is on")),
            },
        }
    }

    /// Has the running HTTP server ask for the token the preferences now want, from its next request on.
    fn apply_mcp_token(&mut self) {
        self.save_mcp_setting(token::REQUIRE_FILE, self.state.prefs.mcp_require_token);
        let Some(server) = &self.mcp_http else { return };
        match self.mcp_tokens.wanted(self.state.prefs.mcp_require_token) {
            Ok(token) => server.set_token(token),
            Err(e) => {
                self.state.prefs.mcp_require_token = false;
                let _ = self.mcp_saved.set(token::REQUIRE_FILE, false);
                self.state.fail_status(msg!("Could not make an MCP token: {e}", e));
            }
        }
    }

    pub(crate) fn save_mcp_setting(&mut self, name: &str, on: bool) {
        if let Err(e) = self.mcp_saved.set(name, on) {
            self.state.fail_status(msg!("Could not save the MCP setting in {name}: {e}", name, e));
        }
    }

    /// A lost GPU device cannot be recovered, since egui-wgpu draws with the device it started with. Keeps the
    /// unsaved work as autosaves and closes with a message instead of a panic in the next upload.
    fn quit_if_gpu_lost(&mut self) {
        let Some(reason) = self.renderer.lost() else { return };
        let saved = self.state.autosave_before_exit();
        eprintln!("TrenchDot: the graphics device was lost ({reason}), autosaved {saved:?}");
        crate::run_log::line(&format!("the graphics device was lost ({reason}), autosaved {saved:?}"));
        if !self.offscreen {
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title(tr("Graphics device lost"))
                .set_description(trf!(
                    "The graphics driver stopped or was reset, so TrenchDot has to close. Unsaved changes were autosaved, and TrenchDot offers them back when you open the map or start it again. {reason}",
                    reason
                ))
                .show();
        }

        std::process::exit(1)
    }

    fn close_dialog(&mut self, ctx: &egui::Context) {
        let any_modified = self.state.doc.is_modified() || self.state.tabs.iter().any(|t| t.doc.is_modified());
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && any_modified {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_close = true;
        }

        if !self.confirm_close {
            return;
        }

        let modified = self.state.modified_tabs();
        if modified.is_empty() {
            self.confirm_close = false;
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        let modal = egui::Modal::new(egui::Id::new("confirm_close")).show(ctx, |ui| {
            ui.heading(tr("Unsaved changes"));
            ui.label(if modified.len() == 1 { tr("This map has unsaved changes:") } else { tr("These maps have unsaved changes:") });
            for i in &modified {
                ui.label(RichText::new(self.state.tab_doc(*i).title()).strong());
            }

            ui.horizontal(|ui| {
                let save = if modified.len() == 1 { tr("Save") } else { tr("Save All") };
                if ui.button(save).clicked() {
                    if commands::save_all(&mut self.state, ctx) {
                        self.allow_close = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    } else {
                        crate::updater::cancel_restart();
                        self.state.set_status(msg!("Not every map was saved, quitting was cancelled"));
                    }

                    self.confirm_close = false;
                }

                let discard = if modified.len() == 1 { tr("Discard") } else { tr("Discard All") };
                if ui.button(discard).clicked() {
                    self.state.revert_all_live_changes();
                    self.allow_close = true;
                    self.confirm_close = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }

                if ui.button(tr("Cancel")).clicked() {
                    crate::updater::cancel_restart();
                    self.confirm_close = false;
                }
            });
        });
        if modal.should_close() {
            crate::updater::cancel_restart();
            self.confirm_close = false;
        }
    }

    fn close_tab_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_tab_close {
            return;
        }

        if !self.state.doc.is_modified() {
            self.confirm_tab_close = false;
            return;
        }

        let modal = egui::Modal::new(egui::Id::new("confirm_tab_close")).show(ctx, |ui| {
            ui.heading(tr("Unsaved changes"));
            ui.label(trf!("Save changes to {title} before closing its tab?", title = self.state.doc.file_name()));
            ui.horizontal(|ui| {
                if ui.button(tr("Save")).clicked() {
                    commands::execute(&mut self.state, Action::Save, ctx);
                    if !self.state.doc.is_modified() {
                        commands::execute(&mut self.state, Action::CloseTab, ctx);
                    }

                    self.confirm_tab_close = false;
                }

                if ui.button(tr("Discard")).clicked() {
                    self.state.discard_tab();
                    self.confirm_tab_close = false;
                }

                if ui.button(tr("Cancel")).clicked() {
                    self.confirm_tab_close = false;
                }
            });
        });
        if modal.should_close() {
            self.confirm_tab_close = false;
        }
    }
}

struct Tabs<'a> {
    /// The tab on top in each leaf, the only ones that get a close button so the rest of the strip fits.
    shown: Vec<Tab>,
    /// Titles drawn as plain text: the only tab of a dock, unless the pointer is over its title bar.
    plain_titles: Vec<Tab>,
    views_open: usize,
    start_view: Option<ViewKind>,
    state: &'a mut EditorState,
    renderer: &'a mut Renderer,
    scene: &'a SceneCache,
    viewports: &'a mut [Viewport],
    panels: &'a mut PanelState,
    tools: &'a mut ToolSet,
    actions: &'a mut Vec<Action>,
    project_maps: &'a mut crate::welcome::ProjectMaps,
    first_run: &'a mut Option<crate::welcome::FirstRun>,
}

impl TabViewer for Tabs<'_> {
    fn tab_style_override(&self, tab: &Tab, global: &egui_dock::TabStyle) -> Option<egui_dock::TabStyle> {
        if !self.plain_titles.contains(tab) {
            return None;
        }

        let mut style = global.clone();
        for state in [&mut style.active, &mut style.focused, &mut style.active_with_kb_focus, &mut style.focused_with_kb_focus] {
            state.bg_fill = egui::Color32::TRANSPARENT;
        }

        Some(style)
    }

    type Tab = Tab;

    fn title(&mut self, tab: &mut Tab) -> egui::WidgetText {
        match tab {
            Tab::View(i) => self.viewports.get(*i).map(|v| tr(v.kind().label())).unwrap_or(tr("View")).into(),
            other => tr(tab_title(*other)).into(),
        }
    }

    fn on_tab_button(&mut self, tab: &mut Tab, response: &egui::Response) {
        help::register(response, Topic::Panel(if matches!(tab, Tab::View(_)) { "View" } else { tab_title(*tab) }));
        let text = if let Some(panel) = tab_panel(*tab) {
            panel.tooltip(&response.ctx, &self.state.prefs)
        } else if let Tab::View(i) = tab
            && let Some(vp) = self.viewports.get(*i)
        {
            tr(crate::welcome::camera_help(&self.state.prefs.keymap_preset, vp.kind().is_2d())).to_string()
        } else {
            return;
        };
        response.clone().on_hover_ui(|ui| {
            ui.label(text);
            help::hint(ui, tr(help::F1_HINT));
        });
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Tab) {
        match tab {
            Tab::View(i) => {
                let Some(vp) = self.viewports.get_mut(*i) else { return };
                let mut cx = ViewCtx { state: self.state, renderer: self.renderer, scene: self.scene, actions: self.actions, tools: self.tools };
                vp.ui(ui, &mut cx);
                if let Some(parts) = crate::welcome::view_hint(ui, vp.rect, vp.kind(), self.start_view, self.state, self.project_maps, self.actions) {
                    *self.first_run = Some(parts);
                }
            }
            Tab::Outliner => panels::outliner(ui, self.state, self.panels, self.actions),
            Tab::Inspector => panels::inspector(ui, self.state, self.panels, self.actions),
            Tab::Materials => panels::material_browser(ui, self.state, self.panels, self.actions),
            Tab::Models => panels::model_browser(ui, self.state, self.panels, self.actions, Some(&mut *self.renderer)),
            Tab::Entities => panels::entity_browser(ui, self.state, self.panels, self.actions),
            Tab::History => panels::history(ui, self.state),
            Tab::Issues => panels::issues(ui, self.state, self.panels, self.actions),
            Tab::Logic => crate::logic_graph::show(ui, self.state, &mut self.panels.logic, self.actions),
            Tab::Uv => panels::uv_editor(ui, self.state, self.panels, self.actions),
            Tab::Reference => panels::reference(ui, self.state, self.panels, self.actions),
            Tab::Scatter => crate::scatter_panel::scatter_panel(ui, self.state, self.actions, Some(&mut *self.renderer)),
            Tab::Prefabs => crate::prefab_panel::show(ui, self.state, &mut self.panels.prefabs, self.actions),
        }
    }

    fn id(&mut self, tab: &mut Tab) -> egui::Id {
        egui::Id::new(("tab", format!("{tab:?}")))
    }

    fn is_closeable(&self, tab: &Tab) -> bool {
        self.shown.contains(tab) && view_closeable(tab, self.views_open)
    }

    fn closeable(&mut self, tab: &mut Tab) -> bool {
        view_closeable(tab, self.views_open)
    }

    fn scroll_bars(&self, tab: &Tab) -> [bool; 2] {
        if matches!(tab, Tab::View(_) | Tab::Logic) { [false, false] } else { [true, true] }
    }
}

/// Makes `lang` the language this frame draws in, and reloads the fonts when the Han forms to prefer changed.
fn sync_language(ctx: &egui::Context, lang: crate::i18n::Lang, japanese_first: &mut bool) {
    crate::i18n::set(lang);
    let want = crate::fonts::cjk_order(lang);
    if want != *japanese_first {
        *japanese_first = want;
        ctx.set_fonts(crate::fonts::definitions(lang));
    }
}

/// The Language rows of Preferences. A language other than English adds the English word to the label, so someone who
/// picked a language they cannot read can find the way back.
fn language_pref(ui: &mut Ui, prefs: &mut Prefs) {
    use crate::i18n::Lang;
    let lang = prefs.lang();
    let mut label = egui::text::LayoutJob::default();
    let font = egui::TextStyle::Body.resolve(ui.style());
    label.append(tr("Language"), 0.0, egui::TextFormat::simple(font.clone(), ui.visuals().text_color()));
    if lang != Lang::En {
        label.append(" (Language)", 0.0, egui::TextFormat::simple(font, ui.visuals().weak_text_color()));
    }

    ui.label(label);
    let mut picked = None;
    let combo = egui::ComboBox::from_id_salt("prefs_language").selected_text(lang.name()).height(f32::INFINITY).show_ui(ui, |ui| {
        for l in Lang::ALL {
            if ui.selectable_label(l == lang, l.name()).clicked() {
                picked = Some(l);
            }
        }
    });
    combo.response.on_hover_text(tr("Language of menus, panels, messages and the manual."));
    if let Some(picked) = picked {
        prefs.language = picked.code().into();
        ui.ctx().request_repaint();
    }

    ui.end_row();
    ui.label("");
    ui.scope(|ui| {
        ui.set_max_width(260.0);
        ui.add(egui::Label::new(RichText::new(tr("Translations are written by AI and not checked by native speakers.")).small().weak()).wrap());
    });
    ui.end_row();
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.feed_input_script(raw_input);
        self.hold_pointer_in_mouse_look(raw_input);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.quit_if_gpu_lost();
        self.apply_ui_scale(&ctx);
        self.apply_theme(&ctx);
        sync_language(&ctx, self.state.prefs.lang(), &mut self.japanese_first);
        self.fit_window_to_monitor(&ctx);
        self.tools.sync(&self.state);
        self.state.tick_godot(&ctx);
        crate::void_cull::poll(&mut self.state, &ctx);
        if crate::walkable::poll(&mut self.state, &ctx) {
            // An MCP call below may render a view offscreen before the scene updates at the end of the frame.
            self.scene.update(&mut self.renderer, &mut self.state, self.project_generation);
        }

        self.state.sync_sculpt_size();
        self.process_mcp(&ctx);
        self.state.sync_select_mode();

        // View drags and panel fields edit outside commands::execute.
        if self.state.report_link_conflict() {
            ctx.request_repaint();
        }

        self.state.terrain3d_look_ui = None;
        if let Some(at) = self.mcp_off_at {
            match at.checked_duration_since(std::time::Instant::now()) {
                Some(wait) if !wait.is_zero() => ctx.request_repaint_after(wait),
                _ => self.switch_mcp(),
            }
        }

        self.state.refresh_instance_extents();
        self.state.validate_insert_context();
        self.tools.sync(&self.state);
        self.settle_keymap_change();
        self.collect_input_actions(&ctx);
        // The click that closes a menu must not also select or draw in the view under it. Menus close as the frame
        // runs, so the views need to know whether one was open when it started.
        let popup_open = egui::Popup::is_any_open(&ctx);
        for v in &mut self.viewports {
            v.popup_open = popup_open;
        }

        let bar = crate::theme::bar_frame(&ctx.global_style());
        egui::Panel::top("menu").frame(bar).show(ui, |ui| self.menu_bar(ui));
        let margin = bar_margin(&ctx.global_style());
        let padding = ctx.global_style().spacing.button_padding.y * 2.0;
        let toolbar = egui::Panel::top(TOOLBAR_ID).frame(bar).resizable(true).max_size(self.toolbar_fit.max_height(padding) + margin).show(ui, |ui| {
            let bar_height = ui.available_height();
            bar_contents(ui, |ui| self.toolbar(ui, bar_height))
        });
        self.toolbar_fit.content_height = toolbar.inner;
        let options_max = TOOL_OPTIONS_MAX_HEIGHT.max(self.tool_options_height) + margin;
        let options =
            egui::Panel::top(TOOL_OPTIONS_ID).frame(bar).resizable(true).max_size(options_max).show(ui, |ui| bar_contents(ui, |ui| self.tool_options(ui)));
        self.tool_options_height = options.inner;
        self.tool_options_rect = options.response.rect;
        if !self.state.tabs.is_empty() {
            egui::Panel::top("map_tabs").frame(bar).show(ui, |ui| self.tab_bar(ui));
        }

        egui::Panel::bottom("status").frame(bar).show(ui, |ui| self.status_bar(ui));

        if self.state.game_config_changed() && self.state.reload_changed_game_config() {
            self.project_generation += 1;
        }

        self.state.apply_code_scans(false);

        if self.state.materials.changed_on_disk() {
            self.state.material_reload = true;
        }

        if std::mem::take(&mut self.state.material_reload) {
            let game = self.state.game.clone();
            self.state.materials.rescan(&game);
            self.state.materials_rescanned = true;
        }

        if std::mem::take(&mut self.state.materials_rescanned) {
            self.project_generation += 1;
        }

        if std::mem::take(&mut self.state.scene_reset) {
            self.scene.invalidate();
            self.tools.reset();
        }

        // The store's loader asks for a repaint when a region arrives, the scene when uploads are left.
        let views = terrain3d_views(&self.viewports);
        self.state.update_terrain3d_residency(&views);
        self.scene.update(&mut self.renderer, &mut self.state, self.project_generation);
        if self.scene.terrain3d_pending() {
            ctx.request_repaint();
        }

        if let Some(vp) = self.viewports.iter().find(|v| !v.kind().is_2d()) {
            self.state.view_focus = Some(vp.camera.position + vp.camera.forward() * 256.0);
        }

        let cam = &self.viewports[0].camera;
        let focus = cam.position + cam.forward() * 1200.0;
        self.scene.update_shadows(&mut self.renderer, cam.position, focus, self.state.prefs.shade.is_lit());

        let start_view = [ViewKind::Top, ViewKind::Front, ViewKind::Side]
            .into_iter()
            .find(|k| self.viewports.iter().enumerate().any(|(i, v)| v.kind() == *k && tab_shown(&self.dock, &Tab::View(i))));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(crate::theme::colors().backdrop)).show(ui, |ui| {
            let shown = self.dock.iter_all_tabs().map(|(_, t)| *t).filter(|t| tab_shown(&self.dock, t)).collect();
            // A pill on a dock's only tab reads as a tab strip waiting for more tabs, so it only comes up under the pointer,
            // where it shows the title can be dragged onto another dock.
            let pointer = ui.input(|i| i.pointer.hover_pos());
            let plain_titles = self
                .dock
                .iter_leaves()
                .filter_map(|(_, leaf)| {
                    let [tab] = leaf.tabs() else { return None };
                    let bar = egui::Rect::from_min_max(leaf.rect.min, egui::pos2(leaf.rect.max.x, leaf.viewport.min.y));
                    (!pointer.is_some_and(|p| bar.contains(p))).then_some(*tab)
                })
                .collect();
            self.panels.logic.begin_frame();
            self.first_run = None;
            let mut tabs = Tabs {
                shown,
                plain_titles,
                views_open: open_views(&self.dock).len(),
                start_view,
                state: &mut self.state,
                renderer: &mut self.renderer,
                scene: &self.scene,
                viewports: &mut self.viewports,
                panels: &mut self.panels,
                tools: &mut self.tools,
                actions: &mut self.actions,
                project_maps: &mut self.project_maps,
                first_run: &mut self.first_run,
            };
            let style = crate::theme::dock_style(ui.style());
            keep_panels_wide(self.dock.main_surface_mut());
            DockArea::new(&mut self.dock).style(style).show_leaf_collapse_buttons(false).show_leaf_close_all_buttons(false).show_inside(ui, &mut tabs);
            // Closing every tab of a leaf at once can take the last view with it.
            let open = open_views(&self.dock);
            if open.is_empty() {
                self.dock.push_to_first_leaf(Tab::View(0));
            }

            // Only a click or a scroll makes a view the one worked in, passing over it on the way to a menu does not.
            let touched = ui.input(|i| i.pointer.any_pressed() || i.raw.events.iter().any(|e| matches!(e, egui::Event::MouseWheel { .. })));
            if touched && let Some(hovered) = open.into_iter().find(|i| self.viewports.get(*i).is_some_and(|v| v.hovered)) {
                self.active_view = hovered;
            }

            view_grid_corner(ui, &mut self.dock);
        });

        self.palette.show(&ctx, &self.state, &mut self.actions);
        self.shape_dialog.show(&ctx, &mut self.state);
        self.trim_dialog.show(&ctx, &mut self.state);
        self.sweep_dialog.show(&ctx, &mut self.state);
        self.array_dialog.show(&ctx, &mut self.state);
        let corners: &[td_core::DVec3] = if self.state.tool == ToolKind::Vertex { &self.tools.vertex.selected } else { &[] };
        self.bevel_dialog.show(&ctx, &mut self.state, corners);
        self.roof_dialog.show(&ctx, &mut self.state);
        self.auto_materials_dialog.show(&ctx, &mut self.state);
        self.transform_dialog.show(&ctx, &mut self.state);
        self.find_dialog.show(&ctx, &mut self.state);
        self.spline_dialog.show(&ctx, &mut self.state);
        self.fill_dialog.show(&ctx, &mut self.state);
        self.terrain_dialog.show(&ctx, &mut self.state);
        self.terrain3d_dialog.show(&ctx, &mut self.state);
        self.keymap.show(&ctx, &mut self.state);
        self.hotspot_editor.show(&ctx, &mut self.state, &mut self.actions);
        self.link_dialog.show(&ctx, &mut self.state);
        self.export_dialog.show(&ctx, &mut self.state);
        self.bake_dialog.show(&ctx, &mut self.state);
        panels::dnd_preview(&ctx, &mut self.state);
        // egui ids a window by its title text, which it holds as an Option.
        let window_id = |title: &str| egui::Id::new(Some(title));
        self.open_windows = WINDOW_TITLES
            .into_iter()
            .filter(|t| ctx.memory(|m| m.areas().is_visible(&egui::LayerId::new(egui::Order::Middle, window_id(t)))))
            .filter_map(|t| Some((t, ctx.memory(|m| m.area_rect(window_id(t)))?)))
            .collect();
        let project_before = self.state.game.project_root.clone();
        if let Some(rect) = self.trust.show(&ctx, &mut self.state, &mut self.actions) {
            self.open_windows.push((crate::trust::QUESTION, rect));
        }

        if self.state.game.project_root != project_before {
            self.project_generation += 1;
        }

        // The setup wizard waits for the trust prompt, which a project that is not trusted brings up first.
        if !self.trust.is_open() {
            self.content_wizard.take_request(&mut self.state);
        }

        let (wizard, finished) = self.content_wizard.show(&ctx, &mut self.state);
        if let Some(rect) = wizard {
            self.open_windows.push((crate::content_wizard::TITLE, rect));
        }

        if let Some(rect) = self.updater.show(&ctx, &mut self.state) {
            self.open_windows.push((crate::updater::HEADING, rect));
        }

        if let Some(outcome) = finished {
            self.project_maps.rescan();
            for reply in self.content_replies.drain(..) {
                let _ = reply.send(crate::mcp::content_tools::content_result(&outcome));
            }
        }

        for action in std::mem::take(&mut self.actions) {
            let Some(action) = self.run_app_action(action) else { continue };
            let project_before = self.state.game.project_root.clone();
            commands::execute(&mut self.state, action, &ctx);
            if self.state.game.project_root != project_before {
                self.project_generation += 1;
            }
        }

        if self.state.trust_request.is_some() {
            ctx.request_repaint();
        }

        self.sync_active_scatter();
        if self.state.tool != self.last_tool {
            reveal_for_tool(&mut self.dock, self.state.tool);
            if self.state.tool != ToolKind::Scatter {
                self.state.scatter_eyedropper = false;
            }

            self.last_tool = self.state.tool;
        }

        if let Some(bounds) = self.state.focus_request.take() {
            for v in &mut self.viewports {
                v.focus(&bounds);
            }
        }

        self.drive_mouse_look(&ctx);

        self.prefs_window(&ctx);
        self.close_dialog(&ctx);
        self.close_tab_dialog(&ctx);
        for url in panels::take_open_urls(&ctx) {
            panels::open_link(&mut self.state, &ctx, &url);
        }

        panels::copy_unopened_links(&mut self.state, &ctx);
        crate::theme::paint_focus_ring(&ctx, crate::theme::colors());

        self.state.tick_autosave();
        self.state.poll_live_link();
        commands::poll_play(&mut self.state);
        if self.state.poll_terrain3d() {
            ctx.request_repaint_after(crate::terrain3d::POLL_EVERY);
        }

        self.finish_input_script(&ctx);
        self.ui_had_focus = ctx.egui_wants_keyboard_input();
        self.manual_under_pointer = help::take_hovered(&ctx);

        let title = format!("{}, TrenchDot", self.state.doc.title());
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        // eframe paints after this returns, and egui-wgpu panics on a lost device, so a loss found by this frame's own
        // renders has to end the session here.
        self.quit_if_gpu_lost();
    }

    fn persist_egui_memory(&self) -> bool {
        self.keep_prefs
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if self.keep_prefs {
            eframe::set_value(storage, "prefs", &stored_prefs(&self.state.prefs, self.run_ports));
            // A maximized view is a temporary state, the next launch starts from the layout it replaced.
            eframe::set_value(storage, DOCK_KEY, self.maximized.as_ref().unwrap_or(&self.dock));
            eframe::set_value(storage, DOCK_VERSION_KEY, &DOCK_VERSION);
        }
    }
}

/// The preferences as they are saved: a port from the command line holds for the run only, unless Preferences changed
/// it since.
fn stored_prefs(prefs: &Prefs, run_ports: [Option<(u16, u16)>; 2]) -> Prefs {
    let mut stored = prefs.clone();
    for (port, run) in [&mut stored.live_link_port, &mut stored.hot_reload_port].into_iter().zip(run_ports) {
        if let Some((given, before)) = run
            && *port == given
        {
            *port = before;
        }
    }

    stored
}

/// A menu item or palette entry is clicked over whatever view lies beneath it, so only a pointer with nothing on top
/// of the view picks it.
fn under_pointer(hovered: bool, rect: egui::Rect, pointer: Option<egui::Pos2>, over_window: bool) -> bool {
    hovered || (!over_window && pointer.is_some_and(|p| rect.contains(p)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_menu_over_a_view_does_not_make_it_the_view_under_the_pointer() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, 100.0));
        let inside = Some(egui::pos2(50.0, 50.0));
        assert!(super::under_pointer(false, rect, inside, false), "a key pressed as the pointer arrives counts");
        assert!(!super::under_pointer(false, rect, inside, true), "a Brush menu or palette entry over the view does not");
        assert!(super::under_pointer(true, rect, inside, true));
        assert!(!super::under_pointer(false, rect, Some(egui::pos2(150.0, 50.0)), false));
    }

    use super::*;
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;

    fn language_harness(language: &str) -> egui_kittest::Harness<'static, Prefs> {
        let prefs = Prefs { language: language.into(), fly_speed: 77.0, ..Prefs::default() };
        egui_kittest::Harness::builder().with_size(egui::vec2(700.0, 500.0)).build_ui_state(
            |ui, prefs: &mut Prefs| {
                crate::i18n::set(prefs.lang());
                egui::Grid::new("language_rows").num_columns(2).show(ui, |ui| language_pref(ui, prefs));
            },
            prefs,
        )
    }

    #[test]
    fn the_language_row_picks_a_language_and_switches_its_own_words() {
        let _reset = crate::i18n::scope(crate::i18n::Lang::En);
        let mut harness = language_harness("en");
        harness.run();
        assert!(harness.query_by_label("Language").is_some());
        assert!(harness.query_by_label("Translations are written by AI and not checked by native speakers.").is_some());
        assert!(harness.query_by_label_contains("(Language)").is_none(), "English needs no pointer back");

        assert_eq!(harness.get_by_role(Role::ComboBox).value().as_deref(), Some("English"));
        harness.get_by_role(Role::ComboBox).click();
        harness.run();
        for name in ["Deutsch", "Français", "Español", "Português", "Русский", "简体中文", "日本語"] {
            assert!(harness.query_by_label(name).is_some(), "{name} is not in the list");
        }

        assert!(harness.query_by_label("English").is_some(), "the entry for the current language");

        harness.get_by_label("Deutsch").click();
        harness.run();
        harness.run();
        assert_eq!(harness.state().language, "de");
        assert_eq!(harness.state().fly_speed, 77.0, "the other preferences stay");
        assert!(harness.query_by_label("Sprache (Language)").is_some());
        assert!(harness.query_by_label("Language").is_none());
        assert!(harness.query_by_label_contains("Muttersprachlern").is_some());
        assert_eq!(harness.get_by_role(Role::ComboBox).value().as_deref(), Some("Deutsch"));

        harness.get_by_role(Role::ComboBox).click();
        harness.run();
        harness.get_by_label("日本語").click();
        harness.run();
        harness.run();
        assert_eq!(harness.state().language, "ja");
        assert!(harness.query_by_label("言語 (Language)").is_some());
    }

    #[test]
    fn the_language_list_shows_every_language_at_the_editor_spacing() {
        let _reset = crate::i18n::scope(crate::i18n::Lang::En);
        let prefs = Prefs { language: "en".into(), ..Prefs::default() };
        let mut harness = egui_kittest::Harness::builder().with_size(egui::vec2(700.0, 500.0)).build_ui_state(
            |ui, prefs: &mut Prefs| {
                crate::theme::install(ui.ctx());
                egui::Grid::new("language_rows").num_columns(2).show(ui, |ui| language_pref(ui, prefs));
            },
            prefs,
        );
        harness.run();
        harness.get_by_role(Role::ComboBox).click();
        harness.run();
        harness.run();
        let list = harness.get_by_label("English").rect();
        let last = harness.get_by_label("日本語").rect();
        harness.get_by_label("日本語").click();
        harness.run();
        harness.run();
        assert_eq!(harness.state().language, "ja", "the last entry sits {} points below the first, scrolled out of the popup", last.min.y - list.min.y);
    }

    #[test]
    fn an_unknown_saved_language_shows_english_and_is_kept_until_one_is_picked() {
        let _reset = crate::i18n::scope(crate::i18n::Lang::En);
        let mut harness = language_harness("xx");
        harness.run();
        harness.run();
        assert_eq!(harness.state().language, "xx", "drawing the row does not rewrite it");
        assert!(harness.query_by_label("Language").is_some());
        assert_eq!(harness.get_by_role(Role::ComboBox).value().as_deref(), Some("English"));

        harness.get_by_role(Role::ComboBox).click();
        harness.run();
        harness.get_by_label("English").click();
        harness.run();
        assert_eq!(harness.state().language, "en", "picking English replaces the unknown code");
    }

    #[test]
    fn the_fonts_reload_only_when_the_han_order_changes() {
        use crate::i18n::Lang;
        let _reset = crate::i18n::scope(Lang::En);
        let ctx = egui::Context::default();
        let mut japanese_first = false;
        let mut sync = |lang| {
            let before = japanese_first;
            sync_language(&ctx, lang, &mut japanese_first);
            assert_eq!(crate::i18n::current(), lang);
            before != japanese_first
        };
        assert!(!sync(Lang::De));
        assert!(!sync(Lang::ZhHans));
        assert!(sync(Lang::Ja));
        assert!(!sync(Lang::Ja));
        assert!(sync(Lang::Ru), "leaving Japanese puts the Chinese forms first again");
        assert!(!sync(Lang::En));
    }

    #[test]
    fn ports_from_the_command_line_are_never_saved() {
        let mut prefs = Prefs { live_link_port: 45001, hot_reload_port: 45002, ..Default::default() };
        let run_ports = [Some((45001, 7842)), Some((45002, 7843))];
        let stored = stored_prefs(&prefs, run_ports);
        assert_eq!((stored.live_link_port, stored.hot_reload_port), (7842, 7843));
        prefs.hot_reload_port = 46000;
        let stored = stored_prefs(&prefs, run_ports);
        assert_eq!((stored.live_link_port, stored.hot_reload_port), (7842, 46000), "a port changed in Preferences is kept");
        assert_eq!(stored_prefs(&prefs, [None, None]).live_link_port, 45001);
    }

    #[test]
    fn view_layouts_show_one_two_or_four_views() {
        let mut dock = default_dock();
        assert_eq!(open_views(&dock).len(), 4);
        let panels = |d: &DockState<Tab>| d.iter_all_tabs().filter(|(_, t)| !matches!(t, Tab::View(_))).count();
        let panel_count = panels(&dock);

        set_views(&mut dock, &[2]);
        assert_eq!(open_views(&dock), [2], "a single view fills the view area");
        assert_eq!(panels(&dock), panel_count, "the panels stay where they were");
        assert!(view_grid(dock.main_surface()).is_none());

        set_views(&mut dock, &[0, 1]);
        let mut open = open_views(&dock);
        open.sort_unstable();
        assert_eq!(open, [0, 1]);

        set_views(&mut dock, &[0, 1, 2, 3]);
        assert!(view_grid(dock.main_surface()).is_some(), "four views make the same 2x2 grid as the default, so the grid corner drags them");
        let mut open = open_views(&dock);
        open.sort_unstable();
        assert_eq!(open, [0, 1, 2, 3]);
        assert_eq!(panels(&dock), panel_count);
        assert!(valid_dock(&dock));
    }

    #[test]
    fn view_tabs_close_while_another_view_is_open() {
        assert!(view_closeable(&Tab::View(1), 4), "the Top, Front and Side tabs close like panels");
        assert!(!view_closeable(&Tab::View(0), 1), "the last view never closes");
        assert!(view_closeable(&Tab::Outliner, 1));

        let mut dock = default_dock();
        let path = dock.find_tab(&Tab::View(3)).unwrap();
        dock.remove_tab(path);
        assert_eq!(open_views(&dock).len(), 3);
        assert!(valid_dock(&dock), "a layout with a closed view is still saved and restored");
        let mut open = open_views(&dock);
        open.push(3);
        open.sort_unstable();
        set_views(&mut dock, &open);
        assert!(dock.find_tab(&Tab::View(3)).is_some(), "View > Views brings it back");
        assert!(view_grid(dock.main_surface()).is_some());
    }

    #[test]
    fn mesh_menu_groups_cover_every_op() {
        let grouped: Vec<MeshOp> = MESH_OP_GROUPS.iter().flat_map(|(_, ops)| ops.iter().copied()).collect();
        assert_eq!(grouped.len(), MeshOp::ALL.len());
        assert!(MeshOp::ALL.iter().all(|op| grouped.contains(op)));
    }

    #[test]
    fn side_panels_keep_their_width_in_a_narrow_window() {
        let fractions = |window: f32| {
            let mut dock = default_dock();
            let tree = dock.main_surface_mut();
            for i in 0..tree.len() {
                if let Node::Horizontal(s) | Node::Vertical(s) = &mut tree[NodeIndex(i)] {
                    s.rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(window, 500.0));
                }
            }

            keep_panels_wide(tree);
            let fraction = |i: NodeIndex| split_node(&tree[i]).unwrap().fraction;
            let [grid, _, _] = view_grid(tree).unwrap();
            (fraction(NodeIndex::root()), fraction(NodeIndex::root().left()), fraction(grid))
        };

        let (inspector, outliner, grid) = fractions(900.0);
        assert!(((1.0 - inspector) * 900.0 - PANEL_MIN_WIDTH).abs() < 0.01, "the Inspector side grows to the minimum");
        assert!((outliner * 900.0 - PANEL_MIN_WIDTH).abs() < 0.01, "the Outliner side grows to the minimum");
        assert_eq!(grid, 0.5, "a split between views is left alone");
        assert_eq!(fractions(2000.0).0, 0.78, "a panel already wide enough keeps its size");
        assert!((fractions(600.0).0 - 2.0 / 3.0).abs() < 1e-6, "a window too narrow for the minimum gives a panel a third");
    }

    #[test]
    fn saved_dock_layouts_round_trip_and_bad_ones_are_rejected() {
        let mut dock = default_dock();
        if let Node::Horizontal(split) = &mut dock.main_surface_mut()[NodeIndex::root()] {
            split.fraction = 0.6;
        }

        let text = ron::to_string(&dock).unwrap();
        let loaded: DockState<Tab> = ron::from_str(&text).unwrap();
        assert!(valid_dock(&loaded));
        assert!(matches!(&loaded.main_surface()[NodeIndex::root()], Node::Horizontal(s) if s.fraction == 0.6));
        assert_eq!(loaded.iter_all_tabs().count(), dock.iter_all_tabs().count());

        assert!(!valid_dock(&DockState::new(vec![Tab::View(7)])));
        assert!(!valid_dock(&DockState::new(vec![Tab::View(0), Tab::View(0)])));
        assert!(!valid_dock(&DockState::new(vec![Tab::Outliner])));
    }

    #[test]
    fn migration_adds_the_models_tab_next_to_materials() {
        // A layout saved before the Models tab existed: Materials but no Models.
        let mut dock = DockState::new(vec![Tab::View(0)]);
        dock.main_surface_mut().split_below(NodeIndex::root(), 0.7, vec![Tab::Materials]);
        assert!(dock.find_tab(&Tab::Models).is_none());
        ensure_tab(&mut dock, Tab::Models, Tab::Materials);
        let materials = dock.find_tab(&Tab::Materials).expect("materials still there");
        let models = dock.find_tab(&Tab::Models).expect("models added");
        assert_eq!((materials.surface, materials.node), (models.surface, models.node), "models sits in the materials leaf");
        // Running it again does not duplicate the tab.
        ensure_tab(&mut dock, Tab::Models, Tab::Materials);
        assert_eq!(dock.iter_all_tabs().filter(|(_, t)| **t == Tab::Models).count(), 1);
    }

    fn panel_set(dock: &DockState<Tab>) -> Vec<Tab> {
        let mut tabs: Vec<Tab> = dock.iter_all_tabs().map(|(_, t)| *t).filter(|t| !matches!(t, Tab::View(_))).collect();
        tabs.sort_by_key(|t| tab_title(*t));
        tabs
    }

    fn shown_tabs(dock: &DockState<Tab>) -> Vec<Tab> {
        dock.iter_leaves().filter_map(|(_, leaf)| leaf.tabs.get(leaf.active.0).copied()).collect()
    }

    fn same_leaf(dock: &DockState<Tab>, a: Tab, b: Tab) -> bool {
        dock.find_tab(&a).zip(dock.find_tab(&b)).is_some_and(|(a, b)| (a.surface, a.node) == (b.surface, b.node))
    }

    #[test]
    fn the_default_layout_opens_only_the_panels_the_loop_needs() {
        let dock = default_dock();
        assert_eq!(panel_set(&dock), [Tab::Entities, Tab::Inspector, Tab::Issues, Tab::Materials, Tab::Outliner]);
        assert_eq!(open_views(&dock).len(), 4);
        assert!(same_leaf(&dock, Tab::Outliner, Tab::Issues));
        assert!(same_leaf(&dock, Tab::Inspector, Tab::Entities));
        let shown = shown_tabs(&dock);
        for front in [Tab::Outliner, Tab::Inspector, Tab::Materials] {
            assert!(shown.contains(&front), "{front:?} is the front tab of its dock");
        }

        assert!(view_grid(dock.main_surface()).is_some());

        let mut reported = open_panels(&dock);
        reported.sort_unstable();
        assert_eq!(
            reported,
            [("Entities", false), ("Inspector", true), ("Issues", false), ("Materials", true), ("Outliner", true)],
            "get_state lists each panel with whether it is the front tab"
        );
    }

    #[test]
    fn restoring_a_layout_migrates_only_layouts_saved_before_versions() {
        let fresh = restore_dock(None, 0);
        assert_eq!(panel_set(&fresh), panel_set(&default_dock()), "no saved layout gives the default, whatever the version");
        assert_eq!(panel_set(&restore_dock(None, DOCK_VERSION)), panel_set(&default_dock()));

        // A layout saved before Models, Scatter and Prefabs existed.
        let old = || {
            let mut dock = DockState::new(vec![Tab::View(0)]);
            let surface = dock.main_surface_mut();
            let [center, _] = surface.split_right(NodeIndex::root(), 0.78, vec![Tab::Inspector, Tab::Uv]);
            surface.split_below(center, 0.72, vec![Tab::Materials]);
            dock
        };
        let migrated = restore_dock(Some(old()), 0);
        for tab in [Tab::Models, Tab::Prefabs] {
            assert!(same_leaf(&migrated, tab, Tab::Materials), "{tab:?} joins Materials");
        }

        assert!(same_leaf(&migrated, Tab::Scatter, Tab::Inspector));
        assert_eq!(migrated.iter_all_tabs().count(), old().iter_all_tabs().count() + 3);

        let kept = restore_dock(Some(old()), DOCK_VERSION);
        assert_eq!(panel_set(&kept), panel_set(&old()), "a layout this editor saved keeps what was closed");
        assert!(kept.find_tab(&Tab::Models).is_none() && kept.find_tab(&Tab::Scatter).is_none() && kept.find_tab(&Tab::Prefabs).is_none());
    }

    #[test]
    fn closed_panels_reopen_beside_their_home() {
        for (tab, home) in [
            (Tab::History, Tab::Outliner),
            (Tab::Uv, Tab::Inspector),
            (Tab::Scatter, Tab::Inspector),
            (Tab::Models, Tab::Materials),
            (Tab::Prefabs, Tab::Materials),
        ] {
            let mut dock = default_dock();
            assert!(dock.find_tab(&tab).is_none());
            toggle_panel(&mut dock, tab);
            assert!(same_leaf(&dock, tab, home), "{tab:?} opens beside {home:?}");
            assert!(shown_tabs(&dock).contains(&tab), "{tab:?} comes to the front");
            assert_eq!(dock.iter_all_tabs().filter(|(_, t)| **t == tab).count(), 1);
        }

        let mut dock = default_dock();
        let views_leaf = dock.find_tab(&Tab::View(1)).unwrap();
        dock.set_focused_node_and_surface(views_leaf.node_path());
        for tab in [Tab::Inspector, Tab::Entities] {
            let path = dock.find_tab(&tab).unwrap();
            dock.remove_tab(path);
        }

        toggle_panel(&mut dock, Tab::Uv);
        assert!(same_leaf(&dock, Tab::Uv, Tab::View(1)), "with the home closed too the panel opens in the focused leaf");

        let mut dock = default_dock();
        let outliner = dock.find_tab(&Tab::Outliner).unwrap();
        dock.remove_tab(outliner);
        toggle_panel(&mut dock, Tab::Outliner);
        assert!(same_leaf(&dock, Tab::Outliner, Tab::Issues), "a closed Outliner comes back beside Issues");
    }

    #[test]
    fn revealing_a_tab_brings_it_to_the_front_or_back() {
        let mut dock = default_dock();
        let issues = dock.find_tab(&Tab::Issues).unwrap();
        dock.set_active_tab(issues).unwrap();
        assert!(!shown_tabs(&dock).contains(&Tab::Outliner));
        reveal_tab(&mut dock, Tab::Outliner, Tab::Issues);
        assert!(shown_tabs(&dock).contains(&Tab::Outliner), "Rename shows the Outliner hidden behind Issues");

        let outliner = dock.find_tab(&Tab::Outliner).unwrap();
        dock.remove_tab(outliner);
        reveal_tab(&mut dock, Tab::Outliner, Tab::Issues);
        assert!(same_leaf(&dock, Tab::Outliner, Tab::Issues), "a closed Outliner comes back beside Issues");
        assert!(shown_tabs(&dock).contains(&Tab::Outliner));
    }

    #[test]
    fn the_panels_menu_closes_open_panels_and_opens_closed_ones() {
        let mut dock = default_dock();
        assert!(dock.find_tab(&Tab::Inspector).is_some());
        toggle_panel(&mut dock, Tab::Inspector);
        assert!(dock.find_tab(&Tab::Inspector).is_none());
        toggle_panel(&mut dock, Tab::Inspector);
        assert!(dock.find_tab(&Tab::Inspector).is_some());
    }

    #[test]
    fn entering_the_texture_tool_brings_the_inspector_to_the_front() {
        let mut dock = default_dock();
        show_tab(&mut dock, Tab::Entities);
        assert!(shown_tabs(&dock).contains(&Tab::Entities) && !shown_tabs(&dock).contains(&Tab::Inspector));
        reveal_for_tool(&mut dock, ToolKind::Clip);
        assert!(!shown_tabs(&dock).contains(&Tab::Inspector), "a tool with no panel leaves the tabs alone");
        reveal_for_tool(&mut dock, ToolKind::Texture);
        assert!(shown_tabs(&dock).contains(&Tab::Inspector) && !shown_tabs(&dock).contains(&Tab::Entities));

        let path = dock.find_tab(&Tab::Inspector).unwrap();
        dock.remove_tab(path);
        reveal_for_tool(&mut dock, ToolKind::Texture);
        assert!(shown_tabs(&dock).contains(&Tab::Inspector), "a closed Inspector reopens");
        assert_eq!(dock.iter_all_tabs().filter(|(_, t)| **t == Tab::Inspector).count(), 1);
    }

    #[test]
    fn the_logic_graph_opens_with_room_in_the_bottom_dock() {
        let mut dock = default_dock();
        reveal_tab(&mut dock, Tab::Logic, Tab::Materials);
        make_room(&mut dock, Tab::Logic);
        let path = dock.find_tab(&Tab::Logic).unwrap();
        assert_eq!(path.node, dock.find_tab(&Tab::Materials).unwrap().node, "next to Materials");
        let Node::Vertical(split) = &dock[path.surface][path.node.parent().unwrap()] else { panic!("the bottom dock sits below the views") };
        assert!((split.fraction - (1.0 - BOTTOM_ROOM)).abs() < 1e-6);
        assert!(view_grid(dock.main_surface()).is_some(), "the views keep their grid");
    }

    #[test]
    fn outliner_tooltip_names_the_rename_key() {
        let ctx = egui::Context::default();
        let mut prefs = Prefs::default();
        let key = commands::shortcut_text(&ctx, &prefs, &Action::Rename).unwrap();
        assert!(Panel::Outliner.tooltip(&ctx, &prefs).ends_with(&format!("{key} renames the selected object.")));
        assert_eq!(Panel::History.tooltip(&ctx, &prefs), Panel::History.help());

        prefs.key_overrides.insert(Action::Rename.binding_id(), String::new());
        assert_eq!(Panel::Outliner.tooltip(&ctx, &prefs), Panel::Outliner.help(), "no key once it is unbound");
    }

    #[test]
    fn outliner_tooltip_names_the_rename_key_in_every_language() {
        use crate::i18n::{Lang, scope, tr};
        let ctx = egui::Context::default();
        let mut prefs = Prefs::default();
        let key = commands::shortcut_text(&ctx, &prefs, &Action::Rename).unwrap();
        for lang in Lang::ALL {
            let _scope = scope(lang);
            let tip = Panel::Outliner.tooltip(&ctx, &prefs);
            assert!(tip.contains(&key), "{}: {tip}", lang.code());
            assert!(tip.contains(tr(Panel::Outliner.help())), "{}: the panel's own sentence comes first", lang.code());
            assert_eq!(Panel::History.tooltip(&ctx, &prefs), tr(Panel::History.help()));
        }

        prefs.key_overrides.insert(Action::Rename.binding_id(), String::new());
        let _de = scope(Lang::De);
        assert_eq!(Panel::Outliner.tooltip(&ctx, &prefs), tr(Panel::Outliner.help()), "no key once it is unbound");
    }

    #[test]
    fn tool_and_dock_help_stay_short() {
        use crate::i18n::{Lang, scope, tr};
        let ctx = egui::Context::default();
        let prefs = Prefs::default();
        for lang in Lang::ALL {
            let _scope = scope(lang);
            let limit = if matches!(lang, Lang::ZhHans | Lang::Ja) { 84 } else { 140 };
            for (tool, help) in crate::panels::TOOL_HELP.into_iter().chain([("Select", crate::panels::HAMMER_SELECT_HELP)]) {
                let shown = tr(help);
                assert!(shown.chars().count() < limit, "{} {tool}: {} characters", lang.code(), shown.chars().count());
            }

            for panel in Panel::ALL {
                let tip = panel.tooltip(&ctx, &prefs);
                assert!(tip.chars().count() < limit, "{} {panel:?}: {} characters", lang.code(), tip.chars().count());
            }
        }
    }

    #[test]
    fn every_panel_tab_and_menu_has_a_manual_page() {
        for tab in PANEL_TABS {
            assert!(help::url(Topic::Panel(tab_title(tab))).is_some(), "F1 over the {tab:?} tab");
        }

        assert!(help::url(Topic::Panel("View")).is_some());
        for menu in ["File", "Edit", "Brush", "Mesh", "Texture", "Terrain", "Gameplay", "Tools", "View", "Godot"] {
            assert!(help::url(Topic::Menu(menu)).is_some(), "F1 over the {menu} menu");
        }
    }

    /// The manual's menu pages are found by label, so a renamed menu entry would quietly lose its page. Menus only build
    /// their entries while open, so the labels are read from the calls in this file that make them.
    #[test]
    fn every_menu_label_with_a_page_is_still_in_the_menus() {
        let calls = ["menu(ui, ", "item(ui, ", "item_enabled(ui, ", "item_keys(ui, ", "toggle(ui, ", "toggle_enabled(ui, ", "link(ui, "];
        let mut labels = std::collections::BTreeSet::new();
        for line in include_str!("app.rs").lines() {
            for call in calls {
                for (at, _) in line.match_indices(call) {
                    labels.extend(line[at + call.len()..].split('"').nth(1));
                }
            }
        }

        assert!(labels.contains("Open Recent") && labels.contains("Manual"), "{labels:?}");
        for (topic, ..) in help::PAGES {
            if let Topic::Menu(label) = topic {
                assert!(labels.contains(label), "help::PAGES links \"{label}\", which no menu entry is called");
            }
        }
    }

    #[test]
    fn get_state_lists_every_editor_window() {
        fn scan(dir: &std::path::Path, titles: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    scan(&path, titles);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    for call in ["window(", "centered_window("].map(|f| format!("widgets::{f}")) {
                        for (at, _) in text.match_indices(&call) {
                            let rest = &text[at..];
                            if let Some(title) =
                                rest.strip_prefix(&call).and_then(|r| r.split(')').next()).and_then(|r| r.split('"').nth(1)).filter(|t| !t.is_empty())
                            {
                                titles.push(title.to_string());
                            }
                        }
                    }
                }
            }
        }

        let mut titles = Vec::new();
        scan(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut titles);
        assert!(titles.iter().any(|t| t == "Random Fill"), "{titles:?}");
        for title in titles {
            assert!(WINDOW_TITLES.contains(&title.as_str()), "\"{title}\" is missing from WINDOW_TITLES, so get_state does not report it");
        }
    }

    #[test]
    fn finds_the_view_grid_in_the_default_layout() {
        let dock = default_dock();
        let tree = dock.main_surface();
        let [h, left, right] = view_grid(tree).expect("default layout has a 2x2 view grid");
        assert!(matches!(tree[h], Node::Horizontal(_)));
        assert!(matches!((&tree[left], &tree[right]), (Node::Vertical(_), Node::Vertical(_))));
        let views: Vec<Tab> = [left.left(), left.right(), right.left(), right.right()].iter().flat_map(|i| tree[*i].tabs().unwrap().to_vec()).collect();
        assert_eq!(views, vec![Tab::View(0), Tab::View(2), Tab::View(1), Tab::View(3)]);
        assert!(view_grid(DockState::new(vec![Tab::View(0)]).main_surface()).is_none());
    }

    #[test]
    fn grid_corner_keeps_views_visible() {
        assert_eq!(fraction_at(100.0, 1000.0, 600.0), 0.5);
        assert_eq!(fraction_at(100.0, 1000.0, 0.0), MIN_VIEW_SIZE / 1000.0);
        assert_eq!(fraction_at(100.0, 1000.0, 5000.0), 1.0 - MIN_VIEW_SIZE / 1000.0);
        assert_eq!(fraction_at(0.0, 100.0, 90.0), 0.5);
    }

    #[test]
    fn toolbar_icons_follow_the_bar_height_within_limits() {
        let fit = ToolbarFit { icon: 18.0, icons: 30, tools_width: 900.0, project_width: 150.0, content_height: 20.0 };
        assert_eq!(fit.icon_size(20.0, 2000.0, 2.0), icons::TOOLBAR, "default bar height keeps the default size");
        assert_eq!(fit.icon_size(32.0, 2000.0, 2.0), 30.0);
        assert_eq!(fit.icon_size(400.0, 2000.0, 2.0), icons::TOOLBAR_MAX, "capped");
        // 2000 wide leaves 934 spare points, 31 more per icon, so a narrower window limits the size before the height does.
        assert_eq!(fit.icon_size(400.0, 1300.0, 2.0), 25.0);
        assert_eq!(fit.icon_size(400.0, 600.0, 2.0), icons::TOOLBAR, "never below the default, the toolbar wraps instead");
        assert_eq!(fit.max_height(2.0), icons::TOOLBAR_MAX + 2.0);
        let wrapped = ToolbarFit { content_height: 120.0, ..fit };
        assert_eq!(wrapped.max_height(2.0), 120.0, "wrapped rows are never clipped");
        assert_eq!(ToolbarFit { icon: 30.0, ..wrapped }.max_height(2.0), icons::TOOLBAR_MAX + 2.0);
    }

    #[test]
    fn status_bar_counts_leave_out_what_the_map_has_none_of() {
        let stats = crate::scene::SceneStats { brushes: 12, meshes: 0, terrains: 1, entities: 0, triangles: 900 };
        assert_eq!(stats_text(&stats), "12 brushes  1 terrain  900 tris");
        assert_eq!(stats_text(&crate::scene::SceneStats::default()), "");
    }

    fn chip_map() -> (EditorState, [td_doc::NodeId; 5], td_doc::NodeId) {
        let mut state = EditorState::new(Default::default());
        let parent = state.insert_parent();
        let mut brush = |x: f64| {
            let min = glam::DVec3::new(x, 5.0, -3.0);
            let b = td_geom::Brush::from_aabb(&td_core::Aabb::new(min, min + glam::DVec3::new(32.0, 16.0, 8.0)), "dev/grey").unwrap();
            state.doc.edit("Create Brush", |m, _| td_doc::ops::create_brush(m, parent, b))
        };
        let brushes = [brush(7.0), brush(-70.0), brush(100.0), brush(150.0), brush(-130.0)];
        let min = glam::DVec3::new(-200.0, 9.0, 4.0);
        let mesh =
            td_geom::Mesh::from_brush(&td_geom::Brush::from_aabb(&td_core::Aabb::new(min, min + glam::DVec3::new(24.0, 40.0, 8.0)), "dev/grey").unwrap());
        let mesh = state.doc.edit("Create Mesh", |m, _| m.insert(parent, td_doc::NodeKind::Mesh(mesh)));
        (state, brushes, mesh)
    }

    fn chip_for(state: &mut EditorState, faces: &[(td_doc::NodeId, usize)]) -> Option<String> {
        state.doc.select(|_, s| {
            s.clear();
            for (id, face) in faces {
                s.select_face(*id, *face);
            }
        });
        face_chip(&state.doc.map, &state.doc.selection)
    }

    #[test]
    fn face_chip_counts_faces_and_the_brushes_they_sit_on() {
        let (mut state, [a, b, c, ..], _) = chip_map();
        assert_eq!(chip_for(&mut state, &[]), None, "no faces, no chip");
        state.doc.select(|_, s| s.select_node(a));
        assert_eq!(face_chip(&state.doc.map, &state.doc.selection), None, "a selected brush is not a face selection");
        assert_eq!(chip_for(&mut state, &[(b, 4)]).as_deref(), Some("1 face on 1 brush"));
        assert_eq!(chip_for(&mut state, &[(b, 1), (b, 2), (b, 4), (b, 5)]).as_deref(), Some("4 faces on 1 brush"));
        assert_eq!(chip_for(&mut state, &[(a, 0), (a, 3), (c, 3)]).as_deref(), Some("3 faces on 2 brushes"));
        assert_eq!(chip_for(&mut state, &[(a, 0), (b, 0), (c, 0)]).as_deref(), Some("3 faces on 3 brushes"));
        assert_eq!(chip_for(&mut state, &[(a, 0), (a, 1), (a, 2), (a, 3), (a, 4), (a, 5)]).as_deref(), Some("6 faces on 1 brush"));
    }

    #[test]
    fn cached_face_chip_follows_the_selection_and_the_language() {
        let (mut state, [a, b, ..], _) = chip_map();
        let mut cache = FaceChipCache::default();
        chip_for(&mut state, &[(a, 0), (a, 1)]);
        assert_eq!(cache.get(&state).as_deref(), Some("2 faces on 1 brush"));
        assert_eq!(cache.get(&state).as_deref(), Some("2 faces on 1 brush"));
        chip_for(&mut state, &[(a, 0), (b, 1)]);
        assert_eq!(cache.get(&state).as_deref(), Some("2 faces on 2 brushes"));
        {
            let _ru = crate::i18n::scope(crate::i18n::Lang::Ru);
            assert_eq!(cache.get(&state).as_deref(), Some("2 грани на 2 браша"));
        }

        state.doc.select(|_, s| s.clear());
        assert_eq!(cache.get(&state), None);
    }

    #[test]
    fn face_chip_names_meshes_and_falls_back_to_objects_when_they_mix() {
        let (mut state, [a, b, ..], mesh) = chip_map();
        assert_eq!(chip_for(&mut state, &[(mesh, 2)]).as_deref(), Some("1 face on 1 mesh"));
        assert_eq!(chip_for(&mut state, &[(mesh, 1), (mesh, 5), (mesh, 3)]).as_deref(), Some("3 faces on 1 mesh"));
        assert_eq!(chip_for(&mut state, &[(mesh, 1), (a, 2), (a, 5), (b, 5)]).as_deref(), Some("4 faces on 3 objects"));
        assert_eq!(chip_for(&mut state, &[(mesh, 1), (a, 2)]).as_deref(), Some("2 faces on 2 objects"));
    }

    #[test]
    fn russian_face_chip_takes_the_form_of_each_number() {
        let _ru = crate::i18n::scope(crate::i18n::Lang::Ru);
        let (mut state, brushes, _) = chip_map();
        let mut chip = |faces: usize, owners: usize| {
            let picked: Vec<_> = (0..faces).map(|i| (brushes[i % owners], i / owners)).collect();
            chip_for(&mut state, &picked).unwrap()
        };
        assert_eq!(chip(1, 1), "1 грань на 1 браш");
        assert_eq!(chip(3, 3), "3 грани на 3 браша");
        assert_eq!(chip(5, 5), "5 граней на 5 брашей");
        assert_eq!(chip(21, 4), "21 грань на 4 браша");
        assert_eq!(chip(11, 2), "11 граней на 2 браша");
    }

    #[test]
    fn russian_status_bar_counts_take_the_form_of_their_number() {
        let _ru = crate::i18n::scope(crate::i18n::Lang::Ru);
        let counts = |brushes| stats_text(&crate::scene::SceneStats { brushes, ..Default::default() });
        let forms: Vec<String> = [1, 3, 5, 21, 11].into_iter().map(counts).collect();
        let word = |text: &String| text.split_once(' ').map(|(_, w)| w.to_string()).unwrap();
        assert_ne!(word(&forms[0]), word(&forms[1]), "one and few differ");
        assert_ne!(word(&forms[1]), word(&forms[2]), "few and many differ");
        assert_eq!(word(&forms[0]), word(&forms[3]), "21 takes the form of 1");
        assert_eq!(word(&forms[2]), word(&forms[4]), "11 takes the form of 5");
        assert!(forms[0].starts_with("1 ") && forms[1].starts_with("3 ") && forms[2].starts_with("5 "));
    }

    /// A floating window with a number field and a drop down, driven through egui's real input handling.
    struct Dialog {
        ctx: egui::Context,
        had_focus: bool,
        time: f64,
        value: f64,
        choice: u8,
        field: egui::Rect,
        combo: egui::Rect,
    }

    impl Dialog {
        fn frame(&mut self, events: Vec<egui::Event>) -> KeyScope {
            self.time += 0.05;
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
            self.ctx.begin_pass(egui::RawInput { events, time: Some(self.time), screen_rect: Some(screen), ..Default::default() });
            let scope = key_scope(&self.ctx, self.had_focus, false, |_| false);
            egui::Window::new("Dialog").fixed_pos([300.0, 200.0]).show(&self.ctx, |ui| {
                self.field = ui.add(egui::DragValue::new(&mut self.value)).rect;
                self.combo = egui::ComboBox::from_id_salt("choice")
                    .selected_text(self.choice.to_string())
                    .show_ui(ui, |ui| ui.selectable_value(&mut self.choice, 1, "1"))
                    .response
                    .rect;
            });
            self.had_focus = self.ctx.egui_wants_keyboard_input();
            self.ctx.end_pass().drop_without_applying_deltas();
            scope
        }

        fn click(&mut self, pos: egui::Pos2) -> KeyScope {
            let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.frame(vec![button(true)]);
            self.frame(vec![button(false)])
        }

        fn key(&mut self, key: egui::Key) -> KeyScope {
            self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }])
        }
    }

    #[test]
    fn keys_meant_for_a_floating_window_never_reach_the_map() {
        let mut d = Dialog {
            ctx: egui::Context::default(),
            had_focus: false,
            time: 0.0,
            value: 2.0,
            choice: 0,
            field: egui::Rect::NOTHING,
            combo: egui::Rect::NOTHING,
        };
        d.frame(vec![]);
        d.frame(vec![]);
        assert_eq!(d.frame(vec![egui::Event::PointerMoved(egui::pos2(50.0, 50.0))]), KeyScope::Editor, "the pointer over the map");

        let (field, combo) = (d.field.center(), d.combo.center());
        assert_eq!(d.frame(vec![egui::Event::PointerMoved(field)]), KeyScope::WindowHovered, "hovering a window keeps plain keys from the map");
        d.click(field);
        assert_eq!(d.key(egui::Key::Backspace), KeyScope::Ui, "a clicked number field takes the keys");
        assert_eq!(d.key(egui::Key::Tab), KeyScope::Ui);
        d.click(field);
        assert_eq!(d.key(egui::Key::Escape), KeyScope::Ui, "the Escape that leaves the field stays with it");
        assert!(!d.ctx.egui_wants_keyboard_input());
        assert_eq!(d.frame(vec![]), KeyScope::WindowHovered);

        d.click(combo);
        assert_eq!(d.frame(vec![egui::Event::PointerMoved(egui::pos2(50.0, 50.0))]), KeyScope::Ui, "an open drop down takes the keys");
        assert_eq!(d.key(egui::Key::Escape), KeyScope::Ui, "the Escape that closes it does not clear the selection");
        assert_eq!(d.frame(vec![]), KeyScope::Editor, "back to the map once it is closed");

        d.frame(vec![egui::Event::PointerMoved(field)]);
        d.frame(vec![egui::Event::PointerButton { pos: field, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }]);
        d.frame(vec![egui::Event::PointerMoved(egui::pos2(60.0, 60.0))]);
        assert_eq!(d.frame(vec![egui::Event::PointerMoved(egui::pos2(70.0, 60.0))]), KeyScope::WindowHovered, "dragging a number field over the map");
    }

    #[test]
    fn a_selected_menu_choice_draws_its_shortcut_like_its_label() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let frame = || {
            ctx.begin_pass(egui::RawInput::default());
            egui::Area::new(egui::Id::new("menu")).show(&ctx, |ui| ui.add(menu_choice(ui, None, "Select Tool", Some("Q".into()), true)));
            let mut out = ctx.end_pass();
            let shapes = std::mem::take(&mut out.shapes);
            out.drop_without_applying_deltas();
            shapes
        };
        // An area stays hidden on its first pass while it measures itself.
        frame();
        let shapes = frame();
        let shortcut = shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(t) if t.galley.text() == "Q" => {
                let color = t.galley.job.sections[0].format.color;
                Some(t.override_text_color.unwrap_or(if color == egui::Color32::PLACEHOLDER { t.fallback_color } else { color }))
            }
            _ => None,
        });
        assert_eq!(shortcut, Some(ctx.global_style().visuals.selection.stroke.color));
    }

    #[test]
    fn a_key_that_comes_with_the_click_into_a_bar_field_stays_with_it() {
        let ctx = egui::Context::default();
        let (mut value, mut had_focus, mut time) = (48.0, false, 0.0);
        // A number field on the background layer, like the radius in the tool options bar. Returns the scope and where
        // the field is.
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.05;
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
            ctx.begin_pass(egui::RawInput { events, time: Some(time), screen_rect: Some(screen), ..Default::default() });
            let scope = key_scope(&ctx, had_focus, false, |_| false);
            let area = egui::Area::new(egui::Id::new("bar")).order(egui::Order::Background).fixed_pos([100.0, 20.0]);
            let field = area.show(&ctx, |ui| ui.add(egui::DragValue::new(&mut value).prefix(prefix(en!("radius")))).rect).inner;
            had_focus = ctx.egui_wants_keyboard_input();
            ctx.end_pass().drop_without_applying_deltas();
            (scope, field.center())
        };
        frame(vec![]);
        let (_, pos) = frame(vec![]);
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let ctrl_a = egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
        assert_eq!(frame(vec![egui::Event::PointerMoved(pos)]).0, KeyScope::Editor, "plain keys over a bar go to the map");
        frame(vec![button(true)]);
        assert_eq!(frame(vec![button(false), ctrl_a]).0, KeyScope::Ui, "not Select All");
        assert!(ctx.egui_wants_keyboard_input(), "the field took the focus");
    }

    #[derive(Default)]
    struct MenuProbe {
        actions: Vec<Action>,
        under_pointer: Option<String>,
    }

    #[test]
    fn edit_groups_menu_holds_the_mirror_commands() {
        let mut state = EditorState::new(Prefs::default());
        let layer = state.doc.map.default_layer();
        let bounds = td_core::Aabb::new(td_core::DVec3::new(8.0, 2.0, -4.0), td_core::DVec3::new(40.0, 34.0, 20.0));
        let brush = state.doc.edit("brush", |m, _| m.insert(layer, td_doc::NodeKind::Brush(td_geom::Brush::from_aabb(&bounds, "wall").unwrap())));
        state.doc.select(|_, s| s.select_node(brush));
        let mut harness = egui_kittest::Harness::builder().with_size(egui::vec2(500.0, 500.0)).build_ui_state(
            |ui, p: &mut (MenuProbe, EditorState)| {
                let mut m = MenuCx { ctx: ui.ctx().clone(), shortcuts: Vec::new(), actions: &mut p.0.actions };
                groups_menu(ui, &mut m, &mut p.1);
            },
            (MenuProbe::default(), state),
        );
        harness.run();
        for name in ["Mirror Linked X", "Mirror Linked Y", "Mirror Linked Z", "Apply Mirror", "Mirror Plane", "Select Linked Groups"] {
            harness.get_by_label_contains(name);
        }

        harness.get_by_label("Mirror Linked Z").click();
        harness.run();
        assert_eq!(harness.state().0.actions, [Action::MirrorLinked { axis: 2, gap: 0.0 }]);
        assert_eq!(
            include_str!("app.rs").matches(["Mirror Linked", " {axis}"].concat().as_str()).count(),
            1,
            "the mirror commands are no longer in Edit > Transform"
        );
    }

    #[test]
    fn a_translated_menu_item_draws_german_and_keeps_the_english_manual_page() {
        use crate::i18n::{Lang, scope, test_catalogue};
        let _cat = test_catalogue(
            Lang::De,
            r#"{ "Convert Textures (VTF/VMT, WAD, WAL)…": "Texturen konvertieren (VTF/VMT, WAD, WAL)…",
                 "Flip {axis}": "{axis} spiegeln", "Cut": "Ausschneiden" }"#,
        );
        let _de = scope(Lang::De);
        let mut harness = egui_kittest::Harness::builder().with_size(egui::vec2(500.0, 300.0)).build_ui_state(
            |ui, p: &mut MenuProbe| {
                let mut m = MenuCx { ctx: ui.ctx().clone(), shortcuts: Vec::new(), actions: &mut p.actions };
                m.item(ui, None, en!("Convert Textures (VTF/VMT, WAD, WAL)…"), Action::ConvertTextures);
                m.item(ui, None, &msg!("Flip {axis}", axis = "Y"), Action::Flip { axis: 1 });
                m.item_keys(ui, None, en!("Cut"), "Ctrl+X", Action::Cut);
                p.under_pointer = help::take_hovered(ui.ctx());
            },
            MenuProbe::default(),
        );
        harness.run();
        assert!(harness.query_by_label("Convert Textures (VTF/VMT, WAD, WAL)…").is_none());
        assert!(harness.query_by_label_contains("Cut").is_none());
        assert!(harness.query_by_label("Y spiegeln").is_some());
        assert!(harness.query_by_label_contains("Ausschneiden").is_some());

        harness.get_by_label("Texturen konvertieren (VTF/VMT, WAD, WAL)…").hover();
        harness.run();
        let page = help::url(Topic::Menu("Convert Textures (VTF/VMT, WAD, WAL)…")).unwrap();
        assert_eq!(harness.state().under_pointer.as_deref(), Some(page.as_str()), "F1 opens the English page");

        harness.get_by_label("Y spiegeln").hover();
        harness.run();
        assert_eq!(harness.state().under_pointer, None, "a dynamic label has no page");
        harness.get_by_label("Y spiegeln").click();
        harness.run();
        assert_eq!(harness.state().actions, [Action::Flip { axis: 1 }]);
    }

    struct SwitchProbe {
        preset: &'static str,
        mode: SelectMode,
        asked: Vec<Action>,
    }

    fn switch_harness(preset: &'static str, mode: SelectMode) -> egui_kittest::Harness<'static, SwitchProbe> {
        egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 80.0)).build_ui_state(
            |ui, p: &mut SwitchProbe| {
                ui.horizontal(|ui| {
                    let (asked, _) = select_mode_switch(ui, p.preset, p.mode, |label, _| label.to_string());
                    p.asked.extend(asked);
                });
            },
            SwitchProbe { preset, mode, asked: Vec::new() },
        )
    }

    #[test]
    fn the_object_and_face_switch_only_exists_with_the_blender_preset() {
        for preset in ["trenchbroom", "hammer"] {
            let mut harness = switch_harness(preset, SelectMode::Object);
            harness.run();
            assert!(harness.query_by_label("Object").is_none(), "{preset}");
            assert!(harness.query_by_label("Face").is_none(), "{preset}");
        }

        let mut harness = switch_harness("blender", SelectMode::Object);
        harness.run();
        assert!(harness.query_by_label("Object").is_some());
        harness.get_by_label("Face").click();
        harness.run();
        assert_eq!(harness.state().asked, [Action::FaceMode]);
        harness.get_by_label("Object").click();
        harness.run();
        assert_eq!(harness.state().asked, [Action::FaceMode, Action::ObjectMode]);
    }

    #[test]
    fn the_mouse_help_names_the_face_click_of_the_keymap_preset() {
        let lines = |preset| mouse_help(preset).lines().map(str::to_string).collect::<Vec<_>>();
        let tb = lines("trenchbroom");
        let blender = lines("blender");
        let hammer = lines("hammer");
        assert_eq!(hammer.len(), 6);
        assert_eq!(hammer[..2], blender[..2]);
        assert_eq!(hammer[1], tb[1]);
        assert!(tb[0].contains("Q and X") && tb[0].contains("Alt+right drag orbits"), "{}", tb[0]);
        assert_eq!(hammer[3..4], tb[3..4]);
        assert_eq!(hammer[5], tb[5]);
        assert!(hammer[2].ends_with("Drag empty space in 2D to draw a selection box"), "{}", hammer[2]);
        assert!(hammer[4].contains("Shift+drag copies the selection") && hammer[4].contains("Texture tool"), "{}", hammer[4]);
        assert!(!hammer[4].contains("pushes"), "{}", hammer[4]);
        assert_eq!(tb.len(), 6);
        assert_eq!(blender.len(), 6);
        assert!(tb[4].starts_with("Shift+click selects faces, Shift+drag a face pushes it"), "{}", tb[4]);
        assert!(blender[4].starts_with("Click (Face mode) selects faces and E extrudes them into new brushes"), "{}", blender[4]);
        assert!(blender[4].contains("Shift+drag a face pushes it, Ctrl+Shift+drag extrudes"), "{}", blender[4]);
        assert!(!tb[4].contains("E extrudes") && !hammer[4].contains("E extrudes"), "only Blender binds E");
        assert_eq!(tb[1..4], blender[1..4]);
        assert!(tb[2].contains("double click opens"), "{}", tb[2]);
        assert_eq!(tb[5], blender[5]);
        let _de = crate::i18n::scope(crate::i18n::Lang::De);
        assert!(mouse_help("trenchbroom").contains("Shift+Klick"), "{}", mouse_help("trenchbroom"));
    }
}
