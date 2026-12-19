use egui::{Key, KeyboardShortcut, Modifiers};
use td_core::{Aabb, DVec2, DVec3, NodeId};
use td_doc::ops;
use td_doc::{Document, format};

use crate::i18n::{self, Lang, Msg, en, msg, msg_n, tr, tr_n, trf};
use crate::mesh_tool::MeshOp;
use crate::mouse_map::{ClickRule, chord_label};
use crate::state::{EditorState, Prefs, SelectMode, Shade};
use crate::tools::ToolKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelImport {
    /// One editable mesh node with the model's UVs.
    Mesh,
    /// Every cube becomes a brush with matching Valve UVs.
    Brushes,
    /// A prop entity that references the model file.
    Prop,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    NewMap,
    OpenMap,
    /// Opens this map in a tab, without a file dialog.
    OpenMapFile(std::path::PathBuf),
    OpenProject,
    Save,
    SaveAs,
    Undo,
    Redo,
    RepeatLast,
    Delete,
    Duplicate,
    /// Names the selected object in its Outliner row.
    Rename,
    SelectAll,
    SelectNone,
    /// Escape: leaves the active tool, or clears the selection when the Select tool is active.
    Cancel,
    SelectInverse,
    SelectBrushFaces,
    /// Blender preset: 1, turns the selected faces into their brushes and meshes and picks whole objects from now on.
    ObjectMode,
    /// Blender preset: 3, turns the selected brushes and meshes into their faces and picks single faces from now on.
    FaceMode,
    /// Blender preset: E, pulls the selected brush faces out into new brushes with a modal length.
    ExtrudeFaces,
    /// Blender preset: A, selects every object in Object mode and every face in Face mode.
    SelectAllInMode,
    SelectTouching,
    SelectInside,
    SelectSiblings,
    SelectSameMaterial,
    Group,
    Ungroup,
    HideSelected,
    IsolateSelected,
    UnhideAll,
    LockSelected,
    UnlockAll,
    GridDown,
    GridUp,
    /// TrenchBroom's number keys, 1 to 9 for a grid of 1 to 256 units.
    SetGrid(u8),
    ToggleSnap,
    ToggleUvLock,
    ToggleTransformGizmo,
    ToggleBoxSelect,
    ToggleXray,
    ToggleGodotOverlays,
    /// Hides the faces the build drops because they face the void.
    ToggleVoidPreview,
    ToggleTerrainLod,
    /// Shows where an agent can walk, baked by the connected Godot editor.
    ToggleWalkable,
    ToggleTextured,
    SetShade(Shade),
    /// Opens the Bake Lighting window.
    BakeLighting,
    /// Which of the baked maps the Baked view shows.
    SetBakeView(crate::bake::View),
    SetTheme(crate::state::UiTheme),
    SetLanguage(crate::i18n::Lang),
    CsgSubtract,
    CsgMerge,
    CsgIntersect,
    CsgHollow,
    BridgeFaces,
    Rotate {
        axis: usize,
        degrees: f64,
    },
    Flip {
        axis: usize,
    },
    /// Flips along the screen axis of the view the key was pressed in, the app turns it into [`Action::Flip`].
    FlipHorizontal,
    FlipVertical,
    /// Copies the selection as a linked group mirrored across a plane on one axis, the halves `gap` map units apart.
    MirrorLinked {
        axis: usize,
        gap: f64,
    },
    /// Moves the halves of the selected mirrored pairs, on `axis` or every axis, to `gap` map units apart.
    SetMirrorGap {
        axis: Option<usize>,
        gap: f64,
    },
    /// Moves the partner of a selected mirrored half that was slid along the plane back across from it.
    MirrorAgain,
    /// Bakes the selected mirrored halves into plain geometry, joining halves that meet within `distance` map units.
    ApplyMirror {
        distance: f64,
    },
    /// Lines the selected objects up on one axis, each object counting as one unit.
    Align {
        axis: usize,
        to: ops::AlignTo,
    },
    /// Spaces three or more selected objects evenly along one axis.
    Distribute {
        axis: usize,
    },
    /// Moves each selected object straight down until it rests on the brush, terrain or object under it.
    DropToFloor,
    SnapToWall,
    SetTool(ToolKind),
    FocusSelection,
    CreateBrushEntity(String),
    CreatePointEntity {
        classname: String,
        at: Option<DVec3>,
    },
    /// Lines the entities up along `row`, resting on the surface facing `normal`. Brush entities get a box brush.
    PlaceEntities {
        classnames: Vec<String>,
        at: Option<DVec3>,
        normal: Option<DVec3>,
        row: DVec3,
    },
    MoveToWorld,
    TieToEntity,
    MoveToLayer(NodeId),
    AddLayer,
    SnapVertices,
    ApplyMaterial(String),
    Paste(String),
    /// Paste when the pointer is not over a view, so there is no place to put it: one grid step from where it was
    /// copied, like Duplicate.
    PasteBeside(String),
    Copy,
    Cut,
    OpenGroup,
    CloseGroup,
    ReloadProject,
    CreateBrushFromBounds,
    Nudge(DVec3),
    /// TrenchBroom's Ctrl+arrows, a copy of the selection moved by the offset.
    DuplicateMove(DVec3),
    CreatePrefab,
    InsertPrefab,
    ExplodeInstances,
    OpenPrefab,
    ShowCommandPalette,
    ShowToolsPopup,
    ShowShapeDialog,
    ShowSweepDialog,
    ShowArrayDialog,
    ShowBevelDialog,
    ShowRoofDialog,
    ShowAutoMaterialsDialog,
    ShowTransformDialog,
    ShowFindDialog,
    ShowSplineDialog,
    ShowTrimDialog,
    ShowRandomFillDialog,
    ShowTerrainDialog,
    ShowTerrain3DDialog,
    SendTerrain3D,
    ShowKeymap,
    ShowUvEditor,
    OpenGodotEditor,
    RunGodotProject,
    /// Brings the Godot editor that has this project open to the front.
    FocusGodot,
    /// Full build in Godot of the map as shown here, saved or not.
    BuildInGodot,
    ToggleLiveMode,
    CreateDisplacement(u8),
    RemoveDisplacement,
    SewDisplacements,
    ImportQuakeMap,
    ExportQuakeMap,
    ExportQuakeMapCordon,
    /// Open the options of the export for Blender and other 3D tools, set to glTF binary or OBJ.
    ExportGlb,
    ExportObj,
    ImportVmf,
    /// Turns a folder of Valve, Quake or Half-Life textures into project PNGs and materials.
    ConvertTextures,
    ImportModel(ModelImport),
    /// Drops a model from the Models panel into the scene as an editable mesh at `at`.
    PlaceModel {
        path: std::path::PathBuf,
        at: DVec3,
    },
    ReloadModels,
    /// Lays a decal sheet (a quad blended over what is behind it) on a surface, facing along `normal`.
    CreateDecal {
        material: String,
        at: DVec3,
        normal: DVec3,
        /// Width and height in map units, one metre square when unset.
        size: Option<[f64; 2]>,
    },
    ConvertToMesh,
    ConvertToBrushes,
    JoinMeshes,
    /// Enters mesh editing, converting selected brushes first.
    EditMesh,
    /// Tab: edits the selection where it stands, meshes in the Mesh tool and brushes in the Vertex tool, or goes back
    /// to Select. Never converts, a reflex key press must not change what the objects are.
    ToggleEditMode,
    MeshOp(MeshOp),
    DuplicateLinked,
    SelectLinkedGroups,
    UnlinkGroups,
    SetCordonFromSelection,
    ToggleCordon,
    ClearCordon,
    StoreCamera(u8),
    RecallCamera(u8),
    NewTab,
    CloseTab,
    NextTab,
    HotspotTexture,
    TerrainFlatten,
    TerrainAutoPaint,
    Justify(td_geom::Justify),
    ToggleTreatAsOne,
    /// Projects the selected faces straight along the 3D camera.
    AlignTextureToView,
    ResetTexture,
    CopyAlignment,
    PasteAlignment,
    /// World units per texture pixel.
    TexelDensity(f64),
    MeshUv(crate::texture_ops::MeshUvKind),
    ShowHotspotEditor,
    /// Opens the hotspot editor on this material.
    EditHotspots(String),
    ReloadMaterials,
    /// Makes a scatter set the one the scatter tool paints into.
    ActivateScatter(NodeId),
    /// An empty scatter set on a new layer, to drop models into.
    NewScatterSet,
    ScatterFill,
    /// A new scatter set holding a built-in preset.
    ScatterPreset(String),
    ShowScatterPanel,
    /// Opens the content wizard on the nature models.
    InstallNatureModels,
    /// Opens the content wizard, which adds the nature models or the demo to the project.
    ShowProjectContent,
    /// Opens the setup wizard on the TrenchDot addon, which it installs, updates or enables.
    ShowAddonSetup,
    /// Copies the Gameplay entities pack from the addon into the project, or updates the files nobody edited.
    InstallGameplayEntities,
    /// Replaces the selected scatter sets with prop entities.
    ScatterToEntities,
    /// Uses the current material as the blend material of the selected faces.
    SetBlendMaterial,
    ClearBlendMaterial,
    /// Sets how the blend material of the selected faces repeats, for painting paths that do not look tiled.
    SetBlendTiling {
        detile: f64,
        uv_scale: f64,
        sharpen: f64,
    },
    MakeDoor {
        kind: crate::entity_wizards::DoorKind,
        trigger: bool,
    },
    /// Selected brushes become a lift travelling up by their height plus the grid.
    MakePlatform,
    /// Opens the link dialog for the two selected entities.
    ShowLinkDialog,
    ShowLogicGraph,
    /// A trigger volume of this class around the selection bounds.
    VolumeAroundSelection(String),
    ShowReference,
    ShowPreferences,
    CheckForUpdates,
    /// Fills the view area with the view under the pointer, or brings the other views back.
    ToggleMaximizeView,
    /// Turns the 3D view under the pointer with the mouse alone, no button held, until a click, Esc or the key again.
    ToggleMouseLook,
    /// Shows 1, 2 or 4 views.
    ViewLayout(u8),
    /// Closes or reopens one of the four views.
    ToggleView(usize),
    UiScaleUp,
    UiScaleDown,
    UiScaleReset,
}

impl Action {
    /// The name of the command in English, for the keymap, undo labels and tests.
    pub fn label(&self) -> String {
        let _en = i18n::scope(Lang::En);
        self.title()
    }

    /// The name of the command in the editor's language. No catch-all arm, so a new action has to be named.
    pub fn title(&self) -> String {
        let text = match self {
            Action::NewMap => en!("New Map"),
            Action::OpenMap => en!("Open Map"),
            Action::OpenMapFile(path) => {
                return trf!("Open {name}", name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| tr("Map").into()));
            }
            Action::OpenProject => en!("Open Godot Project"),
            Action::Save => en!("Save"),
            Action::SaveAs => en!("Save As"),
            Action::Undo => en!("Undo"),
            Action::Redo => en!("Redo"),
            Action::RepeatLast => en!("Repeat Last"),
            Action::Delete => en!("Delete"),
            Action::Duplicate => en!("Duplicate"),
            Action::Rename => en!("Rename"),
            Action::SelectAll => en!("Select All"),
            Action::SelectNone => en!("Select None"),
            Action::Cancel => en!("Cancel"),
            Action::SelectInverse => en!("Select Inverse"),
            Action::SelectBrushFaces => en!("Select Brush Faces"),
            Action::ObjectMode => en!("Object Mode"),
            Action::FaceMode => en!("Face Mode"),
            Action::ExtrudeFaces => en!("Extrude Faces"),
            Action::SelectAllInMode => en!("Select All in Current Mode"),
            Action::SelectTouching => en!("Select Touching"),
            Action::SelectInside => en!("Select Inside"),
            Action::SelectSiblings => en!("Select Siblings"),
            Action::SelectSameMaterial => en!("Select Same Material"),
            Action::Group => en!("Group"),
            Action::Ungroup => en!("Ungroup"),
            Action::HideSelected => en!("Hide Selected"),
            Action::IsolateSelected => en!("Isolate Selected"),
            Action::UnhideAll => en!("Show All"),
            Action::LockSelected => en!("Lock Selected"),
            Action::UnlockAll => en!("Unlock All"),
            Action::GridDown => en!("Smaller Grid"),
            Action::GridUp => en!("Larger Grid"),
            Action::SetGrid(n) => return trf!("Grid {grid}", grid = grid_step(*n)),
            Action::ToggleSnap => en!("Toggle Snap to Grid"),
            Action::ToggleUvLock => en!("Toggle UV Lock"),
            Action::ToggleTransformGizmo => en!("Toggle Transform Gizmo"),
            Action::ToggleBoxSelect => en!("Box Select"),
            Action::ToggleXray => en!("X-Ray"),
            Action::ToggleGodotOverlays => en!("Toggle Godot Overlays"),
            Action::ToggleVoidPreview => en!("Preview void culling"),
            Action::ToggleTerrainLod => en!("Toggle Terrain Level of Detail"),
            Action::ToggleWalkable => en!("Toggle Walkable Area"),
            Action::ToggleTextured => en!("Cycle Shading"),
            Action::SetShade(s) => return trf!("Shading: {shade}", shade = tr(s.title())),
            Action::BakeLighting => en!("Bake Lighting"),
            Action::SetBakeView(v) => return trf!("Baked View: {view}", view = tr(v.label())),
            Action::SetTheme(t) => return trf!("Theme: {theme}", theme = tr(t.label())),
            Action::SetLanguage(l) => return trf!("Language: {name}", name = l.name()),
            Action::CsgSubtract => en!("CSG Subtract"),
            Action::CsgMerge => en!("CSG Convex Merge"),
            Action::CsgIntersect => en!("CSG Intersect"),
            Action::CsgHollow => en!("Hollow"),
            Action::BridgeFaces => en!("Bridge Faces"),
            Action::Rotate { axis, degrees } => return trf!("Rotate {axis} {degrees}°", axis = axis_name(*axis), degrees),
            Action::Flip { axis } => return trf!("Flip {axis}", axis = axis_name(*axis)),
            Action::FlipHorizontal => en!("Flip Horizontal"),
            Action::FlipVertical => en!("Flip Vertical"),
            Action::MirrorLinked { axis, .. } => return trf!("Mirror Linked {axis}", axis = axis_name(*axis)),
            Action::SetMirrorGap { .. } => en!("Set Mirror Gap"),
            Action::MirrorAgain => en!("Mirror Again"),
            Action::DropToFloor => en!("Drop to Floor"),
            Action::SnapToWall => en!("Snap to Wall"),
            Action::ApplyMirror { .. } => en!("Apply Mirror"),
            Action::Align { axis, to } => {
                let axis = axis_name(*axis);
                return match to {
                    ops::AlignTo::Min => trf!("Align {axis} Min", axis),
                    ops::AlignTo::Center => trf!("Align {axis} Center", axis),
                    ops::AlignTo::Max => trf!("Align {axis} Max", axis),
                };
            }
            Action::Distribute { axis } => return trf!("Distribute {axis}", axis = axis_name(*axis)),
            Action::SetTool(t) => return trf!("{tool} Tool", tool = tr(t.label())),
            Action::FocusSelection => en!("Focus Selection"),
            Action::CreateBrushEntity(class) => return trf!("Create {class}", class),
            Action::CreatePointEntity { classname, .. } => return trf!("Create {class}", class = classname),
            Action::PlaceEntities { classnames, .. } => {
                return match classnames.as_slice() {
                    [class] => trf!("Create {class}", class),
                    many => tr_n!(many.len(), "Place {n} Entity", "Place {n} Entities"),
                };
            }
            Action::MoveToWorld => en!("Move Brushes to World"),
            Action::TieToEntity => en!("Tie to Entity"),
            Action::MoveToLayer(_) => en!("Move Selection to Layer"),
            Action::AddLayer => en!("Add Layer"),
            Action::SnapVertices => en!("Snap Vertices to Grid"),
            Action::ApplyMaterial(m) => return trf!("Apply Material {material}", material = m),
            Action::Paste(_) | Action::PasteBeside(_) => en!("Paste"),
            Action::Copy => en!("Copy"),
            Action::Cut => en!("Cut"),
            Action::OpenGroup => en!("Open Group"),
            Action::CloseGroup => en!("Close Group"),
            Action::ReloadProject => en!("Reload Game Config"),
            Action::CreateBrushFromBounds => en!("Box from Last Bounds"),
            Action::Nudge(_) => en!("Nudge by Grid"),
            Action::DuplicateMove(_) => en!("Duplicate and Move"),
            Action::CreatePrefab => en!("Create Prefab from Selection"),
            Action::InsertPrefab => en!("Insert Prefab"),
            Action::ExplodeInstances => en!("Explode Prefab Instance"),
            Action::OpenPrefab => en!("Open Prefab"),
            Action::ShowCommandPalette => en!("Command Palette"),
            Action::ShowToolsPopup => en!("Tools at Cursor"),
            Action::ShowShapeDialog => en!("Shape Generator"),
            Action::ShowSweepDialog => en!("Sweep Faces"),
            Action::ShowArrayDialog => en!("Array Copies"),
            Action::ShowBevelDialog => en!("Bevel Edges"),
            Action::ShowRoofDialog => en!("Add Roof"),
            Action::ShowAutoMaterialsDialog => en!("Auto Materials"),
            Action::ShowTransformDialog => en!("Transform Selection"),
            Action::ShowFindDialog => en!("Find and Replace"),
            Action::ShowSplineDialog => en!("Place Along Path"),
            Action::ShowTrimDialog => en!("Add Trim"),
            Action::ShowRandomFillDialog => en!("Random Fill"),
            Action::ShowTerrainDialog => en!("Create Terrain"),
            Action::ShowTerrain3DDialog => en!("Link Terrain3D"),
            Action::SendTerrain3D => en!("Send Terrain3D to Godot"),
            Action::ShowKeymap => en!("Keyboard Shortcuts"),
            Action::ShowUvEditor => en!("UV Editor"),
            Action::OpenGodotEditor => en!("Open Project in Godot Editor"),
            Action::RunGodotProject => en!("Run Project"),
            Action::FocusGodot => en!("Show Godot Editor"),
            Action::BuildInGodot => en!("Build in Godot"),
            Action::ToggleLiveMode => en!("Toggle Live Mode"),
            Action::CreateDisplacement(power) => return trf!("Create Displacement, Power {power}", power),
            Action::RemoveDisplacement => en!("Remove Displacement"),
            Action::SewDisplacements => en!("Sew Displacements"),
            Action::ImportQuakeMap => en!("Import .map"),
            Action::ExportQuakeMap => en!("Export .map"),
            Action::ExportQuakeMapCordon => en!("Export .map, Cordon Only"),
            Action::ExportGlb => en!("Export glTF Binary (.glb)"),
            Action::ExportObj => en!("Export Wavefront OBJ (.obj)"),
            Action::ImportVmf => en!("Import .vmf"),
            Action::ConvertTextures => en!("Convert Textures"),
            Action::ImportModel(ModelImport::Mesh) => en!("Import Blockbench Model as Mesh"),
            Action::ImportModel(ModelImport::Brushes) => en!("Import Blockbench Model as Brushes"),
            Action::ImportModel(ModelImport::Prop) => en!("Import Model Prop"),
            Action::PlaceModel { path, .. } => {
                return trf!("Place {name}", name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| tr("Model").into()));
            }
            Action::ReloadModels => en!("Reload Models"),
            Action::CreateDecal { .. } => en!("Create Decal"),
            Action::ConvertToMesh => en!("Convert Brushes to Mesh"),
            Action::ConvertToBrushes => en!("Convert Meshes to Brushes"),
            Action::JoinMeshes => en!("Join Meshes"),
            Action::EditMesh => en!("Edit Mesh"),
            Action::ToggleEditMode => en!("Toggle Edit Mode"),
            Action::MeshOp(op) => return trf!("Mesh: {op}", op = tr(op.label())),
            Action::DuplicateLinked => en!("Duplicate Linked"),
            Action::SelectLinkedGroups => en!("Select Linked Groups"),
            Action::UnlinkGroups => en!("Separate Linked Groups"),
            Action::SetCordonFromSelection => en!("Set Cordon from Selection"),
            Action::ToggleCordon => en!("Toggle Cordon"),
            Action::ClearCordon => en!("Clear Cordon"),
            Action::StoreCamera(n) => return trf!("Store Camera Bookmark {n}", n),
            Action::RecallCamera(n) => return trf!("Go to Camera Bookmark {n}", n),
            Action::NewTab => en!("New Tab"),
            Action::CloseTab => en!("Close Tab"),
            Action::NextTab => en!("Next Tab"),
            Action::HotspotTexture => en!("Hotspot Fit"),
            Action::TerrainFlatten => en!("Flatten Terrain"),
            Action::TerrainAutoPaint => en!("Auto Paint Terrain Layers"),
            Action::Justify(j) => return trf!("Justify Texture {mode}", mode = tr(j.label())),
            Action::ToggleTreatAsOne => en!("Toggle Treat as One"),
            Action::AlignTextureToView => en!("Align Texture to 3D View"),
            Action::ResetTexture => en!("Reset Texture Alignment"),
            Action::CopyAlignment => en!("Copy Material and Alignment"),
            Action::PasteAlignment => en!("Paste Alignment"),
            Action::TexelDensity(d) => return trf!("Texel Density: {d} units per pixel", d),
            Action::MeshUv(k) => return trf!("Mesh UVs: {kind}", kind = tr(k.label())),
            Action::ShowHotspotEditor => en!("Hotspot Editor"),
            Action::EditHotspots(m) => return trf!("Edit Hotspots of {material}", material = m),
            Action::ReloadMaterials => en!("Reload Materials"),
            Action::ActivateScatter(_) => en!("Activate Scatter Set"),
            Action::NewScatterSet => en!("New Empty Scatter Set"),
            Action::ScatterFill => en!("Fill Scatter Targets"),
            Action::ScatterPreset(p) => return trf!("New Scatter Set from Preset {preset}", preset = p),
            Action::ShowScatterPanel => en!("Scatter Panel"),
            Action::InstallNatureModels => en!("Install Nature Models"),
            Action::ShowProjectContent => en!("Add Content to Project"),
            Action::ShowAddonSetup => en!("Install or Update Addon"),
            Action::InstallGameplayEntities => en!("Install Gameplay Entities"),
            Action::ScatterToEntities => en!("Scatter Sets to Entities"),
            Action::SetBlendMaterial => en!("Set Blend Material"),
            Action::ClearBlendMaterial => en!("Clear Blend Material"),
            Action::SetBlendTiling { .. } => en!("Set Blend Tiling"),
            Action::MakeDoor { kind, trigger } => {
                return if *trigger { tr(kind.label()).to_string() } else { trf!("{door}, without Trigger", door = tr(kind.label())) };
            }
            Action::MakePlatform => en!("Lift, Moving Platform"),
            Action::ShowLinkDialog => en!("Link Two Selected Entities"),
            Action::ShowLogicGraph => en!("Logic Graph"),
            Action::VolumeAroundSelection(class) => return trf!("{class} Around Selection", class),
            Action::ShowReference => en!("Entity and Code Reference"),
            Action::ShowPreferences => en!("Preferences"),
            Action::CheckForUpdates => en!("Check for Updates"),
            Action::ToggleMaximizeView => en!("Maximize View"),
            Action::ToggleMouseLook => en!("Mouse Look"),
            Action::ViewLayout(1) => en!("Single View"),
            Action::ViewLayout(2) => en!("Two Views"),
            Action::ViewLayout(_) => en!("Four Views"),
            Action::ToggleView(i) => return trf!("Toggle View {n}", n = i + 1),
            Action::UiScaleUp => en!("Increase Interface Scale"),
            Action::UiScaleDown => en!("Decrease Interface Scale"),
            Action::UiScaleReset => en!("Reset Interface Scale"),
        };
        tr(text).to_string()
    }

    /// What a command does in plain words, for the ones whose name assumes level editor jargon.
    pub fn help(&self) -> Option<&'static str> {
        Some(match self {
            Action::CsgSubtract => en!("Cuts the selected brushes out of every brush they overlap, then deletes them"),
            Action::ShowToolsPopup => en!("Lists the tools at the mouse pointer, type to filter or press a number to pick one"),
            Action::CsgMerge => en!("Replaces the selected brushes with one brush that wraps around all of them, like shrink wrap"),
            Action::CsgIntersect => en!("Keeps only the space the selected brushes share"),
            Action::CsgHollow => en!("Turns a solid brush into a hollow room with walls of the set thickness"),
            Action::BridgeFaces => en!("Fills the space between two selected faces with one brush, a ramp, beam or plug"),
            Action::SnapVertices => en!("Moves every corner of the selected brushes to the nearest grid point"),
            Action::MoveToWorld => en!("Moves the selected brushes out of their brush entity into plain level geometry"),
            Action::TieToEntity => en!("Turns the selected brushes into a brush entity picked from a list, like a door or a trigger"),
            Action::CreateBrushFromBounds => en!("Draws a box brush the size of the last selection"),
            Action::SelectTouching => en!("Uses the selected brushes as a selection box, selecting everything they touch and deleting the box"),
            Action::SelectInside => en!("Selects everything fully inside the selected brushes, then deletes them"),
            Action::SelectSiblings => en!("Selects everything in the same group or brush entity as the selection"),
            Action::SelectBrushFaces => en!("Selects every face of the selected brushes and meshes instead of the objects"),
            Action::ObjectMode => en!("Clicks and A pick whole objects, selected faces become their brushes and meshes"),
            Action::FaceMode => en!("Clicks and A pick single faces, selected brushes and meshes become their faces"),
            Action::ExtrudeFaces => en!("Pulls the selected brush faces out into new brushes, one per face"),
            Action::SelectAllInMode => en!("Selects every object, in Face mode every face of the visible brushes and meshes"),
            Action::IsolateSelected => en!("Hides everything except the selection, Show All brings it back"),
            Action::DuplicateLinked => en!("Copies the selection as a linked group, editing one copy changes every copy"),
            Action::ShowTransformDialog => en!("Moves, turns or scales the selection by typed numbers"),
            Action::FlipHorizontal => en!("Mirrors the selection across its center left to right in the view under the pointer"),
            Action::FlipVertical => en!("Mirrors the selection across its center top to bottom in the view under the pointer"),
            Action::MirrorLinked { .. } => en!("Copies the selection as a linked group mirrored across a plane, edits in either half show in both"),
            Action::SetMirrorGap { .. } => en!("Moves the two mirrored halves apart or together, the mirror plane stays where it is"),
            Action::MirrorAgain => en!("Moves the partner of a half that was slid along the mirror plane back across from it"),
            Action::DropToFloor => en!("Moves each selected object straight down until it rests on what is under it"),
            Action::SnapToWall => en!("Moves each selected object sideways along X or Z until it touches the nearest wall"),
            Action::ApplyMirror { .. } => en!("Merges the selected mirrored halves into plain geometry, joined where they meet"),
            Action::SelectLinkedGroups => en!("Selects every linked copy of the selected groups, so you can move them together"),
            Action::UnlinkGroups => en!("Makes the selected linked groups plain groups, and frees a copy left without partners"),
            Action::OpenGroup => en!("Lets you click and edit the objects inside the selected group"),
            Action::CreatePrefab => en!("Saves the selection as a prefab map file and puts a linked instance in its place"),
            Action::InsertPrefab => en!("Places an instance of another map file, a prefab, at the cursor"),
            Action::OpenPrefab => en!("Opens the selected prefab instance's map file in its own tab"),
            Action::ExplodeInstances => en!("Replaces the selected prefab instances with plain copies of their contents"),
            Action::SetCordonFromSelection => en!("Hides everything outside the selection bounds, to work on one part of a big map"),
            Action::ToggleCordon => en!("Switches the cordon on or off without forgetting its box"),
            Action::ClearCordon => en!("Removes the cordon box and shows the whole map again"),
            Action::ExportQuakeMapCordon => en!("Exports only the objects that touch the cordon box"),
            Action::ExportGlb | Action::ExportObj => en!("Saves the geometry and materials as a 3D model, without entity logic"),
            Action::ToggleUvLock => en!("When on, textures move with the brushes. When off, they stay fixed in the world"),
            Action::ToggleTreatAsOne => en!("Aligns textures across all selected faces as if they were one surface"),
            Action::HotspotTexture => en!("Fits the selected faces to the best matching rectangle of the texture's trim sheet"),
            Action::TexelDensity(_) => en!("Sets how many map units each texture pixel covers on the selected faces"),
            Action::SetBlendMaterial => en!("Uses the current material as a second texture on the selected faces, painted in with the Blend tool"),
            Action::CreateDisplacement(_) => en!("Splits the selected face into a grid of points you can raise and lower, for uneven ground"),
            Action::SewDisplacements => en!("Joins the edges of neighbouring displacements so they leave no gaps"),
            Action::RemoveDisplacement => en!("Turns displaced faces back into flat faces"),
            Action::EditMesh => en!("Converts the selection to a mesh and edits its vertices, edges and faces"),
            Action::ConvertToMesh => en!("Turns the selected brushes into meshes, which can take any shape but no longer work with CSG"),
            Action::ConvertToBrushes => en!("Turns the selected meshes back into brushes, split into convex pieces"),
            Action::MakePlatform => en!("Turns the selected brushes into a func_platform, a lift that moves up and down"),
            Action::ToggleLiveMode => en!("Sends every edit to the scene open in the Godot editor before you save"),
            Action::ToggleWalkable => en!("Shades the floors a player can walk on, baked by Godot"),
            Action::ToggleVoidPreview => en!("Hides the faces the build drops because they face the void"),
            Action::ToggleTerrainLod => en!("Draws far terrain with fewer triangles so big terrains stay fast. Off draws every cell"),
            Action::BakeLighting => en!("Traces sun, light and sky into light maps stored in the map"),
            Action::ToggleBoxSelect => en!("A drag off the selection draws a box that selects, Shift adds and Ctrl removes"),
            Action::ToggleXray => en!("The selection box also takes faces facing away or hidden behind others"),
            Action::ToggleGodotOverlays => en!("Shows the nodes added on top of the built map in Godot as ghost boxes"),
            Action::RepeatLast => en!("Runs the last rotate, flip, nudge or duplicate again"),
            Action::ShowProjectContent => en!("Adds the nature models or the demo content to the open Godot project"),
            Action::InstallNatureModels => en!("Adds the trees, bushes, rocks and grass the scatter presets use to res://trenchdot/nature"),
            Action::InstallGameplayEntities => en!("Copies the gameplay entities into res://trenchdot/entities, where you can edit them"),
            Action::ShowAddonSetup => en!("Installs, updates or enables the TrenchDot addon in the Godot project"),
            Action::ToggleMouseLook => en!("Turns the 3D view by moving the mouse alone, no button held. WASD flies, Esc or a click stops"),
            _ => return None,
        })
    }

    /// Stable identifier used by key binding overrides.
    pub fn binding_id(&self) -> String {
        format!("{self:?}").chars().filter(|c| c.is_alphanumeric() || *c == '_').collect()
    }
}

fn grid_step(n: u8) -> f64 {
    f64::from(1u32 << n.clamp(1, 9).saturating_sub(1))
}

pub fn axis_name(axis: usize) -> &'static str {
    ["X", "Y", "Z"][axis.min(2)]
}

const fn sc(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_SHIFT: Modifiers = Modifiers { alt: false, ctrl: false, shift: true, mac_cmd: false, command: true };
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const CTRL_ALT: Modifiers = Modifiers { alt: true, ctrl: false, shift: false, mac_cmd: false, command: true };
const ALT_SHIFT: Modifiers = Modifiers { alt: true, ctrl: false, shift: true, mac_cmd: false, command: false };
const NONE: Modifiers = Modifiers::NONE;

pub(crate) const DIGITS: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];

pub const PRESETS: [&str; 3] = ["trenchbroom", "hammer", "blender"];

/// The name a keymap preset is shown under, the stored id when it is not one of [`PRESETS`].
pub fn preset_label(preset: &str) -> &str {
    match preset {
        "trenchbroom" => "TrenchBroom",
        "hammer" => "Hammer",
        "blender" => "Blender",
        other => other,
    }
}

/// The keys every preset starts from, TrenchDot's own with TrenchBroom's where they agree.
fn base_bindings() -> Vec<(KeyboardShortcut, Action)> {
    let mut out = vec![
        (sc(CTRL, Key::N), Action::NewMap),
        (sc(CTRL, Key::O), Action::OpenMap),
        (sc(CTRL, Key::S), Action::Save),
        (sc(CTRL_SHIFT, Key::S), Action::SaveAs),
        (sc(CTRL, Key::Z), Action::Undo),
        (sc(CTRL_SHIFT, Key::Z), Action::Redo),
        (sc(CTRL, Key::Y), Action::Redo),
        (sc(CTRL, Key::R), Action::RepeatLast),
        (sc(NONE, Key::Delete), Action::Delete),
        (sc(NONE, Key::Backspace), Action::Delete),
        (sc(CTRL, Key::D), Action::Duplicate),
        (sc(CTRL_SHIFT, Key::D), Action::DuplicateLinked),
        (sc(CTRL, Key::A), Action::SelectAll),
        (sc(CTRL, Key::F), Action::ShowFindDialog),
        (sc(NONE, Key::Escape), Action::Cancel),
        (sc(CTRL, Key::I), Action::SelectInverse),
        (sc(CTRL_SHIFT, Key::A), Action::SelectNone),
        (sc(CTRL, Key::T), Action::SelectTouching),
        (sc(CTRL, Key::E), Action::SelectInside),
        (sc(CTRL, Key::G), Action::Group),
        (sc(CTRL_SHIFT, Key::G), Action::Ungroup),
        (sc(CTRL, Key::H), Action::HideSelected),
        (sc(CTRL, Key::J), Action::IsolateSelected),
        (sc(CTRL_SHIFT, Key::H), Action::UnhideAll),
        (sc(NONE, Key::OpenBracket), Action::GridDown),
        (sc(NONE, Key::CloseBracket), Action::GridUp),
        (sc(NONE, Key::Minus), Action::GridDown),
        (sc(NONE, Key::Equals), Action::GridUp),
        (sc(NONE, Key::Plus), Action::GridUp),
        (sc(CTRL_SHIFT, Key::U), Action::ToggleUvLock),
        (sc(CTRL, Key::K), Action::CsgSubtract),
        (sc(CTRL, Key::M), Action::CsgMerge),
        (sc(CTRL, Key::L), Action::CsgIntersect),
        (sc(CTRL_SHIFT, Key::K), Action::CsgHollow),
        (sc(NONE, Key::C), Action::SetTool(ToolKind::Clip)),
        (sc(NONE, Key::V), Action::SetTool(ToolKind::Vertex)),
        (sc(NONE, Key::R), Action::SetTool(ToolKind::Rotate)),
        (sc(NONE, Key::T), Action::SetTool(ToolKind::Scale)),
        (sc(SHIFT, Key::R), Action::SetTool(ToolKind::Shear)),
        (sc(NONE, Key::Q), Action::SetTool(ToolKind::Select)),
        (sc(NONE, Key::G), Action::SetTool(ToolKind::Sculpt)),
        (sc(NONE, Key::P), Action::SetTool(ToolKind::Paint)),
        (sc(NONE, Key::Tab), Action::ToggleEditMode),
        (sc(NONE, Key::B), Action::SetTool(ToolKind::Scatter)),
        (sc(SHIFT, Key::G), Action::SetTool(ToolKind::Blend)),
        (sc(SHIFT, Key::E), Action::SetTool(ToolKind::Volume)),
        (sc(NONE, Key::M), Action::SetTool(ToolKind::Measure)),
        (sc(SHIFT, Key::P), Action::SetTool(ToolKind::Path)),
        (sc(SHIFT, Key::T), Action::SetTool(ToolKind::Texture)),
        (sc(CTRL, Key::U), Action::FocusSelection),
        (sc(NONE, Key::F), Action::FocusSelection),
        (sc(NONE, Key::F2), Action::Rename),
        (sc(NONE, Key::F4), Action::ToggleTextured),
        (sc(NONE, Key::F3), Action::SetShade(Shade::Lit)),
        (sc(CTRL_SHIFT, Key::W), Action::MoveToWorld),
        (sc(CTRL_SHIFT, Key::P), Action::ShowCommandPalette),
        (sc(NONE, Key::F1), Action::ShowCommandPalette),
        (sc(SHIFT, Key::Q), Action::ShowToolsPopup),
        (sc(ALT, Key::B), Action::ToggleBoxSelect),
        (sc(ALT, Key::Z), Action::ToggleXray),
        (sc(CTRL_SHIFT, Key::B), Action::ShowShapeDialog),
        (sc(NONE, Key::F5), Action::RunGodotProject),
        (sc(CTRL_SHIFT, Key::E), Action::ConvertToMesh),
        (sc(CTRL_SHIFT, Key::J), Action::JoinMeshes),
        (sc(ALT, Key::H), Action::HotspotTexture),
        (sc(CTRL, Key::Tab), Action::NextTab),
        (sc(CTRL, Key::W), Action::CloseTab),
        (sc(CTRL_SHIFT, Key::N), Action::NewTab),
        (sc(CTRL, Key::Equals), Action::UiScaleUp),
        (sc(CTRL, Key::Plus), Action::UiScaleUp),
        (sc(CTRL, Key::Minus), Action::UiScaleDown),
        (sc(CTRL, Key::Num0), Action::UiScaleReset),
        (sc(SHIFT, Key::Space), Action::ToggleMaximizeView),
    ];
    for (i, key) in DIGITS.iter().enumerate() {
        out.push((sc(CTRL, *key), Action::RecallCamera(i as u8 + 1)));
        out.push((sc(CTRL_SHIFT, *key), Action::StoreCamera(i as u8 + 1)));
    }

    out
}

/// The selected brushes and meshes, groups and brush entities expanded.
fn selected_faced_objects(state: &EditorState) -> Vec<NodeId> {
    let map = &state.doc.map;
    state.doc.selection.geometry(map).into_iter().filter(|id| (map.brush(*id).is_some() || map.mesh(*id).is_some()) && map.is_editable(*id)).collect()
}

fn report_faces(state: &mut EditorState) {
    let n = state.doc.selection.faces.len();
    if n > 0 {
        state.set_status(msg_n!(n, "Selected {n} face", "Selected {n} faces"));
        state.bind_status_to_selection();
    }
}

/// Selects every face of the selected brushes and meshes, or of the ones that own the selected faces.
fn select_all_faces(state: &mut EditorState) {
    let mut objects = selected_faced_objects(state);
    if objects.is_empty() {
        objects = state.doc.selection.faces.iter().map(|(id, _)| *id).collect();
        objects.dedup();
    }

    if objects.is_empty() {
        state.fail_status(msg!("Select a brush or mesh first"));
        state.bind_status_to_selection();
        return;
    }

    state.doc.select(|m, s| {
        s.faces.clear();
        s.select_faces_of(m, objects);
    });
    report_faces(state);
}

/// Key bindings for a preset. Hammer and Blender presets take over some TrenchBroom chords, actions keep their other
/// bindings, and the last entries of each preset rebind actions whose only chord was taken. A preset's chord goes ahead
/// of the action's other bindings, since menus and tooltips show the first one.
pub fn preset_bindings(preset: &str) -> Vec<(KeyboardShortcut, Action)> {
    let mut base = base_bindings();
    let replace: Vec<(KeyboardShortcut, Action)> = match preset {
        "trenchbroom" => vec![
            (sc(CTRL, Key::J), Action::CsgMerge),
            (sc(CTRL, Key::I), Action::IsolateSelected),
            (sc(CTRL_ALT, Key::I), Action::HideSelected),
            (sc(CTRL_SHIFT, Key::I), Action::UnhideAll),
            (sc(CTRL_ALT, Key::A), Action::SelectInverse),
            (sc(NONE, Key::U), Action::ToggleUvLock),
            (sc(ALT, Key::Num0), Action::ToggleSnap),
            (sc(CTRL, Key::Space), Action::ToggleMaximizeView),
        ]
        .into_iter()
        .chain(DIGITS.iter().enumerate().map(|(i, key)| (sc(NONE, *key), Action::SetGrid(i as u8 + 1))))
        .collect(),
        "hammer" => vec![
            (sc(CTRL_SHIFT, Key::A), Action::SelectBrushFaces),
            (sc(SHIFT, Key::S), Action::SetTool(ToolKind::Select)),
            (sc(SHIFT, Key::B), Action::SetTool(ToolKind::Block)),
            (sc(SHIFT, Key::X), Action::SetTool(ToolKind::Clip)),
            (sc(SHIFT, Key::V), Action::SetTool(ToolKind::Vertex)),
            (sc(SHIFT, Key::E), Action::SetTool(ToolKind::Entity)),
            (sc(CTRL, Key::W), Action::MoveToWorld),
            (sc(CTRL, Key::T), Action::TieToEntity),
            (sc(CTRL_SHIFT, Key::T), Action::SelectTouching),
            (sc(NONE, Key::H), Action::HideSelected),
            (sc(CTRL, Key::H), Action::IsolateSelected),
            (sc(NONE, Key::U), Action::UnhideAll),
            (sc(CTRL, Key::L), Action::FlipHorizontal),
            (sc(CTRL, Key::I), Action::FlipVertical),
            (sc(CTRL_SHIFT, Key::I), Action::SelectInverse),
            (sc(CTRL_SHIFT, Key::R), Action::Rotate { axis: 1, degrees: 90.0 }),
            (sc(CTRL, Key::M), Action::ShowTransformDialog),
            (sc(SHIFT, Key::A), Action::SetTool(ToolKind::Texture)),
            (sc(CTRL, Key::F4), Action::CloseTab),
            (sc(CTRL_SHIFT, Key::M), Action::CsgMerge),
            (sc(CTRL_SHIFT, Key::L), Action::CsgIntersect),
            (sc(NONE, Key::Z), Action::ToggleMouseLook),
            (sc(CTRL, Key::E), Action::FocusSelection),
            (sc(CTRL, Key::U), Action::Ungroup),
            (sc(CTRL_SHIFT, Key::C), Action::CsgSubtract),
            (sc(SHIFT, Key::Z), Action::ToggleMaximizeView),
            (sc(SHIFT, Key::W), Action::ToggleSnap),
            (sc(SHIFT, Key::L), Action::ToggleUvLock),
        ],
        "blender" => vec![
            (sc(NONE, Key::A), Action::SelectAllInMode),
            (sc(ALT, Key::A), Action::SelectNone),
            (sc(NONE, Key::Num1), Action::ObjectMode),
            (sc(NONE, Key::Num3), Action::FaceMode),
            (sc(NONE, Key::E), Action::ExtrudeFaces),
            (sc(NONE, Key::X), Action::Delete),
            (sc(SHIFT, Key::D), Action::Duplicate),
            (sc(ALT, Key::D), Action::DuplicateLinked),
            (sc(NONE, Key::H), Action::HideSelected),
            (sc(ALT, Key::H), Action::UnhideAll),
            (sc(CTRL, Key::J), Action::JoinMeshes),
            (sc(NONE, Key::R), Action::SetTool(ToolKind::Rotate)),
            (sc(NONE, Key::S), Action::SetTool(ToolKind::Scale)),
            (sc(NONE, Key::Z), Action::ToggleTextured),
            (sc(SHIFT, Key::A), Action::ShowShapeDialog),
            (sc(NONE, Key::F3), Action::ShowCommandPalette),
            (sc(NONE, Key::Slash), Action::IsolateSelected),
            (sc(ALT_SHIFT, Key::H), Action::HotspotTexture),
            (sc(NONE, Key::F4), Action::SetShade(Shade::Lit)),
        ],
        _ => Vec::new(),
    };
    for (shortcut, action) in replace {
        base.retain(|(s, _)| *s != shortcut);
        let at = base.iter().position(|(_, a)| *a == action).unwrap_or(base.len());
        base.insert(at, (shortcut, action));
    }

    base
}

pub fn parse_shortcut(text: &str) -> Option<KeyboardShortcut> {
    let mut modifiers = Modifiers::NONE;
    let mut key = None;
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" | "command" => modifiers.command = true,
            "shift" => modifiers.shift = true,
            "alt" | "option" => modifiers.alt = true,
            _ => key = Key::from_name(part).or_else(|| Key::from_name(&part.to_ascii_uppercase())),
        }
    }

    key.map(|k| KeyboardShortcut::new(modifiers, k))
}

pub fn shortcut_to_text(s: &KeyboardShortcut) -> String {
    let mut parts = Vec::new();
    if s.modifiers.command || s.modifiers.ctrl {
        parts.push("Ctrl".to_string());
    }

    if s.modifiers.shift {
        parts.push("Shift".to_string());
    }

    if s.modifiers.alt {
        parts.push("Alt".to_string());
    }

    parts.push(s.logical_key.name().to_string());
    parts.join("+")
}

/// Active shortcuts: the preset with the user's overrides applied.
pub fn shortcuts(prefs: &Prefs) -> Vec<(KeyboardShortcut, Action)> {
    let mut list = preset_bindings(&prefs.keymap_preset);
    for (id, text) in &prefs.key_overrides {
        let Some(action) = bindable_actions().into_iter().find(|a| a.binding_id() == *id) else { continue };
        list.retain(|(_, a)| a.binding_id() != *id);
        if let Some(s) = parse_shortcut(text) {
            list.retain(|(existing, _)| *existing != s);
            list.push((s, action));
        }
    }

    list
}

/// Whether plain Space runs an action, which turns the Hammer preset's Space camera off.
pub fn plain_space_bound(prefs: &Prefs) -> bool {
    shortcuts(prefs).iter().any(|(s, _)| s.modifiers.is_none() && s.logical_key == Key::Space)
}

/// How a new shortcut takes a chord another action holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolve {
    Replace,
    Swap,
}

/// The action other than `id` that holds `chord` today, from the preset or from an override.
pub fn chord_conflict(prefs: &Prefs, id: &str, chord: &KeyboardShortcut) -> Option<Action> {
    let text = shortcut_to_text(chord);
    shortcuts(prefs).into_iter().find(|(s, a)| shortcut_to_text(s) == text && a.binding_id() != id).map(|(_, a)| a)
}

/// The chord an action holds now, which a swap hands to the action that loses its own.
pub fn swap_chord(prefs: &Prefs, id: &str) -> Option<KeyboardShortcut> {
    shortcuts(prefs).into_iter().find(|(_, a)| a.binding_id() == id).map(|(s, _)| s)
}

/// Gives `id` the chord. Replace leaves the holder without it, Swap gives the holder the chord `id` had, and falls
/// back to Replace when `id` had none. Overrides hold one chord per action, so a holder with two keeps one.
pub fn apply_rebind(prefs: &mut Prefs, id: &str, chord: &KeyboardShortcut, how: Resolve) {
    let text = shortcut_to_text(chord);
    if let Some(holder) = chord_conflict(prefs, id, chord) {
        let holder_id = holder.binding_id();
        match swap_chord(prefs, id).filter(|_| how == Resolve::Swap) {
            Some(old) => {
                prefs.key_overrides.insert(holder_id, shortcut_to_text(&old));
            }

            // A preset chord is dropped by the new override alone, an override chord has to be cleared.
            None if prefs.key_overrides.get(&holder_id).is_some_and(|t| parse_shortcut(t).is_some_and(|s| shortcut_to_text(&s) == text)) => {
                prefs.key_overrides.insert(holder_id, String::new());
            }
            None => {}
        }
    }

    prefs.key_overrides.insert(id.to_string(), text);
}

fn chords_in(list: Vec<(KeyboardShortcut, Action)>, action: &Action) -> std::collections::BTreeSet<String> {
    list.into_iter().filter(|(_, a)| a == action).map(|(s, _)| shortcut_to_text(&s)).collect()
}

/// Whether `action` has other chords than the preset gives it, from its own override or from one that took its chord.
pub fn differs_from_preset(prefs: &Prefs, action: &Action) -> bool {
    prefs.key_overrides.contains_key(&action.binding_id()) || chords_in(shortcuts(prefs), action) != chords_in(preset_bindings(&prefs.keymap_preset), action)
}

/// Gives `action` its preset chords back, also from the overrides that took them, whose actions return to their own.
pub fn restore_default(prefs: &mut Prefs, action: &Action) {
    prefs.key_overrides.remove(&action.binding_id());
    let defaults = chords_in(preset_bindings(&prefs.keymap_preset), action);
    prefs.key_overrides.retain(|_, text| !parse_shortcut(text).is_some_and(|s| defaults.contains(&shortcut_to_text(&s))));
}

/// Every action that can carry a key binding, for the keymap editor.
pub fn bindable_actions() -> Vec<Action> {
    let mut out: Vec<Action> = base_bindings().into_iter().map(|(_, a)| a).collect();
    for preset in PRESETS {
        out.extend(preset_bindings(preset).into_iter().map(|(_, a)| a));
    }

    out.extend([
        Action::SelectSiblings,
        Action::SelectSameMaterial,
        Action::LockSelected,
        Action::UnlockAll,
        Action::ToggleSnap,
        Action::SetShade(Shade::Textured),
        Action::SetShade(Shade::Flat),
        Action::SnapVertices,
        Action::CreatePrefab,
        Action::InsertPrefab,
        Action::ExplodeInstances,
        Action::ShowTerrainDialog,
        Action::ShowTerrain3DDialog,
        Action::SendTerrain3D,
        Action::ShowKeymap,
        Action::ShowUvEditor,
        Action::ImportVmf,
        Action::ConvertTextures,
        Action::ImportModel(ModelImport::Mesh),
        Action::ImportModel(ModelImport::Brushes),
        Action::ImportModel(ModelImport::Prop),
        Action::ConvertToBrushes,
        Action::EditMesh,
        Action::SelectLinkedGroups,
        Action::MirrorAgain,
        Action::DropToFloor,
        Action::SnapToWall,
        Action::UnlinkGroups,
        Action::SetCordonFromSelection,
        Action::ToggleCordon,
        Action::ClearCordon,
        Action::AddLayer,
        Action::CloseGroup,
        Action::SetTool(ToolKind::Mesh),
        Action::ShowUvEditor,
        Action::ToggleTreatAsOne,
        Action::AlignTextureToView,
        Action::ResetTexture,
        Action::CopyAlignment,
        Action::PasteAlignment,
        Action::ShowHotspotEditor,
        Action::ReloadMaterials,
        Action::NewScatterSet,
        Action::ScatterFill,
        Action::ShowScatterPanel,
        Action::SetBlendMaterial,
        Action::MakePlatform,
        Action::ShowLinkDialog,
        Action::ShowLogicGraph,
        Action::ShowReference,
        Action::ShowPreferences,
        Action::CheckForUpdates,
        Action::ViewLayout(1),
        Action::ViewLayout(2),
        Action::ViewLayout(4),
        Action::ToggleTransformGizmo,
        Action::ToggleGodotOverlays,
        Action::ToggleVoidPreview,
        Action::ToggleTerrainLod,
        Action::ToggleWalkable,
        Action::BakeLighting,
        Action::SetShade(Shade::Baked),
        Action::OpenGodotEditor,
        Action::BuildInGodot,
        Action::ToggleLiveMode,
    ]);
    for j in td_geom::Justify::ALL {
        out.push(Action::Justify(j));
    }

    for k in crate::texture_ops::MeshUvKind::ALL {
        out.push(Action::MeshUv(k));
    }

    for op in MeshOp::ALL {
        out.push(Action::MeshOp(op));
    }

    for t in crate::state::UiTheme::ALL {
        out.push(Action::SetTheme(t));
    }

    for l in crate::i18n::Lang::ALL {
        out.push(Action::SetLanguage(l));
    }

    let mut seen = std::collections::BTreeSet::new();
    out.retain(|a| seen.insert(a.binding_id()));
    out
}

pub fn shortcut_text(ctx: &egui::Context, prefs: &Prefs, action: &Action) -> Option<String> {
    shortcuts(prefs).into_iter().find(|(_, a)| a == action).map(|(s, _)| ctx.format_shortcut(&s))
}

/// The active binding of `action` written out like "Ctrl+Shift+1", for status lines and other text without a context.
pub fn shortcut_hint(prefs: &Prefs, action: &Action) -> Option<String> {
    shortcuts(prefs).into_iter().find(|(_, a)| a == action).map(|(s, _)| shortcut_to_text(&s))
}

/// `InputState::consume_shortcut` that also matches digits by their physical key. With Shift held the logical key is
/// the shifted symbol ("!" for 1 on a US layout), so Ctrl+Shift+1 would never fire otherwise.
pub fn consume_shortcut(input: &mut egui::InputState, shortcut: &KeyboardShortcut) -> bool {
    input.consume_shortcut(shortcut) | consume_physical_digit(&mut input.events, shortcut)
}

fn consume_physical_digit(events: &mut Vec<egui::Event>, shortcut: &KeyboardShortcut) -> bool {
    if !DIGITS.contains(&shortcut.logical_key) && shortcut.logical_key != Key::Num0 {
        return false;
    }

    let before = events.len();
    events.retain(|e| {
        !matches!(e, egui::Event::Key { physical_key: Some(k), pressed: true, modifiers, .. }
            if *k == shortcut.logical_key && modifiers.matches_logically(shortcut.modifiers))
    });
    events.len() != before
}

pub(crate) fn selection_bounds(state: &EditorState) -> Aabb {
    let map = &state.doc.map;
    if state.doc.selection.has_faces() {
        let mut b = Aabb::EMPTY;
        for (id, f) in &state.doc.selection.faces {
            if let Some(brush) = map.brush(*id) {
                for p in brush.face_points(*f) {
                    b.include_point(p);
                }
            } else if let Some(mesh) = map.mesh(*id).filter(|m| *f < m.faces.len()) {
                for p in mesh.face_points(*f) {
                    b.include_point(p);
                }
            }
        }

        return b;
    }

    state.bounds_of(state.doc.selection.nodes.iter().copied())
}

/// The folder file dialogs start in: the current map's, else the Godot project's, since maps have to live inside it.
pub fn dialog_dir(state: &EditorState) -> Option<std::path::PathBuf> {
    let map_dir = state.doc.path.as_deref().and_then(std::path::Path::parent).filter(|d| d.is_dir());
    map_dir.or(state.game.project_root.as_deref()).and_then(|d| std::path::absolute(d).ok())
}

static NATIVE_DIALOGS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Turns the native file dialogs off for an --offscreen editor. They are modal, would open on the desktop of whoever
/// sits at the machine and stall every MCP call until someone closes them.
pub fn set_native_dialogs(on: bool) {
    NATIVE_DIALOGS.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn native_dialogs() -> bool {
    NATIVE_DIALOGS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Shows a file dialog that starts in `dialog_dir`.
pub fn file_dialog<T: Default>(state: &EditorState, show: impl FnOnce(rfd::FileDialog) -> T) -> T {
    file_dialog_in(dialog_dir(state), show)
}

/// Shows a file dialog that starts in `dir`, or picks nothing while native dialogs are off.
pub fn file_dialog_in<T: Default>(dir: Option<std::path::PathBuf>, show: impl FnOnce(rfd::FileDialog) -> T) -> T {
    if !native_dialogs() {
        return T::default();
    }

    let Some(dir) = dir.and_then(|d| std::path::absolute(d).ok()) else { return show(rfd::FileDialog::new()) };
    // rfd falls back to zenity when the desktop portal is missing or has no file chooser, and zenity ignores the start
    // folder and opens the working directory. Which one shows cannot be told beforehand, the portal ignores the working
    // directory, so it is set for both.
    #[cfg(target_os = "linux")]
    let restore = std::env::current_dir().ok().filter(|_| std::env::set_current_dir(&dir).is_ok());
    let result = show(rfd::FileDialog::new().set_directory(&dir));
    #[cfg(target_os = "linux")]
    if let Some(cwd) = restore {
        let _ = std::env::set_current_dir(cwd);
    }

    result
}

fn shading_status(shade: Shade) -> Msg {
    Msg { en: format!("Shading: {}", shade.title()), shown: trf!("Shading: {shade}", shade = tr(shade.title())) }
}

pub fn execute(state: &mut EditorState, action: Action, ctx: &egui::Context) {
    state.validate_insert_context();
    run(state, action, ctx);
    state.report_link_conflict();
    state.validate_insert_context();
}

/// Runs an edit that returns `None` when there is nothing to do, recording no undo step then and showing `why`.
fn edit_or<T>(state: &mut EditorState, label: &str, why: impl Into<Msg>, f: impl FnOnce(&mut td_doc::Map, &mut td_doc::Selection) -> Option<T>) -> Option<T> {
    let result = state.doc.try_edit(label, |m, s| f(m, s).ok_or(())).ok();
    if result.is_none() {
        state.fail_status(why);
    }

    result
}

/// Clipboard text in TrenchDot's own format: as it is, or brushes and entities copied in TrenchBroom (Quake map text)
/// converted, with other games' tool textures renamed to the project's.
pub fn clipboard_text<'a>(game: &td_formats::GameConfig, text: &'a str) -> std::borrow::Cow<'a, str> {
    if serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok() {
        return std::borrow::Cow::Borrowed(text);
    }

    let options = td_formats::vmf::ImportOptions { tools: game.tool_textures.clone(), ..Default::default() };
    match td_formats::quake_map::import_clipboard(text, &options) {
        Ok(map) => std::borrow::Cow::Owned(format::nodes_to_string(&map, &map.layers)),
        Err(_) => std::borrow::Cow::Borrowed(text),
    }
}

/// Pastes clipboard text under the insert parent and selects it. It lands centered under the pointer in the views,
/// snapped to the grid, or, when `beside`, one grid step from where it was copied.
fn paste(state: &mut EditorState, text: &str, beside: bool) {
    let text = clipboard_text(&state.game, text).into_owned();
    let cursor = state.cursor_world.filter(|_| !beside);
    let (snap, grid, opts, parent) = (state.snap, state.grid, state.opts(), state.insert_parent());
    let result = state.doc.try_edit("Paste", |m, s| {
        let ids = format::paste_nodes(m, parent, &text)?;
        s.clear();
        s.nodes.extend(ids.iter().copied());
        let b = m.bounds_of(ids.iter().copied());
        let offset = match cursor {
            Some(cursor) if !b.is_empty() => {
                let offset = cursor - b.center();
                if snap { td_core::snap_vec_to_grid(offset, grid) } else { offset }
            }
            _ if beside => DVec3::splat(grid),
            _ => DVec3::ZERO,
        };
        if offset != DVec3::ZERO {
            ops::translate_selection(m, s, DVec3::new(offset.x, 0.0, offset.z), opts);
        }

        Ok::<_, format::FormatError>(ids)
    });
    if result.is_err() {
        state.fail_status(msg!("Clipboard does not contain TrenchDot objects"));
    }
}

/// Actions that have Godot run the open project's code, by starting Godot on it or handing Godot a map to build.
fn runs_project(state: &EditorState, action: &Action) -> bool {
    match action {
        Action::RunGodotProject | Action::OpenGodotEditor | Action::FocusGodot | Action::BuildInGodot => true,
        Action::ToggleLiveMode => !state.prefs.live_mode,
        Action::ToggleWalkable => !state.walkable.on,
        _ => false,
    }
}

/// The brush entity the whole selection already is, when tying it again would only drop that entity's properties.
pub fn already_tied(state: &EditorState) -> Option<NodeId> {
    let map = &state.doc.map;
    let brushes = ops::brush_entity_geometry(map, &state.doc.selection);
    let entity = map.owning_entity(*brushes.first()?)?;
    let holds_only_these = map.descendants(entity).into_iter().filter(|id| map.get(*id).is_some_and(|n| n.kind.is_geometry())).all(|id| brushes.contains(&id));
    (brushes.iter().all(|b| map.owning_entity(*b) == Some(entity)) && holds_only_these).then_some(entity)
}

/// The class Tie to Entity preselects, or why there is nothing to tie.
pub fn tie_to_entity_class(state: &EditorState) -> Result<String, Msg> {
    if ops::brush_entity_geometry(&state.doc.map, &state.doc.selection).is_empty() {
        return Err(msg!("Select brushes first"));
    }

    let classes: Vec<&str> = state.game.solid_entities().map(|d| d.classname.as_str()).collect();
    if classes.is_empty() {
        return Err(msg!("No brush entities, open a Godot project with a game config"));
    }

    if let Some(entity) = already_tied(state) {
        let class = state.doc.map.entity(entity).map(|e| e.classname.clone()).unwrap_or_default();
        return Err(msg!("Already a {class}, change its class in the Inspector", class));
    }

    let default = classes.iter().find(|c| **c == "func_detail").or_else(|| classes.iter().find(|c| c.contains("detail"))).unwrap_or(&classes[0]);
    Ok(default.to_string())
}

/// Checks a Tie to Entity request, reporting a refusal on the status line. Returns the class to preselect when the
/// class picker should open.
pub fn tie_to_entity_check(state: &mut EditorState) -> Option<String> {
    match tie_to_entity_class(state) {
        Ok(class) => Some(class),
        Err(why) => {
            let refused_as_tied = state.game.solid_entities().next().is_some();
            if let Some(entity) = already_tied(state).filter(|_| refused_as_tied) {
                state.doc.select(|_, s| {
                    s.clear();
                    s.select_node(entity);
                });
            }

            state.fail_status(why);
            None
        }
    }
}

fn run(state: &mut EditorState, action: Action, ctx: &egui::Context) {
    if state.scanning_code() && runs_project(state, &action) {
        state.apply_code_scans(true);
    }

    if state.restricted() && runs_project(state, &action) {
        let root = state.game.project_root.clone().unwrap_or_default();
        state.trust_request = Some(crate::state::TrustRequest::Run(root, action));
        state.fail_status(Msg::key(crate::trust::BLOCKED));
        return;
    }

    if matches!(
        action,
        Action::Rotate { .. }
            | Action::Flip { .. }
            | Action::MirrorLinked { .. }
            | Action::Align { .. }
            | Action::Distribute { .. }
            | Action::DropToFloor
            | Action::SnapToWall
            | Action::Nudge(_)
            | Action::DuplicateMove(_)
            | Action::Duplicate
    ) {
        state.last_repeatable = Some(action.clone());
    }

    let opts = state.opts();
    let parent = state.insert_parent();
    let open_groups = state.open_groups.clone();
    let grid = state.grid;
    match action {
        Action::NewMap => {
            if state.doc.is_modified() {
                state.open_tab(Document::new());
                state.set_status(msg!("New map opened in a tab, the current map has unsaved changes"));
            } else {
                state.reset_document(Document::new());
                state.set_status(msg!("New map"));
            }
        }
        Action::NewTab => {
            state.open_tab(Document::new());
            state.set_status(msg!("New map tab"));
        }
        Action::CloseTab => {
            if state.doc.is_modified() {
                state.fail_status(msg!("Save or discard changes before closing the tab (File > Save)"));
            } else if !state.close_tab() {
                state.reset_document(Document::new());
            }
        }
        Action::NextTab => {
            let (titles, active) = state.tab_titles();
            state.switch_tab((active + 1) % titles.len());
        }
        Action::OpenMap | Action::SaveAs if !native_dialogs() => state.fail_status(msg!("File dialogs are off with --offscreen, use the map_file tool")),
        Action::OpenMap => {
            let picked = file_dialog(state, |d| {
                d.add_filter(tr("TrenchDot map"), &td_doc::legacy::MAP_EXTS)
                    .add_filter(tr("Map as JSON"), &["json"])
                    .add_filter(tr("Autosave (recover a map)"), &["autosave"])
                    .pick_file()
            });
            if let Some(path) = picked
                && let Err(e) = open_map_in_tab(state, &path)
            {
                state.fail_status(msg!("Open failed: {e}", e));
            }
        }
        Action::OpenMapFile(path) => {
            if let Err(e) = open_map_in_tab(state, &path) {
                state.fail_status(msg!("Open failed: {e}", e));
            }
        }
        Action::OpenProject => {
            if let Some(dir) = file_dialog_in(None, |d| d.set_title(tr("Select Godot project folder")).pick_folder()) {
                match td_formats::game::find_project_root(&dir) {
                    Some(root) => state.load_project(&root),
                    None => state.fail_status(msg!("No project.godot found in that folder or its parents")),
                }
            }
        }
        Action::ReloadProject => {
            if let Some(root) = state.game.project_root.clone() {
                state.load_project(&root);
            }
        }

        // The MCP save ops call save_map themselves, so only saves from the menu, the toolbar and the keys come here.
        Action::Save => match state.doc.path.clone() {
            Some(p) => match state.save_map(&p) {
                Ok(()) => state.trust_after_save(&p),
                Err(e) => state.fail_status(msg!("Save failed: {e}", e)),
            },
            None => execute(state, Action::SaveAs, ctx),
        },
        Action::SaveAs => {
            let name = state.doc.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "map.tdm".into());
            let picked =
                file_dialog(state, |d| d.add_filter(tr("TrenchDot map"), &["tdm"]).add_filter(tr("Map as JSON"), &["json"]).set_file_name(name).save_file());
            if let Some(path) = picked {
                match state.save_map(&path) {
                    Ok(()) => state.trust_after_save(&path),
                    Err(e) => state.fail_status(msg!("Save failed: {e}", e)),
                }
            }
        }
        Action::Undo => {
            if let Some(l) = state.undo() {
                state.set_status(msg!("Undo {l}", l));
                state.bind_status_to_selection();
            }
        }
        Action::Redo => {
            if let Some(l) = state.redo() {
                state.set_status(msg!("Redo {l}", l));
                state.bind_status_to_selection();
            }
        }
        Action::RepeatLast => match state.last_repeatable.clone() {
            Some(last) => execute(state, last, ctx),
            None => state.fail_status(msg!("Nothing to repeat yet, Repeat Last runs the last rotate, flip, nudge or duplicate again")),
        },
        Action::Delete => {
            if state.doc.selection.nodes.is_empty() {
                return;
            }

            let unsent = state.terrain3d_unsent();
            let n = state.doc.edit("Delete", ops::delete_selection);
            match unsent.saturating_sub(state.terrain3d_unsent()) {
                0 => state.set_status(msg!("Deleted {n} objects", n)),
                lost => state.set_status(msg_n!(
                    lost,
                    "Deleted {count} objects with {n} unsent Terrain3D region edit, undo brings it back",
                    "Deleted {count} objects with {n} unsent Terrain3D region edits, undo brings them back",
                    count = n
                )),
            }
        }
        Action::Rename => match state.doc.selection.nodes.first().copied().filter(|_| state.doc.selection.nodes.len() == 1) {
            Some(id) => {
                state.renaming = Some(id);
                state.outliner_reveal = Some(id);
            }
            None => state.fail_status(msg!("Select one object to rename it")),
        },
        Action::Duplicate if state.doc.selection.nodes.is_empty() => state.fail_status(msg!("Nothing to duplicate")),
        Action::Duplicate => {
            let offset = DVec3::new(grid, 0.0, grid);
            state.doc.edit("Duplicate", |m, s| ops::duplicate_selection(m, s, offset, opts));
        }
        Action::DuplicateMove(offset) => {
            state.doc.edit("Duplicate", |m, s| ops::duplicate_selection(m, s, offset, opts));
        }
        Action::DuplicateLinked => {
            let offset = DVec3::new(grid, 0.0, grid);
            let has_groups = state.doc.selection.nodes.iter().any(|id| matches!(state.doc.map.get(*id).map(|n| &n.kind), Some(td_doc::NodeKind::Group(_))));
            let linked = edit_or(state, "Duplicate Linked", msg!("Select objects or groups to duplicate linked"), |m, s| {
                if !has_groups {
                    ops::group_selection(m, s, "Linked", parent)?;
                }

                Some(ops::duplicate_linked(m, s, offset, opts)).filter(|ids| !ids.is_empty())
            });
            if let Some(ids) = linked {
                state.set_status(msg!("Created {n} linked group(s). Edits inside one update the others", n = ids.len()));
            }
        }
        Action::MirrorLinked { axis, gap } => {
            let choice = state.mirror_plane;
            let mirrored = edit_or(state, "Mirror Linked", msg!("Select objects or groups to mirror linked"), |m, s| {
                let is_group = |id: &NodeId| matches!(m.get(*id).map(|n| &n.kind), Some(td_doc::NodeKind::Group(_)));
                let (groups, loose): (Vec<NodeId>, Vec<NodeId>) = ops::selection_roots(m, s).into_iter().partition(is_group);
                if !loose.is_empty() {
                    let mut wrap = td_doc::Selection::default();
                    wrap.nodes.extend(loose);
                    let group = ops::group_selection(m, &mut wrap, "Mirrored", parent)?;
                    s.clear();
                    s.nodes.extend(groups);
                    s.nodes.insert(group);
                }

                td_doc::mirror::mirror_linked(m, s, axis, &choice, gap)
            });
            if let Some((copies, plane)) = mirrored {
                state.set_status(msg_n!(
                    copies.len(),
                    "Made {n} mirrored copy across the mirror plane {axis} = {at}. Editing either half changes both",
                    "Made {n} mirrored copies across the mirror plane {axis} = {at}. Editing either half changes both",
                    axis = axis_name(axis),
                    at = crate::gizmos::fmt_num(plane.at)
                ));
            }
        }
        Action::SetMirrorGap { axis, gap } => {
            let (map, sel) = (&state.doc.map, &state.doc.selection);
            let planes: Vec<_> = td_doc::mirror::selection_planes(map, sel).into_iter().filter(|p| axis.is_none_or(|a| p.plane.axis == a)).collect();
            let targets: Vec<(f64, bool)> = planes.iter().map(|p| td_doc::mirror::gap_target(map, p, gap)).collect();
            match targets.first() {
                Some(&(first, _)) => {
                    if let Some(locked) = planes.iter().find_map(|p| td_doc::mirror::gap_locked(&state.doc.map, p, gap)) {
                        let name = state.doc.map.get(locked).map(|n| n.name()).unwrap_or_default();
                        state.fail_status(msg!("{name} is locked, unlock it to change the mirror gap", name));
                    } else {
                        if targets.iter().any(|(_, moves)| *moves) {
                            state.doc.edit("Set Mirror Gap", |m, _| {
                                for p in &planes {
                                    let _ = td_doc::mirror::set_gap(m, p, gap);
                                }
                            });
                        }

                        state.set_status(msg!("Set the gap between the mirrored halves to {gap} units", gap = crate::gizmos::fmt_num(first)));
                    }
                }
                None => state.fail_status(msg!("Select one half of a mirrored pair to set the gap")),
            }
        }
        Action::MirrorAgain => match state.doc.try_edit("Mirror Again", |m, s| td_doc::mirror::mirror_again(m, s)) {
            Ok((moved, distance, plane)) => {
                state.set_status(msg_n!(
                    moved,
                    "Moved {n} linked group {distance} units back onto the mirror plane {axis} = {at}",
                    "Moved {n} linked groups {distance} units back onto the mirror plane {axis} = {at}",
                    distance = crate::gizmos::fmt_num(distance),
                    axis = axis_name(plane.axis),
                    at = crate::gizmos::fmt_num(plane.at)
                ));
                state.mirrored_again = Some((moved, distance, plane));
            }
            Err(td_doc::mirror::AgainError::NotSlid) => state.fail_status(msg!("Nothing selected was slid along its mirror plane")),
            Err(td_doc::mirror::AgainError::Locked(locked)) => {
                let name = state.doc.map.get(locked).map(|n| n.name()).unwrap_or_default();
                state.fail_status(msg!("{name} is locked, unlock it to mirror again", name));
            }
        },
        Action::ApplyMirror { distance } => match state.doc.try_edit("Apply Mirror", |m, s| td_doc::mirror::apply_mirror(m, s, distance)) {
            Ok(mut applied) => {
                state.replaced = std::mem::take(&mut applied.replaced);
                if applied.joined == 0 && applied.welded == 0 {
                    state.set_status(msg!("Applied the mirror. The halves do not form one convex brush, so they stay separate brushes"));
                } else {
                    state.set_status(msg_n!(
                        applied.joined + applied.welded,
                        "Applied the mirror, {n} piece now spans both halves",
                        "Applied the mirror, {n} pieces now span both halves"
                    ));
                }

                state.applied_mirror = Some(applied);
            }
            Err(td_doc::mirror::ApplyError::NotMirrored) => state.fail_status(msg!("Select one half of a mirrored pair to apply the mirror")),
            Err(td_doc::mirror::ApplyError::Apart) => {
                state.fail_status(msg!("The mirrored halves do not meet. Separate Linked Groups keeps them as plain copies"))
            }
        },
        Action::UnlinkGroups => {
            let freed = state.doc.try_edit("Separate Linked Groups", |m, s| match ops::unlink_groups(m, s) {
                0 => Err(()),
                n => Ok(n),
            });
            match freed {
                Ok(n) => state.set_status(msg_n!(n, "Made {n} linked group plain", "Made {n} linked groups plain")),
                Err(()) => state.fail_status(msg!("Select a linked group first")),
            }
        }
        Action::SelectLinkedGroups => {
            if td_doc::linked::sets_touched(&state.doc.map, &state.doc.selection).is_empty() {
                state.fail_status(msg!("Select a linked group first"));
            } else {
                let mut n = 0;
                state.doc.select(|m, s| n = ops::select_linked(m, s));
                if n == 0 {
                    state.fail_status(msg!("The linked copies are hidden or locked, so nothing was selected"));
                } else {
                    state.set_status(msg_n!(n, "Selected {n} linked copy", "Selected {n} linked copies"));
                }
            }
        }

        // Hammer's Texture tool has no use for objects, so Ctrl+A there takes the faces to texture.
        Action::SelectAll if state.prefs.keymap_preset == "hammer" && state.tool == ToolKind::Texture => select_all_faces(state),
        Action::SelectAll => {
            state.select_mode = SelectMode::Object;
            state.doc.select(|m, s| ops::select_all(m, s, &open_groups));
        }
        Action::SelectNone => state.doc.select(|_, s| s.clear()),
        Action::ObjectMode => {
            state.select_mode = SelectMode::Object;
            if state.doc.selection.has_faces() {
                state.doc.select(|m, s| {
                    let owners: Vec<NodeId> = s.faces.iter().map(|(id, _)| m.click_target(*id, &open_groups)).collect();
                    s.faces.clear();
                    s.nodes.extend(owners);
                });
            }
        }
        Action::FaceMode => {
            let objects = selected_faced_objects(state);
            if objects.is_empty() && !state.doc.selection.nodes.is_empty() && !state.doc.selection.has_faces() {
                state.fail_status(msg!("Select a brush or mesh first"));
                state.bind_status_to_selection();
            } else {
                state.select_mode = SelectMode::Face;
                if !objects.is_empty() || !state.doc.selection.nodes.is_empty() {
                    state.doc.select(|m, s| s.select_faces_of(m, objects));
                    report_faces(state);
                }
            }
        }
        Action::SelectAllInMode if state.select_mode == SelectMode::Face => {
            state.doc.select(ops::select_all_faces);
            report_faces(state);
        }
        Action::SelectAllInMode => state.doc.select(|m, s| ops::select_all(m, s, &open_groups)),
        Action::Cancel => {
            state.drop_group_status();
            if state.status == "Dropped the selection box" {
                state.clear_status();
            }

            if state.drop_selection_box() {
                state.set_status(msg!("Dropped the selection box"));
                state.bind_status_to_selection();
            } else if state.doc.selection.has_faces() {
                state.doc.select(|_, s| s.faces.clear());
            } else if !state.doc.selection.nodes.is_empty() {
                state.doc.select(|_, s| s.clear());
            } else if state.tool != ToolKind::Select && !(state.tool == ToolKind::Block && state.prefs.keymap_preset == "hammer") {
                state.tool = ToolKind::Select;
            } else if let Some(group) = state.close_innermost_group() {
                let name = state.doc.map.get(group).map(|n| n.name()).unwrap_or_default();
                state.set_status(msg!("Closed group {name}", name));
            }
        }
        Action::SelectInverse if state.select_mode == SelectMode::Face => state.doc.select(ops::select_inverse_faces),
        Action::SelectInverse => state.doc.select(|m, s| ops::select_inverse(m, s, &open_groups)),
        Action::SelectBrushFaces => {
            let objects = selected_faced_objects(state);
            if objects.is_empty() {
                state.fail_status(msg!("Select a brush or mesh first"));
            } else {
                state.doc.select(|m, s| s.select_faces_of(m, objects));
                report_faces(state);
            }

            state.bind_status_to_selection();
        }

        // Not pure selection changes: like TrenchBroom they delete the selecting brushes, so they stay undoable edits.
        Action::SelectTouching | Action::SelectInside => {
            let inside = action == Action::SelectInside;
            let (label, why) = if inside {
                ("Select Inside", msg!("Select Inside needs brushes selected."))
            } else {
                ("Select Touching", msg!("Select Touching needs brushes selected."))
            };
            let stencils = state.doc.selection.brushes(&state.doc.map).len();
            if edit_or(state, label, why, |m, s| (!s.brushes(m).is_empty()).then(|| ops::select_touching(m, s, &open_groups, inside))).is_some() {
                let n = state.doc.selection.nodes.len();
                state.set_status(match (n, inside) {
                    (0, true) => msg_n!(stencils, "Nothing inside, deleted {n} selecting brush", "Nothing inside, deleted {n} selecting brushes"),
                    (0, false) => msg_n!(stencils, "Nothing touching, deleted {n} selecting brush", "Nothing touching, deleted {n} selecting brushes"),
                    _ => msg_n!(n, "Selected {n} object", "Selected {n} objects"),
                });
            }

            state.bind_status_to_selection();
        }
        Action::SelectSiblings => state.doc.select(ops::select_siblings),
        Action::SelectSameMaterial => {
            let mat = first_selected_material(state).unwrap_or_else(|| state.current_material.clone());
            state.doc.select(|m, s| ops::select_by_material(m, s, &mat, &open_groups));
        }
        Action::Group => {
            edit_or(state, "Group", msg!("Nothing to group"), |m, s| ops::group_selection(m, s, "Group", parent));
        }
        Action::Ungroup => {
            let map = &state.doc.map;
            if state.doc.selection.nodes.iter().any(|id| matches!(map.get(*id).map(|n| &n.kind), Some(td_doc::NodeKind::Group(_)))) {
                state.doc.edit("Ungroup", ops::ungroup_selection);
            } else {
                state.fail_status(msg!("Nothing to ungroup, select a group"));
            }
        }
        Action::HideSelected => state.doc.edit("Hide", ops::hide_selection),
        Action::IsolateSelected => state.doc.edit("Isolate", |m, s| ops::isolate_selection(m, s)),
        Action::UnhideAll if !state.doc.map.nodes.values().any(|n| n.hidden) => state.fail_status(msg!("Nothing is hidden")),
        Action::UnhideAll => state.doc.edit("Show All", |m, _| ops::unhide_all(m)),
        Action::LockSelected => state.doc.edit("Lock", |m, s| {
            let roots = ops::selection_roots(m, s);
            ops::set_locked(m, &roots, true);
            s.clear();
        }),
        Action::UnlockAll => state.doc.edit("Unlock All", |m, _| {
            let ids: Vec<NodeId> = m.nodes.keys().copied().collect();
            ops::set_locked(m, &ids, false);
        }),
        Action::GridDown => {
            state.grid = (state.grid / 2.0).max(0.125);
            state.set_status(msg!("Grid {grid}", grid = state.grid));
        }
        Action::GridUp => {
            state.grid = (state.grid * 2.0).min(1024.0);
            state.set_status(msg!("Grid {grid}", grid = state.grid));
        }
        Action::SetGrid(n) => {
            state.grid = grid_step(n);
            state.set_status(msg!("Grid {grid}", grid = state.grid));
        }
        Action::ToggleSnap => state.snap = !state.snap,
        Action::UiScaleUp | Action::UiScaleDown | Action::UiScaleReset => {
            match action {
                Action::UiScaleUp => state.prefs.step_ui_scale(1),
                Action::UiScaleDown => state.prefs.step_ui_scale(-1),
                _ => {
                    state.prefs.ui_scale = 1.0;
                    state.prefs.follow_display_scaling = true;
                }
            }

            state.set_status(msg!("UI scale {percent}%", percent = format!("{:.0}", state.prefs.ui_scale * 100.0)));
        }
        Action::ToggleUvLock => {
            state.uv_lock = !state.uv_lock;
            state.set_status(if state.uv_lock { msg!("UV lock on") } else { msg!("UV lock off") });
        }
        Action::ToggleTransformGizmo => {
            state.prefs.transform_gizmo = !state.prefs.transform_gizmo;
            state.set_status(if state.prefs.transform_gizmo { msg!("Transform gizmo on") } else { msg!("Transform gizmo off") });
        }
        Action::ToggleBoxSelect => {
            state.prefs.box_select = !state.prefs.box_select;
            state.set_status(if state.prefs.box_select { msg!("Box select on") } else { msg!("Box select off") });
        }
        Action::ToggleXray => {
            state.prefs.box_xray = !state.prefs.box_xray;
            state.set_status(if state.prefs.box_xray { msg!("X-ray on") } else { msg!("X-ray off") });
        }
        Action::ToggleGodotOverlays => {
            state.prefs.godot_overlays = !state.prefs.godot_overlays;
            state.set_status(if state.prefs.godot_overlays { msg!("Godot overlays shown") } else { msg!("Godot overlays hidden") });
        }
        Action::ToggleVoidPreview => {
            state.prefs.preview_void_cull = !state.prefs.preview_void_cull;
            state.set_status(if state.prefs.preview_void_cull { msg!("Void culling preview on") } else { msg!("Void culling preview off") });
        }
        Action::ToggleTerrainLod => {
            state.prefs.terrain_lod = !state.prefs.terrain_lod;
            state.set_status(if state.prefs.terrain_lod { msg!("Terrain level of detail on") } else { msg!("Terrain level of detail off") });
        }
        Action::ToggleWalkable => toggle_walkable(state),
        Action::ToggleTextured => {
            state.prefs.shade = match state.prefs.shade {
                Shade::Textured => Shade::Flat,
                Shade::Flat => Shade::Lit,
                Shade::Lit if state.doc.map.lightmap.is_some() => Shade::Baked,
                Shade::Lit | Shade::Baked => Shade::Wireframe,
                Shade::Wireframe => Shade::Textured,
            };
            state.set_status(shading_status(state.prefs.shade));
        }
        Action::SetShade(s) => {
            state.prefs.shade = if state.prefs.shade == s && s.is_lit() { Shade::Textured } else { s };
            if state.prefs.shade == Shade::Baked && state.doc.map.lightmap.is_none() {
                state.set_status(msg!("Shading: baked, but nothing is baked yet. Godot > Bake Lighting makes the light maps"));
            } else {
                state.set_status(shading_status(state.prefs.shade));
            }
        }
        Action::SetBakeView(v) => {
            state.prefs.bake_view = v;
            state.prefs.shade = Shade::Baked;

            state
                .set_status(Msg { en: format!("Baked view shows {}", v.label().to_lowercase()), shown: trf!("Baked view shows {view}", view = tr(v.label())) });
        }
        Action::SetTheme(t) => {
            state.prefs.theme = t;
            state.set_status(Msg { en: format!("Theme: {}", t.label()), shown: trf!("Theme: {theme}", theme = tr(t.label())) });
        }
        Action::SetLanguage(l) => {
            state.prefs.language = l.code().into();
            // Switch now so the status below is worded in the new language, App::ui sets it again every frame.
            crate::i18n::set(l);
            state.set_status(crate::msg!("Language: {name}", name = l.name()));
        }
        Action::CsgSubtract => {
            let cutters = state.doc.selection.brushes(&state.doc.map);
            let carve = state.carve_material;
            // A cutter that overlaps nothing would only be deleted, often a brush a stray click selected instead.
            let cut = state.doc.try_edit("CSG Subtract", |m, s| Some(ops::csg_subtract(m, s, carve)).filter(|(n, _)| *n > 0).ok_or(()));
            match (cut, &cutters[..]) {
                (Ok((n, replaced)), _) => {
                    state.replaced = replaced;
                    state.set_status(msg!("Subtracted from {n} brushes", n));
                }
                (Err(()), []) => state.fail_status(msg!("Select the box to cut out, then Subtract. It cuts every brush it overlaps")),
                (Err(()), [one]) => {
                    let name = state.doc.map.get(*one).map(|n| n.name()).unwrap_or_default();
                    state.fail_status(msg!("Nothing to cut, the selected {name} overlaps no other brush", name));
                }
                (Err(()), _) => state.fail_status(msg!("Nothing to cut, the selected brushes overlap no other brush")),
            }
        }
        Action::CsgMerge | Action::CsgIntersect => {
            let before = state.doc.selection.brushes(&state.doc.map);
            let result = if action == Action::CsgMerge {
                let mat = state.current_material.clone();
                edit_or(state, "CSG Merge", msg!("Select at least two brushes to merge"), |m, s| ops::csg_merge(m, s, &mat))
            } else {
                edit_or(state, "CSG Intersect", msg!("Select at least two brushes that intersect"), ops::csg_intersect)
            };
            if let Some(new_id) = result {
                state.replaced = before.into_iter().map(|id| (id, vec![new_id])).collect();
            }
        }
        Action::CsgHollow => {
            let t = state.hollow_thickness.max(state.grid.min(state.hollow_thickness));
            if state.doc.selection.brushes(&state.doc.map).is_empty() {
                state.fail_status(msg!("Select a solid brush to hollow it into a room"));
                return;
            }

            match state.doc.try_edit("Hollow", |m, s| Some(ops::csg_hollow(m, s, t)).filter(|r| !r.is_empty()).ok_or(())) {
                Ok(replaced) => state.replaced = replaced,
                Err(()) => {
                    state.fail_status(msg!("Nothing to hollow, the selection is too thin for walls {t} units thick. Lower Wall thickness in Brush > CSG", t))
                }
            }
        }
        Action::BridgeFaces => {
            let picked: Vec<(NodeId, usize)> = state.doc.selection.faces.iter().copied().collect();
            let [(a, fa), (b, fb)] = picked[..] else {
                state.fail_status(msg!("Select two faces to bridge, on one brush or two"));
                return;
            };
            let built = match (state.doc.map.brush(a), state.doc.map.brush(b)) {
                (Some(ba), Some(bb)) => td_geom::bridge::bridge_faces(ba, fa, bb, fb).ok(),
                _ => None,
            };
            let Some(brush) = built else {
                state.fail_status(msg!("These faces lie in one plane, there is nothing between them to fill"));
                return;
            };
            state.doc.edit("Bridge Faces", |m, s| {
                let parent = m.get(a).and_then(|n| n.parent).unwrap_or(m.default_layer());
                s.clear();
                s.nodes.insert(m.insert(parent, td_doc::NodeKind::Brush(brush)));
            });
        }
        Action::Rotate { axis, degrees } => {
            if state.doc.selection.transformables(&state.doc.map).is_empty() {
                state.fail_status(msg!("Select objects to rotate"));
                return;
            }

            let center = ops::rotate_center(&state.doc.map, &state.doc.selection, axis, opts.grid);
            let mut dir = DVec3::ZERO;
            dir[axis] = 1.0;
            let m = ops::rotation_about(center, dir, degrees);
            state.doc.edit("Rotate", |map, s| ops::transform_selection(map, s, &m, opts));
        }
        Action::Flip { axis } => {
            if state.doc.selection.transformables(&state.doc.map).is_empty() {
                state.fail_status(msg!("Select objects to flip"));
                return;
            }

            let center = ops::flip_center(&state.doc.map, &state.doc.selection, opts.grid);
            let m = ops::flip_about(center, axis);
            state.doc.edit("Flip", |map, s| ops::transform_selection(map, s, &m, opts));
        }
        Action::Align { axis, to } => {
            if ops::selection_units(&state.doc.map, &state.doc.selection).len() < 2 {
                state.fail_status(msg!("Select at least two objects to align"));
                return;
            }

            let result = state.doc.try_edit("Align", |m, s| Some(ops::align_selection(m, s, axis, to, opts)).filter(|n| *n > 0).ok_or(()));
            if result.is_err() {
                state.fail_status(msg!("Nothing to align, the objects already line up"));
            }
        }
        Action::Distribute { axis } => {
            if ops::selection_units(&state.doc.map, &state.doc.selection).len() < 3 {
                state.fail_status(msg!("Select at least three objects to distribute"));
                return;
            }

            let result = state.doc.try_edit("Distribute", |m, s| Some(ops::distribute_selection(m, s, axis, opts)).filter(|n| *n > 0).ok_or(()));
            if result.is_err() {
                state.fail_status(msg!("Nothing to distribute, the gaps are already equal"));
            }
        }
        Action::DropToFloor => {
            if state.doc.selection.nodes.is_empty() {
                state.fail_status(msg!("Select the objects to drop first"));
                return;
            }

            let result = state.doc.try_edit("Drop to Floor", |m, s| Some(ops::drop_selection(m, s, opts)).filter(|n| *n > 0).ok_or(()));
            if result.is_err() {
                state.fail_status(msg!("Nothing to drop, the objects already rest on something or have nothing under them"));
            }
        }
        Action::SnapToWall => {
            if state.doc.selection.nodes.is_empty() {
                state.fail_status(msg!("Select the objects to snap first"));
                return;
            }

            let result = state.doc.try_edit("Snap to Wall", |m, s| Some(ops::snap_to_wall_selection(m, s, opts)).filter(|n| *n > 0).ok_or(()));
            if result.is_err() {
                state.fail_status(msg!("Nothing to snap, the objects already touch a wall or have none beside them"));
            }
        }
        Action::Nudge(offset) => {
            if !state.doc.selection.nodes.is_empty() {
                state.doc.edit("Move", |m, s| ops::translate_selection(m, s, offset, opts));
            }
        }
        Action::SetTool(t) => {
            state.drop_selection_box();
            state.tool = if state.tool == t { ToolKind::Select } else { t };
            state.set_status(Msg { en: format!("{} tool", state.tool.label()), shown: trf!("{tool} tool", tool = tr(state.tool.label())) });
            state.bind_status_to_tool();
            if state.tool == ToolKind::Volume {
                let class = state.prefs.volume_class.clone();
                match crate::entity_pack::install_for_wizard(state, &[&class]) {
                    Ok(Some(report)) => {
                        let report = report.message();
                        state.set_status(Msg::filled("Volume tool. {summary}", &[("summary", &report.en, &report.shown)]));
                    }
                    Ok(None) => {}
                    Err(e) => state.fail_status(e),
                }
            }
        }
        Action::EditMesh => {
            if state.tool == ToolKind::Mesh {
                state.tool = ToolKind::Select;
                state.set_status(msg!("Object mode"));
                return;
            }

            let has_meshes = !state.doc.selection.meshes(&state.doc.map).is_empty();
            if !has_meshes && !state.doc.selection.brushes(&state.doc.map).is_empty() {
                state.doc.edit("Convert to Mesh", |m, s| ops::convert_to_mesh(m, s, false));
            }

            state.tool = ToolKind::Mesh;
            let (verts, tris) = edit_mesh_weight(state);
            if verts > HEAVY_VERTS || tris > HEAVY_TRIS {
                // High-res meshes are heavy to edit vertex by vertex, warn but never block, the tools still work.
                state.set_status(msg!("Mesh edit mode, {verts} vertices, {tris} triangles, editing may be slow (Tab returns)", verts, tris));
            } else {
                state.set_status(msg!("Mesh edit mode (Tab returns to object mode)"));
            }
        }
        Action::ToggleEditMode => {
            if matches!(state.tool, ToolKind::Mesh | ToolKind::Vertex) {
                state.tool = ToolKind::Select;
                state.set_status(msg!("Object mode"));
            } else if !state.doc.selection.meshes(&state.doc.map).is_empty() {
                execute(state, Action::EditMesh, ctx);
            } else if !state.doc.selection.brushes(&state.doc.map).is_empty() {
                state.tool = ToolKind::Vertex;
                state.set_status(msg!("Vertex editing the selected brushes (Tab returns). To edit them as a mesh, use Mesh > Edit Mesh"));
            } else {
                state.fail_status(msg!("Select a brush or mesh, then Tab edits its vertices"));
            }
        }
        Action::ConvertToMesh => {
            let n = state.doc.edit("Convert to Mesh", |m, s| ops::convert_to_mesh(m, s, false)).len();
            state.set_status(msg!("Converted {n} brush(es) to meshes", n));
        }
        Action::ConvertToBrushes => {
            let n = state.doc.edit("Convert to Brushes", ops::convert_to_brushes).len();
            state.set_status(msg!("Converted {n} mesh(es) to convex brushes", n));
        }
        Action::JoinMeshes => {
            edit_or(state, "Join Meshes", msg!("Select two or more meshes or brushes to join"), ops::join_meshes);
        }
        Action::FocusSelection => {
            let b = selection_bounds(state);
            state.focus_request = Some(if b.is_empty() { state.bounds_of(state.doc.map.layers.clone()) } else { b });
        }
        Action::CreateBrushEntity(classname) => {
            edit_or(state, "Create Brush Entity", msg!("Select brushes first"), |m, s| ops::create_brush_entity(m, s, &classname, parent));
        }
        Action::CreatePointEntity { classname, at } => {
            let origin = state.snap(at.or(state.cursor_world).unwrap_or(DVec3::ZERO));
            state.doc.edit("Create Entity", |m, s| {
                let id = ops::create_point_entity(m, parent, &classname, origin);
                s.clear();
                s.select_node(id);
            });
        }
        Action::PlaceEntities { classnames, at, normal, row } => place_entities(state, &classnames, at, normal, row),
        Action::PlaceModel { path, at } => match place_model_mesh(state, &path, at) {
            Ok(msg) => state.set_status(msg),
            Err(e) => state.fail_status(msg!("Place model failed: {e}", e)),
        },
        Action::CreateDecal { material, at, normal, size } => create_decal(state, &material, at, normal, size),
        Action::MoveToWorld => {
            let layer = state.valid_layer();
            edit_or(state, "Move to World", msg!("Select brushes first"), |m, s| (!s.geometry(m).is_empty()).then(|| ops::move_brushes_to_world(m, s, layer)));
        }
        Action::MoveToLayer(layer) => state.doc.edit("Move to Layer", |m, s| ops::move_to_layer(m, s, layer)),
        Action::AddLayer => {
            let n = state.doc.map.layers.len() + 1;
            let id = state.doc.edit("Add Layer", |m, _| m.add_layer(&format!("Layer {n}")));
            state.current_layer = id;
        }
        Action::SnapVertices => state.doc.edit("Snap Vertices", |m, s| ops::snap_vertices(m, s, grid)),
        Action::ApplyMaterial(name) => {
            state.current_material = name.clone();
            state.note_material(&name);
            if !state.doc.selection.is_empty() {
                state.doc.edit("Apply Material", |m, s| ops::apply_material(m, s, &name));
            }
        }
        Action::Copy | Action::Cut => {
            let roots = ops::selection_roots(&state.doc.map, &state.doc.selection);
            if roots.is_empty() {
                return;
            }

            ctx.copy_text(format::nodes_to_string(&state.doc.map, &roots));
            if action == Action::Cut {
                state.doc.edit("Cut", ops::delete_selection);
            }

            state.set_status(msg!("Copied {n} objects", n = roots.len()));
        }
        Action::Paste(text) => paste(state, &text, false),
        Action::PasteBeside(text) => paste(state, &text, true),
        Action::OpenGroup => {
            let groups: Vec<NodeId> = state
                .doc
                .selection
                .nodes
                .iter()
                .copied()
                .filter(|id| matches!(state.doc.map.get(*id).map(|n| &n.kind), Some(td_doc::NodeKind::Group(_))))
                .collect();
            match groups.first() {
                Some(g) if state.open_groups.contains(g) => {
                    let name = state.doc.map.get(*g).map(|n| n.name()).unwrap_or_default();
                    state.set_status(msg!("Group {name} is already open", name));
                }
                Some(g) => {
                    state.open_group_unselected(*g);
                }
                None => state.fail_status(msg!("Select a group to open it")),
            }
        }
        Action::CloseGroup => {
            if let Some(g) = state.innermost_open_group() {
                state.open_groups.retain(|o| *o != g);
                state.doc.select(|_, s| {
                    s.clear();
                    s.nodes.insert(g);
                });
                let name = state.doc.map.get(g).map(|n| n.name()).unwrap_or_default();
                state.set_status(msg!("Closed group {name}", name));
            }
        }

        // Handled by the app, which owns dialogs, viewports and tool state.
        Action::ShowCommandPalette
        | Action::ShowToolsPopup
        | Action::BakeLighting
        | Action::ExportGlb
        | Action::ExportObj
        | Action::ShowShapeDialog
        | Action::ShowSweepDialog
        | Action::ShowArrayDialog
        | Action::ShowBevelDialog
        | Action::ShowRoofDialog
        | Action::ShowAutoMaterialsDialog
        | Action::ShowTransformDialog
        | Action::TieToEntity
        | Action::FlipHorizontal
        | Action::FlipVertical
        | Action::ShowFindDialog
        | Action::ShowSplineDialog
        | Action::ShowTrimDialog
        | Action::ShowRandomFillDialog
        | Action::ShowTerrainDialog
        | Action::ShowTerrain3DDialog
        | Action::ShowKeymap
        | Action::ShowUvEditor
        | Action::MeshOp(_)
        | Action::ExtrudeFaces
        | Action::StoreCamera(_)
        | Action::RecallCamera(_) => {}
        Action::RunGodotProject => run_project(state),
        // A second Godot editor with the project could not take the live link port, so show the one that has it.
        Action::OpenGodotEditor | Action::FocusGodot => match &state.link {
            Some(link) if state.godot_has_project() => {
                link.request(crate::live_link::Request::Focus);
                if action == Action::OpenGodotEditor {
                    state.set_status(msg!("The Godot editor already has this project open, showing it"));
                }
            }
            _ => launch_godot(state, true),
        },
        Action::BuildInGodot => build_in_godot(state),
        Action::ToggleLiveMode => {
            if !state.prefs.live_mode && !state.prefs.live_link {
                state.fail_status(Msg::key(LIVE_LINK_OFF));
                return;
            }

            state.prefs.live_mode = !state.prefs.live_mode;
            state.set_status(match (state.prefs.live_mode, state.godot_has_project()) {
                (true, true) => msg!("Live mode on: edits reach Godot before you save"),
                (true, false) => msg!("Live mode on: edits reach Godot once its editor has this project and map open"),
                (false, _) => msg!("Live mode off: Godot keeps what it shows until the next save"),
            });
        }
        Action::CreateDisplacement(power) => {
            let faces = displacement_candidates(state);
            let n = state.doc.edit("Create Displacement", |m, _| td_doc::terrain::create_displacements(m, &faces, power));
            if n == 0 {
                let preset = state.prefs.keymap_preset.clone();
                state.fail_status(Msg::in_both(i18n::current(), || {
                    trf!("Select quad faces ({click}) or brushes with a top face", click = chord_label(&preset, ClickRule::ReplaceFace))
                }));
            } else {
                state.set_status(msg!("{n} displacement(s) with power {power}", n, power));
            }

            if n > 0 {
                state.tool = ToolKind::Sculpt;
            }
        }
        Action::RemoveDisplacement => {
            let faces = displacement_candidates(state);
            state.doc.edit("Remove Displacement", |m, _| td_doc::terrain::remove_displacements(m, &faces));
        }
        Action::SewDisplacements => {
            let targets = state.doc.selection.brushes(&state.doc.map);
            let faces = td_doc::terrain::displacement_faces(&state.doc.map, &targets);
            let n = state.doc.edit("Sew Displacements", |m, _| td_doc::terrain::sew(m, &faces));
            state.set_status(msg!("Sewed {n} shared vertices", n));
        }
        Action::SendTerrain3D => {
            if state.doc.map.has_terrain3d() {
                state.send_terrain3d(&Default::default());
            } else {
                state.fail_status(msg!("The map has no Terrain3D to send"));
            }
        }
        Action::TerrainFlatten => {
            let ids = state.doc.selection.terrains(&state.doc.map);
            state.doc.edit("Flatten Terrain", |m, _| {
                for id in &ids {
                    if let Some(t) = m.terrain_mut(*id) {
                        t.heights.iter_mut().for_each(|h| *h = 0.0);
                    }
                }
            });
        }
        Action::TerrainAutoPaint => {
            let ids = state.doc.selection.terrains(&state.doc.map);
            let base = state.auto_paint_base;
            state.doc.edit("Auto Paint Terrain", |m, _| {
                for id in &ids {
                    if let Some(t) = m.terrain_mut(*id) {
                        t.auto_paint_from(base);
                    }
                }
            });
        }
        Action::ImportQuakeMap => {
            if let Some(path) = file_dialog(state, |d| d.add_filter(tr("Quake / TrenchBroom map"), &["map"]).pick_file()) {
                match import_quake_map(state, &path) {
                    Ok(_) => crate::texture_convert::offer_for_map(state, &path),
                    Err(e) => state.fail_status(msg!("Import failed: {e}", e)),
                }
            }
        }
        Action::ImportVmf => {
            if let Some(path) = file_dialog(state, |d| d.add_filter(tr("Hammer map"), &["vmf"]).pick_file()) {
                match import_vmf(state, &path, Box::new(|_| true)) {
                    Ok(_) => crate::texture_convert::offer_for_map(state, &path),
                    Err(e) => state.fail_status(msg!("Import failed: {e}", e)),
                }
            }
        }
        Action::ConvertTextures => crate::texture_convert::convert_folder_dialog(state),
        Action::ExportQuakeMap | Action::ExportQuakeMapCordon => {
            let name = state.doc.path.as_ref().and_then(|p| p.file_stem()).map(|s| format!("{}.map", s.to_string_lossy())).unwrap_or_else(|| "map.map".into());
            if let Some(path) = file_dialog(state, |d| d.add_filter(tr("Quake / TrenchBroom map"), &["map"]).set_file_name(name).save_file()) {
                let options = td_formats::quake_map::ExportOptions { cordon: action == Action::ExportQuakeMapCordon, ..Default::default() };
                match std::fs::write(&path, td_formats::quake_map::export_with(&state.doc.map, options)) {
                    Ok(()) => state.set_status(msg!("Exported {path}", path = path.display())),
                    Err(e) => state.fail_status(msg!("Export failed: {e}", e)),
                }
            }
        }
        Action::ImportModel(mode) => {
            let Some(picked) = file_dialog(state, |d| d.add_filter(tr("Models"), &crate::models::MODEL_EXTS).pick_file()) else { return };
            let path = if mode == ModelImport::Prop { prop_model_in_project(state, &picked) } else { Some(picked) };
            if let Some(path) = path {
                let at = state.snap(state.cursor_world.unwrap_or(DVec3::ZERO));
                match import_model(state, &path, mode, at) {
                    Ok((_, status)) => state.set_status(status),
                    Err(e) => state.fail_status(msg!("Import failed: {e}", e)),
                }
            }
        }
        Action::ReloadModels => {
            state.models.clear();
            state.model_thumbs.clear();
            let game = state.game.clone();
            state.model_library.rescan(&game);
            state.set_status(msg!("Models reloaded"));
        }
        Action::SetCordonFromSelection => {
            let b = selection_bounds(state);
            if b.is_empty() {
                state.fail_status(msg!("Select the objects that define the cordon"));
                return;
            }

            state.doc.edit("Set Cordon", |m, _| {
                m.editor.cordon = Some(b);
                m.editor.cordon_enabled = true;
            });
        }
        Action::ToggleCordon => {
            if state.doc.map.editor.cordon.is_none() {
                state.fail_status(msg!("No cordon set, use View > Cordon > Set Cordon from Selection"));
                return;
            }

            state.doc.edit("Toggle Cordon", |m, _| m.editor.cordon_enabled = !m.editor.cordon_enabled);
        }
        Action::ClearCordon => state.doc.edit("Clear Cordon", |m, _| {
            m.editor.cordon = None;
            m.editor.cordon_enabled = false;
        }),
        Action::Justify(mode) => {
            let faces = crate::texture_ops::target_faces(state);
            let n = crate::texture_ops::justify(state, &faces, mode, state.treat_as_one);
            state
                .set_status(Msg { en: format!("Justified {n} faces {}", mode.label()), shown: trf!("Justified {n} faces {mode}", n, mode = tr(mode.label())) });
        }
        Action::ToggleTreatAsOne => {
            state.treat_as_one = !state.treat_as_one;
            state.set_status(if state.treat_as_one { msg!("Treat as one: on") } else { msg!("Treat as one: off") });
        }
        Action::ResetTexture => {
            let faces = crate::texture_ops::target_faces(state);
            crate::texture_ops::reset(state, &faces, DVec2::ONE);
        }
        Action::CopyAlignment => match crate::texture_ops::target_faces(state).first() {
            Some(face) => {
                crate::texture_ops::eyedropper(state, *face);
            }
            None => state.fail_status(msg!("Select a face to copy its alignment")),
        },
        Action::PasteAlignment => {
            let faces = crate::texture_ops::target_faces(state);
            if crate::texture_ops::paste_alignment(state, &faces, false) == 0 {
                state.fail_status(msg!("Nothing to paste, copy a face alignment first"));
            }
        }
        Action::TexelDensity(d) => {
            let faces = crate::texture_ops::target_faces(state);
            let n = crate::texture_ops::set_density(state, &faces, d);
            state.set_status(msg!("Texel density {d} on {n} faces", d, n));
        }
        Action::ReloadMaterials => {
            state.material_reload = true;
            state.set_status(msg!("Reloading materials"));
        }
        Action::AlignTextureToView | Action::MeshUv(_) | Action::ShowHotspotEditor | Action::EditHotspots(_) => {}
        Action::HotspotTexture => {
            let n = hotspot_texture(state);
            if n == 0 {
                state.fail_status(msg!("No hotspot rectangles for the selected faces' materials (add <texture>.hotspots.json)"));
            } else {
                state.set_status(msg!("Hotspot textured {n} face(s)", n));
            }
        }
        Action::CreatePrefab => create_prefab(state),
        Action::ExplodeInstances => explode_instances(state),
        Action::InsertPrefab => {
            if let Some(path) = file_dialog(state, |d| d.add_filter(tr("TrenchDot map"), &td_doc::legacy::MAP_EXTS).pick_file()) {
                let reference = prefab_reference(&path, state.doc.path.as_deref(), state.game.project_root.as_deref());
                let origin = state.snap(state.cursor_world.unwrap_or(DVec3::ZERO));
                state.doc.edit("Insert Prefab", |m, s| {
                    let id = m.insert(
                        parent,
                        td_doc::NodeKind::Instance(td_doc::map::Instance { path: reference, origin, angles: DVec3::ZERO, fixup: String::new() }),
                    );
                    s.clear();
                    s.select_node(id);
                });
            }
        }
        Action::OpenPrefab => {
            let Some((_, inst)) = selected_instances(state).into_iter().next() else { return };
            match crate::prefabs::resolve(&inst.path, state.doc.path.as_deref(), state.game.project_root.as_deref()) {
                Some(p) => {
                    if let Err(e) = open_map_in_tab(state, &p) {
                        state.fail_status(msg!("Cannot open prefab: {e}", e));
                    }
                }
                None => state.fail_status(msg!("Cannot resolve prefab path")),
            }
        }
        Action::ActivateScatter(id) => {
            if let Some(set) = state.doc.map.scatter(id) {
                let name = set.name.clone();
                state.active_scatter = Some(id);
                state.tool = ToolKind::Scatter;
                state.set_status(msg!("Painting into scatter set '{name}'", name));
            }
        }
        Action::NewScatterSet => {
            crate::scatter_tool::new_empty_set(state);
            state.set_status(msg!("New scatter set, drag models into it from the Models panel"));
        }
        Action::ScatterFill => {
            let seed = state.prefs.scatter.seed;
            let mut rng = td_doc::scatter::Rng::new(if seed == 0 { time_seed() } else { seed });
            match crate::scatter_tool::fill(state, &mut rng) {
                Ok(n) => state.set_status(msg!("Filled the scatter targets with {n} instances", n)),
                Err(e) => state.fail_status(e),
            }
        }
        Action::ScatterPreset(name) => {
            crate::scatter_tool::new_set_from_preset(state, &name);
        }

        // The app opens the content wizard for these.
        Action::InstallNatureModels | Action::ShowProjectContent | Action::ShowAddonSetup => {}
        Action::InstallGameplayEntities => match crate::entity_pack::install_in_project(state) {
            Ok(report) => state.set_status(report.message()),
            Err(e) => state.fail_status(e),
        },
        Action::ScatterToEntities => {
            let sets: Vec<NodeId> = state.doc.selection.nodes.iter().copied().filter(|id| state.doc.map.scatter(*id).is_some()).collect();
            let n: usize = sets.into_iter().map(|id| crate::scatter_tool::bake_to_entities(state, id)).sum();
            state.set_status(msg!("Converted {n} scatter instances to entities", n));
        }
        Action::SetBlendMaterial => {
            let material = state.current_material.clone();
            let n = crate::blend_tool::set_blend_material(state, Some(&material));
            let keys = shortcut_hint(&state.prefs, &Action::SetTool(ToolKind::Blend)).map(|k| format!(" ({k})")).unwrap_or_default();
            state.set_status(msg!("{material} blends into {n} faces, paint the blend with the Blend tool{keys}", material, n, keys));
        }
        Action::ClearBlendMaterial => {
            let n = crate::blend_tool::set_blend_material(state, None);
            state.set_status(msg!("Removed the blend material from {n} faces", n));
        }
        Action::SetBlendTiling { detile, uv_scale, sharpen } => {
            let n = crate::blend_tool::set_blend_tiling(state, detile, uv_scale, sharpen);
            let (uv_scale, detile) = (format!("{uv_scale:.2}"), format!("{detile:.2}"));
            state.set_status(msg!("{n} faces now repeat the blend material {uv_scale}x with de-tiling {detile}", n, uv_scale, detile));
        }
        Action::MakeDoor { kind, trigger } => {
            let ids: Vec<NodeId> = state.doc.selection.nodes.iter().copied().collect();
            let classes = [kind.classname(), if trigger { "trigger_multiple" } else { "" }];
            if let Err(e) = crate::entity_pack::with_pack(state, &classes, |state| crate::entity_wizards::make_door(state, &ids, &kind, trigger)) {
                state.fail_status(e);
            }
        }
        Action::MakePlatform => {
            let ids: Vec<NodeId> = state.doc.selection.nodes.iter().copied().collect();
            let b = state.doc.map.bounds_of(ids.iter().copied());
            let travel = DVec3::new(0.0, (b.size().y * 4.0).max(grid * 8.0), 0.0);
            let made = crate::entity_pack::with_pack(state, &["func_platform"], |state| {
                crate::entity_wizards::make_platform(state, &ids, travel, 0)?;
                state.set_status(msg!("func_platform created, drag the travel handle to set where it goes"));
                Ok(())
            });
            if let Err(e) = made {
                state.fail_status(e);
            }
        }
        Action::VolumeAroundSelection(classname) => {
            let b = state.doc.map.bounds_of(state.doc.selection.nodes.iter().copied());
            if b.is_empty() {
                state.fail_status(msg!("Select what the volume should surround"));
                return;
            }

            let props = crate::volume_tool::default_props(&classname);
            let made = crate::entity_pack::with_pack(state, &[&classname], |state| {
                crate::entity_wizards::make_volume(state, &classname, &b.expanded(grid), &props, Vec::new())
            });
            if let Err(e) = made {
                state.fail_status(e);
            }
        }

        Action::ShowScatterPanel
        | Action::ShowLinkDialog
        | Action::ShowLogicGraph
        | Action::ShowReference
        | Action::ShowPreferences
        | Action::CheckForUpdates
        | Action::ToggleMaximizeView
        | Action::ToggleMouseLook
        | Action::ViewLayout(_)
        | Action::ToggleView(_) => {}
        Action::CreateBrushFromBounds => {
            let b = state.last_bounds;
            let mat = state.current_material.clone();
            if let Ok(brush) = td_geom::Brush::from_aabb(&b, &mat) {
                state.doc.edit("Create Brush", |m, s| {
                    let id = ops::create_brush(m, parent, brush);
                    s.clear();
                    s.select_node(id);
                });
            }
        }
    }
}

/// Saves every map with unsaved changes, asking for a file name for untitled ones. Returns false when one was not
/// saved, its tab is then left active.
pub fn save_all(state: &mut EditorState, ctx: &egui::Context) -> bool {
    let start = state.active_tab.min(state.tabs.len());
    for i in state.modified_tabs() {
        state.switch_tab(i);
        execute(state, Action::Save, ctx);
        if state.doc.is_modified() {
            return false;
        }
    }

    state.switch_tab(start);
    true
}

pub fn time_seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7)
}

/// Opens a map in a new tab, or in the current one when it is an untouched empty map.
pub fn open_map_in_tab(state: &mut EditorState, path: &std::path::Path) -> Result<(), String> {
    let path = crate::state::absolute(path);
    let path = path.as_path();
    let map_path = crate::state::autosave_source(path).unwrap_or_else(|| path.to_path_buf());
    let active = state.active_tab.min(state.tabs.len());
    let existing = (0..=state.tabs.len()).position(|i| {
        let doc = if i == active { &state.doc } else { &state.tabs[if i > active { i - 1 } else { i }].doc };
        doc.path.as_deref() == Some(map_path.as_path())
    });
    if let Some(i) = existing {
        state.switch_tab(i);
        if map_path != path {
            state.set_status(msg!("{path} is already open, close its tab to recover the autosave", path = map_path.display()));
        }

        return Ok(());
    }

    let untouched = state.doc.path.is_none() && !state.doc.is_modified() && state.doc.map.nodes.len() <= 1;
    if untouched {
        return state.open_map(path);
    }

    state.open_tab(crate::state::load_document(path)?);
    state.after_open(path);
    Ok(())
}

/// How an instance node refers to a prefab file: relative to the map, res:// inside the project, or absolute.
pub fn prefab_reference(prefab: &std::path::Path, map_path: Option<&std::path::Path>, project_root: Option<&std::path::Path>) -> String {
    let prefab = &crate::state::absolute(prefab);
    if let Some(dir) = map_path.and_then(|m| m.parent())
        && let Ok(rel) = prefab.strip_prefix(dir)
    {
        return rel.to_string_lossy().replace('\\', "/");
    }

    if let Some(root) = project_root
        && let Some(res) = td_formats::game::to_res_path(root, prefab)
    {
        return res;
    }

    prefab.to_string_lossy().replace('\\', "/")
}

fn create_prefab(state: &mut EditorState) {
    let roots = ops::selection_roots(&state.doc.map, &state.doc.selection);
    if roots.is_empty() {
        state.fail_status(msg!("Select objects to turn into a prefab"));
        return;
    }

    if ops::holds_pinned(&state.doc.map, &roots) {
        state.fail_status(msg!("Terrain3D cannot go in a prefab"));
        return;
    }

    let Some(map_path) = state.doc.path.clone() else {
        state.fail_status(msg!("Save the map first, prefab paths are stored relative to it"));
        return;
    };
    let Some(path) = file_dialog(state, |d| d.add_filter(tr("TrenchDot map"), &["tdm"]).set_file_name("prefab.tdm").save_file()) else {
        return;
    };

    let bounds = state.doc.map.bounds_of(roots.iter().copied());
    let mut pivot = state.snap(bounds.center());
    pivot.y = bounds.min.y;
    let mut prefab = td_doc::Map::new();
    prefab.properties.insert("classname".into(), "worldspawn".into());
    let layer = prefab.default_layer();
    let text = format::nodes_to_string(&state.doc.map, &roots);
    let Ok(ids) = format::paste_nodes(&mut prefab, layer, &text) else { return };
    let mut sel = td_doc::Selection::default();
    sel.nodes.extend(ids);
    ops::translate_selection(&mut prefab, &sel, -pivot, ops::EditOptions { uv_lock: true, grid: 0.0 });
    if let Err(e) = format::save(&prefab, &path) {
        state.fail_status(msg!("Could not save prefab: {e}", e));
        return;
    }

    let reference = prefab_reference(&path, Some(&map_path), state.game.project_root.as_deref());
    let parent = state.insert_parent();
    let layer = state.valid_layer();
    state.doc.edit("Create Prefab", |m, s| {
        ops::delete_selection(m, s);
        // The selection can hold the open group or the current layer itself.
        let parent = [parent, layer].into_iter().find(|p| m.contains(*p)).unwrap_or_else(|| m.default_layer());
        let id = m.insert(
            parent,
            td_doc::NodeKind::Instance(td_doc::map::Instance { path: reference.clone(), origin: pivot, angles: DVec3::ZERO, fixup: String::new() }),
        );
        s.select_node(id);
    });
    state.set_status(msg!("Prefab saved to {path}", path = path.display()));
}

const BRUSH_ENTITY_BOX: f64 = 64.0;

fn support(b: &Aabb, dir: DVec3) -> f64 {
    (0..3).map(|i| (b.min[i] * dir[i]).max(b.max[i] * dir[i])).sum()
}

pub fn place_entities(state: &mut EditorState, classnames: &[String], at: Option<DVec3>, normal: Option<DVec3>, row: DVec3) {
    enum Placed {
        Point { origin: DVec3, angles: DVec3 },
        Brush(td_geom::Brush),
    }

    let start = at.or(state.cursor_world).unwrap_or(DVec3::ZERO);
    let gap = state.grid.max(8.0);
    let items: Vec<(&String, Option<&td_formats::EntityDef>, Aabb)> = classnames
        .iter()
        .map(|c| {
            let def = state.game.entity(c);
            let bounds = match def {
                Some(d) if d.kind == td_formats::EntityKind::Solid => Aabb::from_center_size(DVec3::ZERO, DVec3::splat(BRUSH_ENTITY_BOX)),
                Some(d) => d.bounds(),
                None => Aabb::new(DVec3::splat(-8.0), DVec3::splat(8.0)),
            };
            (c, def, bounds)
        })
        .collect();
    let total: f64 = items.iter().map(|(_, _, b)| b.size().dot(row).abs()).sum::<f64>() + gap * items.len().saturating_sub(1) as f64;
    let mut offset = -total / 2.0;
    let mut placed = Vec::new();
    for (classname, def, bounds) in &items {
        let width = bounds.size().dot(row).abs();
        let slot = start + row * (offset + width / 2.0 - bounds.center().dot(row));
        offset += width + gap;
        let item = if crate::scene::is_decal(*def) {
            // Decals project along their local -Y, so local +Y is turned to face out of the surface.
            let q = td_core::DQuat::from_rotation_arc(DVec3::Y, normal.unwrap_or(DVec3::Y).normalize());
            let (y, x, z) = q.to_euler(td_core::EulerRot::YXZ);
            Placed::Point { origin: slot, angles: DVec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees()).map(|a| (a * 1e4).round() / 1e4) }
        } else {
            let rested = slot + normal.map(|n| n * support(bounds, -n)).unwrap_or_default();
            match def {
                Some(d) if d.kind == td_formats::EntityKind::Solid => {
                    let min = state.snap(rested + bounds.min);
                    let Ok(brush) = td_geom::Brush::from_aabb(&Aabb::new(min, min + bounds.size()), &state.current_material) else { continue };
                    Placed::Brush(brush)
                }
                _ => Placed::Point { origin: state.snap(rested), angles: DVec3::ZERO },
            }
        };
        placed.push((classname.to_string(), item));
    }

    if placed.is_empty() {
        return;
    }

    let parent = state.insert_parent();
    let label = Action::PlaceEntities { classnames: classnames.to_vec(), at, normal, row }.label();
    state.doc.edit(&label, |m, s| {
        s.clear();
        for (classname, item) in placed {
            let mut e = td_doc::Entity::new(classname);
            let brush = match item {
                Placed::Point { origin, angles } => {
                    e.origin = origin;
                    e.angles = angles;
                    None
                }
                Placed::Brush(b) => Some(b),
            };
            let id = m.insert(parent, td_doc::NodeKind::Entity(e));
            if let Some(b) = brush {
                m.insert(id, td_doc::NodeKind::Brush(b));
            }

            s.select_node(id);
        }
    });
}

/// Where an entity or model dropped into a view lands, with the normal of the surface it rests on: the first solid
/// surface under the pointer, past trigger volumes and entities. A 2D view shows no depth, so with `through` (Alt held)
/// the drop passes the solid in front, a roof or the near wall, and lands in the space behind it: on its floor in the
/// Top view, halfway across it in the Front and Side views.
pub fn drop_target(state: &EditorState, ray: &td_core::Ray, kind: crate::camera::ViewKind, through: bool) -> Option<(DVec3, Option<DVec3>)> {
    let hits = crate::picking::pick_all(state, ray);
    let first = hits.first()?;
    let map = &state.doc.map;
    let volume = |id| map.owning_entity(id).and_then(|e| map.entity(e)).is_some_and(|e| crate::scene::is_volume(&state.game, e));
    let solid = |h: &&crate::picking::Hit| match map.get(h.node).map(|n| &n.kind) {
        Some(td_doc::NodeKind::Brush(b)) => !volume(h.node) && !b.faces.iter().all(|f| state.game.is_tool_texture(&f.data.material)),
        Some(td_doc::NodeKind::Mesh(_)) => !volume(h.node),
        Some(td_doc::NodeKind::Terrain(_)) => true,
        _ => false,
    };
    let Some(front) = hits.iter().find(solid) else { return Some((first.point, Some(first.normal))) };
    if through && kind.is_2d() {
        let b = map.bounds(front.node);
        let exit = ((b.min - ray.origin) / ray.dir).max((b.max - ray.origin) / ray.dir).min_element();
        if let Some(back) = hits.iter().filter(solid).find(|h| h.distance > exit + 1.0 && h.normal.dot(ray.dir) < 0.0) {
            return Some(if kind == crate::camera::ViewKind::Top { (back.point, Some(back.normal)) } else { (ray.at((exit + back.distance) / 2.0), None) });
        }
    }

    Some((front.point, Some(front.normal)))
}

/// Shows an imported map in place of a document without unsaved changes, else in a new tab.
fn open_imported(state: &mut EditorState, doc: Document) {
    if state.doc.is_modified() {
        state.open_tab(doc);
    } else {
        state.reset_document(doc);
    }
}

/// Opens a Quake `.map` as a new, unsaved TrenchDot document, in a tab when the current map has unsaved changes.
pub fn import_quake_map(state: &mut EditorState, path: &std::path::Path) -> Result<td_formats::quake_map::ImportReport, String> {
    let text = td_formats::vmf::read_text(path).map_err(|e| e.to_string())?;
    let options = td_formats::vmf::ImportOptions { tools: state.game.tool_textures.clone(), ..Default::default() };
    let (map, report) = td_formats::quake_map::import_with(&text, &options).map_err(|e| e.to_string())?;
    let mut doc = Document::from_map(map, None);
    doc.revision += 1;
    open_imported(state, doc);
    let mut status = msg!("Imported {path}", path = path.display());
    if report.skipped_patches > 0 {
        status = status.then("", msg!(", {n} Quake 3 patches left out", n = report.skipped_patches));
    }

    state.set_status(status);
    Ok(report)
}

/// Opens a Hammer `.vmf` with its instances inlined and Valve tool materials renamed to the project's. Like a `.map`
/// import it replaces a document without unsaved changes and opens a new tab otherwise. Instance maps are read from
/// where `may_read` allows.
pub fn import_vmf(
    state: &mut EditorState,
    path: &std::path::Path,
    may_read: Box<dyn Fn(&std::path::Path) -> bool>,
) -> Result<td_formats::vmf::ImportReport, String> {
    let options = td_formats::vmf::ImportOptions { tools: state.game.tool_textures.clone(), may_read, ..Default::default() };
    let (map, report) = td_formats::vmf::import_file(path, &options).map_err(|e| e.to_string())?;
    let mut doc = Document::from_map(map, None);
    doc.revision += 1;
    open_imported(state, doc);
    let mut status = msg!("Imported {path}", path = path.display());
    if report.instances > 0 {
        status = status.then("", msg!(", {n} instances inlined", n = report.instances));
    }

    if let Some(first) = report.missing_instances.first() {
        status = status.then("", msg!(", {n} instances not found (first: {first})", n = report.missing_instances.len(), first));
    }

    state.set_status(status);
    Ok(report)
}

/// A model or texture name as a file name of lowercase letters, digits, `_` and `-`, see [`td_formats::game::safe_file_name`].
fn sanitize(name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c.to_ascii_lowercase() } else { '_' }).collect();
    td_formats::game::safe_file_name(&plain)
}

/// Folder under `models/` in the texture folder that a placed model's textures go to: its name in the Models panel,
/// like nature/oak for nature/oak.bbmodel and nature/trees/oak for nature/trees/oak.glb, or the file name for a model
/// from elsewhere. [`write_model_textures`] numbers it when another model's textures are there already.
fn model_texture_folder(state: &EditorState, path: &std::path::Path) -> String {
    let stem = || path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into());
    let name = state.model_library.entries.iter().find(|e| e.path == path).map(|e| e.name.clone()).unwrap_or_else(stem);
    name.split('/').filter(|part| !part.is_empty()).map(sanitize).collect::<Vec<_>>().join("/")
}

/// The file a prop entity can reference: the model itself when it is inside the Godot project, else a copy under
/// res://models made after asking. `None` with a status when there is no project or the user declines.
fn prop_model_in_project(state: &mut EditorState, path: &std::path::Path) -> Option<std::path::PathBuf> {
    let Some(root) = state.game.project_root.clone() else {
        state.fail_status(msg!("Open a Godot project first, a model prop has to reference a file Godot can load"));
        return None;
    };
    if td_formats::game::to_res_path(&root, path).is_some() {
        return Some(path.to_path_buf());
    }

    let copy = rfd::MessageDialog::new()
        .set_title(tr("Copy model into the project?"))
        .set_description(trf!("{path} is outside the Godot project, so Godot cannot load it. Copy it into res://models?", path = path.display()))
        .set_buttons(rfd::MessageButtons::YesNo)
        .show();
    if copy != rfd::MessageDialogResult::Yes {
        state.fail_status(msg!("Model not imported, a model prop has to be inside the Godot project"));
        return None;
    }

    match copy_into_project(&root, path) {
        Ok(target) => {
            let game = state.game.clone();
            state.model_library.rescan(&game);
            Some(target)
        }
        Err(e) => {
            state.fail_status(msg!("Could not copy the model into the project: {e}", e));
            None
        }
    }
}

/// Copies a file into `<root>/models`, never overwriting an existing one.
fn copy_into_project(root: &std::path::Path, path: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let dir = root.join("models");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into());
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut target = dir.join(format!("{stem}{ext}"));
    let mut n = 1;
    while target.exists() {
        target = dir.join(format!("{stem}_{n}{ext}"));
        n += 1;
    }

    std::fs::copy(path, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

/// Imports a model file and returns the number of objects made and a status line. Blockbench textures are written into
/// the project texture folder so faces can use them. Other formats become an editable mesh like a model dragged in from
/// the Models panel, or a prop entity for `Prop`, which needs the file inside the Godot project.
pub fn import_model(state: &mut EditorState, path: &std::path::Path, mode: ModelImport, at: DVec3) -> Result<(usize, Msg), String> {
    let parent = state.insert_parent();
    let is_bb = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bbmodel"));
    if mode == ModelImport::Brushes && !is_bb {
        return Err("only Blockbench .bbmodel files import as brushes, import it as a mesh instead".into());
    }

    if mode == ModelImport::Mesh && !is_bb {
        return place_model_mesh(state, path, at).map(|status| (1, status));
    }

    if mode == ModelImport::Prop {
        let reference = state
            .game
            .project_root
            .as_deref()
            .and_then(|root| td_formats::game::to_res_path(root, path))
            .ok_or_else(|| format!("{} is outside the Godot project, Godot can only load a prop's model from inside it", path.display()))?;
        let class = state.prefs.scatter.prop_class.clone();
        state.doc.edit("Place Model", |m, s| {
            let mut e = td_doc::Entity::new(class);
            e.properties.insert("model".into(), reference.clone());
            e.origin = at;
            let id = m.insert(parent, td_doc::NodeKind::Entity(e));
            s.clear();
            s.select_node(id);
        });
        return Ok((1, msg!("Imported {path} as a model prop", path = path.display())));
    }

    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let model = td_formats::bbmodel::parse(&text).map_err(|e| e.to_string())?;
    let preview = state.models.get(path, state.game.units_per_meter);
    let stem = sanitize(&path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into()));
    let mut files = Vec::new();
    let mut indices = Vec::new();
    let mut sizes = Vec::new();
    let mut not_images = Vec::new();
    for (i, tex) in model.textures.iter().enumerate() {
        let beside = || crate::models::beside_model(path, &tex.path, &|p| state.may_read(p)).and_then(|p| std::fs::read(p).ok());
        let bytes = if tex.png.is_empty() { beside() } else { Some(tex.png.clone()) };
        // Only decoded pixels are written, so a file that is not an image never lands in the project.
        let image = bytes.as_deref().and_then(|b| image::load_from_memory(b).ok());
        sizes.push(image.as_ref().map_or(DVec2::splat(16.0), |img| DVec2::new(img.width() as f64, img.height() as f64)));
        let Some(image) = image else {
            if bytes.is_some() {
                not_images.push(tex.name.clone());
            }

            continue;
        };

        // The preview lists the Blockbench textures in file order.
        let key = preview.as_ref().and_then(|p| p.textures.get(i)).map(|(k, ..)| k.as_str());
        files.push((format!("{}_{i}", sanitize(&tex.name)), encode_png(&image.to_rgba8())?, key));
        indices.push(i);
    }

    let (materials, untextured) = match write_model_textures(state, path, preview.as_deref(), &files) {
        Ok(names) => (indices.into_iter().zip(names).collect(), None),
        Err(e) => (std::collections::HashMap::new(), (!files.is_empty()).then_some(e)),
    };
    if !materials.is_empty() {
        let game = state.game.clone();
        state.materials.rescan(&game);
    }

    let scale = state.game.units_per_meter / crate::models::BB_UNITS_PER_METER;
    let material = |t: Option<usize>| t.and_then(|i| materials.get(&i).cloned()).unwrap_or_else(|| "dev/grey".to_string());
    let count = match mode {
        ModelImport::Mesh => {
            let mut mesh = model.to_mesh(scale, at, material);
            mesh.weld(1e-4);
            state.doc.edit("Import Model", |m, s| {
                let id = m.insert(parent, td_doc::NodeKind::Mesh(mesh));
                s.clear();
                s.select_node(id);
            });
            1
        }
        ModelImport::Brushes => {
            let skip = state.game.tool_textures.skip.clone();
            let brushes = model.to_brushes(scale, at, material, |t| t.and_then(|i| sizes.get(i).copied()).unwrap_or(DVec2::splat(16.0)), &skip);
            let n = brushes.len();
            state.doc.edit("Import Model", |m, s| {
                s.clear();
                let group = m.insert(parent, td_doc::NodeKind::Group(td_doc::Group::new(stem.clone())));
                for b in brushes {
                    m.insert(group, td_doc::NodeKind::Brush(b));
                }

                s.select_node(group);
            });
            n
        }
        ModelImport::Prop => unreachable!(),
    };
    let mut status = msg!("Imported {path} ({count} object(s))", path = path.display(), count);
    if let Some(e) = untextured {
        status = status.then("", Msg::from(format!(". {e}")));
    }

    if !not_images.is_empty() {
        status = status.then("", msg!(". Left out textures that are not images: {names}", names = not_images.join(", ")));
    }

    Ok((count, status))
}

/// A mesh past either of these is heavy enough that vertex editing gets sluggish, so entering edit
/// mode or placing it warns the user, without ever blocking the action.
pub const HEAVY_VERTS: usize = 20_000;
pub const HEAVY_TRIS: usize = 40_000;

/// Total vertices and triangles across the meshes that mesh edit mode would act on.
fn edit_mesh_weight(state: &EditorState) -> (usize, usize) {
    let mut verts = 0;
    let mut tris = 0;
    for id in state.doc.selection.meshes(&state.doc.map) {
        if let Some(mesh) = state.doc.map.mesh(id) {
            verts += mesh.vertices.len();
            tris += mesh.faces.iter().map(|f| f.indices.len().saturating_sub(2)).sum::<usize>();
        }
    }

    (verts, tris)
}

/// Writes a placed model's textures into `models/<folder>` in the project's texture folder, see
/// [`model_texture_folder`], and returns the face material name of each. `textures` are file names without extension,
/// PNG data and the texture's key in the `model` preview, which gets a Godot material in the project's material folder
/// where the plain image does not draw like the model, see [`crate::models::Model::material_tres`]. Nothing already
/// there is overwritten: a folder holding other images under the same names is left for the next free number, and a
/// material file is kept, it may have been tuned in Godot. Images count as the same by their pixels, so a texture that
/// was only saved again is reused, while one painted over is forked into a new folder. The error says why the model
/// stays untextured.
fn write_model_textures(
    state: &EditorState,
    path: &std::path::Path,
    model: Option<&crate::models::Model>,
    textures: &[(String, Vec<u8>, Option<&str>)],
) -> Result<Vec<String>, String> {
    if textures.is_empty() {
        return Ok(Vec::new());
    }

    let target = crate::texture_convert::target(state).map_err(|_| "Open a Godot project to keep its textures".to_string())?;
    let preview =
        |key: Option<&str>| model.zip(key).and_then(|(m, key)| m.textures.iter().find(|(k, ..)| k == key).map(|(k, img, nearest)| (m, k, img, *nearest)));
    let emission_file = |stem: &str| format!("{stem}{}.png", crate::materials::EMISSION_SUFFIX);
    let mut images: Vec<(String, Vec<u8>)> = Vec::new();
    for (stem, png, key) in textures {
        images.push((format!("{stem}.png"), png.clone()));
        if let Some((m, k, img, _)) = preview(*key)
            && let Some(map) = m.emission_map(k, img)
        {
            images.push((emission_file(stem), encode_png(map)?));
        }
    }

    let base = model_texture_folder(state, path);
    let mut folder = base.clone();
    for n in 2.. {
        let dir = target.texture_dir.join("models").join(&folder);
        if images.iter().all(|(file, png)| std::fs::read(dir.join(file)).ok().is_none_or(|old| same_pixels(&old, png))) {
            break;
        }

        folder = format!("{base}_{n}");
    }

    let failed = |e: String| format!("Its textures could not be written, so it is untextured: {e}");
    let dir = target.texture_dir.join("models").join(&folder);
    for (file, _) in &images {
        state.may_write(&dir.join(file)).map_err(failed)?;
    }

    std::fs::create_dir_all(&dir).map_err(|e| failed(format!("{}: {e}", dir.display())))?;
    for (file, png) in &images {
        write_new(&dir.join(file), png).map_err(failed)?;
    }

    // Only a .tres is text. Without a file TrenchDot builds the material from its default one.
    let tres = target.material_ext.eq_ignore_ascii_case("tres");
    let res = |file: String| td_formats::game::to_res_path(&target.project_root, &dir.join(file));
    let mut names = Vec::new();
    for (stem, _, key) in textures {
        let name = format!("models/{folder}/{stem}");
        let material = target.material_dir.join(format!("{name}.{}", target.material_ext));
        if tres
            && !material.exists()
            && let Some((m, k, img, nearest)) = preview(*key)
            && let Some(text) = res(format!("{stem}.png")).and_then(|albedo| {
                let emission = m.emission_map(k, img).and_then(|_| res(emission_file(stem)));
                m.material_tres(k, img, nearest, &albedo, emission.as_deref())
            })
        {
            state.may_write(&material).map_err(failed)?;
            material.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| failed(format!("{}: {e}", material.display())))?;
            write_new(&material, text.as_bytes()).map_err(failed)?;
        }

        names.push(name);
    }

    Ok(names)
}

/// Whether two image files hold the same pixels. PNG encoders differ in their bytes, an image crate update or a tool
/// saving the file again must not make a placed model's textures look new.
fn same_pixels(a: &[u8], b: &[u8]) -> bool {
    a == b
        || match (image::load_from_memory(a), image::load_from_memory(b)) {
            (Ok(a), Ok(b)) => a.width() == b.width() && a.height() == b.height() && a.to_rgba8().as_raw() == b.to_rgba8().as_raw(),
            _ => false,
        }
}

fn encode_png(image: &image::RgbaImage) -> Result<Vec<u8>, String> {
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(png.into_inner())
}

/// Writes a file that is not there yet, see [`td_formats::write_new`]. One that is there already stays as it is.
fn write_new(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    match td_formats::write_new(path, &mut &bytes[..]) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => Err(format!("{}: {e}", path.display())),
        _ => Ok(()),
    }
}

/// Places a model from the Models panel into the scene as one editable mesh at `at`. The model's textures are written
/// into the project, see [`write_model_textures`], and registered as materials so the mesh keeps its look. Without
/// them it is placed untextured and the status says why. Large results are warned about but never blocked.
pub fn place_model_mesh(state: &mut EditorState, path: &std::path::Path, at: DVec3) -> Result<Msg, String> {
    let upm = state.game.units_per_meter;
    let model = state.models.get(path, upm).ok_or_else(|| "could not load model".to_string())?;
    let mut files = Vec::new();
    for (i, (key, img, _)) in model.textures.iter().enumerate() {
        files.push((format!("tex{i}"), encode_png(img)?, Some(key.as_str())));
    }

    let (key_to_material, untextured): (std::collections::HashMap<&str, String>, _) = match write_model_textures(state, path, Some(&*model), &files) {
        Ok(names) => (model.textures.iter().map(|(key, ..)| key.as_str()).zip(names).collect(), None),
        Err(e) => (Default::default(), (!files.is_empty()).then_some(e)),
    };
    if !key_to_material.is_empty() {
        let game = state.game.clone();
        state.materials.rescan(&game);
    }

    let material_of = |key: &str| key_to_material.get(key).cloned().unwrap_or_else(|| "dev/grey".to_string());
    let mi = state.prefs.model_import;
    let scale = crate::models::placement_scale(&model.bounds, upm, mi.autofit, mi.scale as f64);
    let mut mesh = crate::models::model_to_mesh(&model, at, scale, material_of);
    mesh.weld(1e-4);
    let verts = mesh.vertices.len();
    let tris: usize = mesh.faces.iter().map(|f| f.indices.len().saturating_sub(2)).sum();
    let parent = state.insert_parent();
    state.doc.edit("Place Model", |m, s| {
        let id = m.insert(parent, td_doc::NodeKind::Mesh(mesh));
        s.clear();
        s.select_node(id);
    });
    let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into());
    let scaled = if (scale - 1.0).abs() > 1e-3 { msg!(", scaled {scale}x to fit", scale = format!("{scale:.3}")) } else { Msg::from("") };
    let untextured = untextured.map(|e| Msg::from(format!(". {e}"))).unwrap_or_else(|| Msg::from(""));
    // Warn but do not hinder: heavy meshes stay placeable, the user just gets a heads up.
    if verts > HEAVY_VERTS || tris > HEAVY_TRIS {
        Ok(msg!("Placed {name} as an editable mesh, {verts} vertices, {tris} triangles", name, verts, tris)
            .then("", scaled)
            .then("", untextured)
            .then("", msg!(". Editing may be slow.")))
    } else {
        Ok(msg!("Placed {name} as an editable mesh ({verts} vertices, {tris} triangles)", name, verts, tris).then("", scaled).then("", untextured))
    }
}

/// Lays a decal sheet on a surface: a quad facing along `normal`, textured with `material` and blended
/// over the surface so the texture's alpha shows through. `size` is width and height in map units, one
/// metre square by default, and it can be moved, rotated and scaled with the ordinary tools.
fn create_decal(state: &mut EditorState, material: &str, at: DVec3, normal: DVec3, size: Option<[f64; 2]>) {
    let n = normal.normalize_or(DVec3::Y);
    // Any two axes in the surface plane; avoid a degenerate cross when the normal is near vertical.
    let up = if n.y.abs() > 0.9 { DVec3::Z } else { DVec3::Y };
    let metre = state.game.units_per_meter.max(1.0);
    let [w, h] = size.filter(|s| s[0] > 0.0 && s[1] > 0.0).unwrap_or([metre, metre]);
    let u = up.cross(n).normalize_or(DVec3::X) * w * 0.5;
    let v = n.cross(u).normalize_or(DVec3::Y) * h * 0.5;
    let center = at + n * 0.1; // lift just off the surface so it draws cleanly over it
    let corners = [center - u - v, center + u - v, center + u + v, center - u + v];
    let mut mesh = td_geom::Mesh { vertices: corners.to_vec(), decal: true, ..Default::default() };
    let mut face = td_geom::MeshFace::new(vec![0, 1, 2, 3], td_geom::FaceData::new(material, td_geom::FaceUv::default()));
    face.uvs = vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    mesh.faces.push(face);
    let parent = state.insert_parent();
    state.doc.edit("Create Decal", |m, s| {
        let id = m.insert(parent, td_doc::NodeKind::Mesh(mesh));
        s.clear();
        s.select_node(id);
    });
    state.set_status(msg!("Placed a decal with {material}", material));
}

/// `<texture>.hotspots.json` next to a material's albedo image.
pub fn hotspot_path(state: &EditorState, material: &str) -> Option<std::path::PathBuf> {
    state.materials.find(material).and_then(|e| e.path.clone()).map(|tex| tex.with_extension("hotspots.json"))
}

pub fn write_hotspots(state: &EditorState, material: &str, rects: &[[f64; 4]]) -> Result<std::path::PathBuf, String> {
    let path = hotspot_path(state, material).ok_or_else(|| format!("{material} has no texture file to store hotspots next to"))?;
    state.may_write(&path)?;
    let text = serde_json::to_string_pretty(&serde_json::json!({ "rects": rects })).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Hotspot rectangles of a material from `<texture>.hotspots.json` (`{"rects": [[x, y, w, h], ...]}` in pixels).
pub fn hotspot_rects(state: &EditorState, material: &str) -> Vec<[f64; 4]> {
    let Some(file) = hotspot_path(state, material).filter(|f| state.may_read(f)) else { return Vec::new() };
    let Ok(text) = std::fs::read_to_string(file) else { return Vec::new() };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    value["rects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let a = r.as_array()?;
            (a.len() >= 4).then(|| [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(1.0), a[3].as_f64().unwrap_or(1.0)])
        })
        .collect()
}

/// Hotspot rectangles in the units face UVs are measured in, which differ from pixels when the material sets
/// `metadata/texture_size`.
pub fn hotspot_rects_uv(state: &EditorState, material: &str) -> Vec<[f64; 4]> {
    let rects = hotspot_rects(state, material);
    let (Some(world), Some(px)) = (state.materials.world_size(material), state.materials.pixel_size(material)) else { return rects };
    let (sx, sy) = (world[0] / px[0].max(1) as f64, world[1] / px[1].max(1) as f64);
    rects.into_iter().map(|[x, y, w, h]| [x * sx, y * sy, w * sx, h * sy]).collect()
}

/// Fits selected brush faces (or every face of selected brushes) to the best matching hotspot rectangle.
fn hotspot_texture(state: &mut EditorState) -> usize {
    let targets: Vec<(NodeId, usize)> = if state.doc.selection.has_faces() {
        state.doc.selection.faces.iter().copied().collect()
    } else {
        state
            .doc
            .selection
            .geometry(&state.doc.map)
            .into_iter()
            .flat_map(|id| {
                let map = &state.doc.map;
                let n = map.brush(id).map(|b| b.faces.len()).or_else(|| map.mesh(id).map(|m| m.faces.len())).unwrap_or(0);
                (0..n).map(move |f| (id, f))
            })
            .collect()
    };
    let mut plans = Vec::new();
    for (id, f) in targets {
        let Some(info) = crate::texture_ops::face_info(&state.doc.map, id, f) else { continue };
        let rects = hotspot_rects_uv(state, &info.material);
        if rects.is_empty() {
            continue;
        }

        let pts = info.points.clone();
        let normal = info.plane.normal;
        let best = rects
            .iter()
            .map(|r| {
                let mut uv = info.uv.clone();
                let aspect = uv.fit_to_rect(&pts, normal, *r, true);
                // Prefer rectangles whose texel density is closest to one texel per unit.
                let density = (uv.scale.x.abs().ln()).abs() + (uv.scale.y.abs().ln()).abs();
                (aspect * 4.0 + density * 0.25, uv)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, uv)) = best {
            plans.push((id, f, uv));
        }
    }

    let n = plans.len();
    if n > 0 {
        state.doc.edit("Hotspot Texture", |m, _| {
            for (id, f, uv) in plans {
                if let Some(b) = m.brush_mut(id) {
                    b.faces[f].data.uv = uv;
                } else if let Some(face) = m.mesh_mut(id).and_then(|mesh| mesh.faces.get_mut(f)) {
                    face.data.uv = uv;
                    face.uvs.clear();
                }
            }
        });
    }

    n
}

/// Selected faces, or the upward facing quad of each selected brush.
fn displacement_candidates(state: &EditorState) -> Vec<(NodeId, usize)> {
    if state.doc.selection.has_faces() {
        return state.doc.selection.faces.iter().copied().filter(|(id, _)| state.doc.map.brush(*id).is_some()).collect();
    }

    state
        .doc
        .selection
        .brushes(&state.doc.map)
        .into_iter()
        .filter_map(|id| {
            let b = state.doc.map.brush(id)?;
            let top = b.faces.iter().enumerate().filter(|(_, f)| f.indices.len() == 4).max_by(|a, b| a.1.plane.normal.y.total_cmp(&b.1.plane.normal.y))?;
            Some((id, top.0))
        })
        .collect()
}

fn launch_godot(state: &mut EditorState, editor: bool) {
    let Some(root) = state.game.project_root.clone() else {
        state.fail_status(msg!("Open a Godot project first"));
        return;
    };
    state.godot.refresh(&state.prefs.godot_path, Some(&root));
    let Some(exe) = state.godot.exe.clone() else {
        state.fail_status(Msg::key(GODOT_NOT_FOUND));
        return;
    };
    let mut cmd = std::process::Command::new(&exe);
    cmd.arg("--path").arg(&root).stdin(std::process::Stdio::null());
    if editor {
        cmd.arg("--editor");
    }

    if state.stdio_mcp {
        cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    }

    match cmd.spawn() {
        Ok(_) => state.set_status(msg!("Launched {exe}", exe = exe.display())),
        Err(e) => state.fail_status(msg!("Could not launch Godot: {e}", e)),
    }
}

/// Runs the game. The Godot editor with the project open saves its scenes first, so the game has what it built.
fn run_project(state: &mut EditorState) {
    match &state.link {
        Some(link) if state.godot_has_project() => {
            let (tx, rx) = std::sync::mpsc::channel();
            link.request(crate::live_link::Request::Play {
                done: Box::new(move |reply| {
                    let _ = tx.send(reply);
                }),
            });
            state.play_reply = Some(rx);
            state.set_status(msg!("Asking Godot to save its scenes and run the project"));
        }
        _ => {
            launch_godot(state, false);
            if state.link_state.outdated {
                unsaved_in_godot(state);
            }
        }
    }
}

/// Picks up Godot's answer to Run Project. An addon without the play event leaves the game to a Godot of its own.
pub fn poll_play(state: &mut EditorState) {
    let Some(reply) = state.play_reply.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
    state.play_reply = None;
    match reply {
        Ok(r) if r["ok"].as_bool() == Some(true) => match r["stale"].as_array().map(|a| a.iter().filter_map(|s| s.as_str()).collect::<Vec<_>>()) {
            Some(scenes) if !scenes.is_empty() => state.set_status(msg_n!(
                scenes.len(),
                "Godot runs the main scene. {scenes} was built with other entity definitions than the map settings, build again",
                "Godot runs the main scene. {scenes} were built with other entity definitions than the map settings, build again",
                scenes = crate::live_link::name_list(&scenes)
            )),
            _ => state.set_status(msg!("Godot saved its open scenes and runs the main scene")),
        },
        Ok(r) if r["error"] == "unknown event" => {
            launch_godot(state, false);
            unsaved_in_godot(state);
        }
        Ok(r) => state.fail_status(msg!("Godot could not run the project: {reason}", reason = r["error"].as_str().unwrap_or("unexpected reply"))),
        Err(_) => launch_godot(state, false),
    }
}

pub const UNSAVED_IN_GODOT: &str = en!("The game runs the scene saved in Godot, which may lack your latest map changes. Save it there first");

fn unsaved_in_godot(state: &mut EditorState) {
    if !state.status_failed() {
        state.extend_status(". ", Msg::key(UNSAVED_IN_GODOT));
    }
}

pub const GODOT_NOT_FOUND: &str = en!("Godot was not found, set the Godot executable in Preferences or the GODOT environment variable");
pub const GODOT_NOT_FOUND_AT_START: &str = en!(
    "Godot was not found, set the Godot executable in Preferences or the GODOT environment variable. Run Project and Open in Godot stay disabled until then"
);
pub const LIVE_LINK_OFF: &str = en!("Live mode needs the Godot live link, turn it on in Preferences first");

fn toggle_walkable(state: &mut EditorState) {
    if state.walkable.on {
        state.walkable.set_on(false);
        state.set_status(msg!("Walkable area hidden"));
        return;
    }

    let offline = || format!("Godot is not running with the TrenchDot addon on port {}, open the project in the Godot editor", state.prefs.live_link_port);
    match crate::walkable::unavailable(state).or_else(|| (!state.link_state.connected).then(offline)) {
        Some(why) => state.fail_status(Msg::filled("Cannot show the walkable area: {why}", &[("why", &why, tr(&why))])),
        None => {
            state.walkable.set_on(true);
            state.set_status(msg!("Baking the walkable area in Godot"));
        }
    }
}

fn build_in_godot(state: &mut EditorState) {
    let Some(path) = state.doc.path.clone() else {
        state.fail_status(msg!("Save the map into the Godot project first, Godot builds maps from their file path"));
        return;
    };
    match &state.link {
        Some(link) if state.godot_has_project() => {
            link.request(crate::live_link::Request::Build { path: crate::live_link::godot_path(&path), map: state.doc.map.clone(), live: state.live_active() });
            state.set_status(msg!("Building in Godot…"));
        }
        _ => state.fail_status(msg!("Godot is not open with this project, open it with the Godot button in the toolbar")),
    }
}

fn selected_instances(state: &EditorState) -> Vec<(NodeId, td_doc::map::Instance)> {
    state
        .doc
        .selection
        .nodes
        .iter()
        .filter_map(|id| match state.doc.map.get(*id).map(|n| &n.kind) {
            Some(td_doc::NodeKind::Instance(i)) => Some((*id, i.clone())),
            _ => None,
        })
        .collect()
}

fn explode_instances(state: &mut EditorState) {
    let instances = selected_instances(state);
    if instances.is_empty() {
        state.fail_status(msg!("Select prefab instances to explode"));
        return;
    }

    let mut contents = Vec::new();
    for (id, inst) in &instances {
        let Some(path) = crate::prefabs::resolve(&inst.path, state.doc.path.as_deref(), state.game.project_root.as_deref()) else { continue };
        let Some(prefab) = state.prefabs.get(&path).map.clone() else {
            state.fail_status(msg!("Cannot load prefab {path}", path = path.display()));
            return;
        };
        let exported = prefab.layers.iter().filter_map(|l| prefab.get(*l)).filter(|n| !matches!(&n.kind, td_doc::NodeKind::Layer(l) if l.omit_from_export));
        let roots: Vec<NodeId> = exported.flat_map(|n| n.children.clone()).collect();
        contents.push((*id, inst.clone(), format::nodes_to_string(&prefab, &roots)));
    }

    let game = &state.game;
    state.doc.edit("Explode Instance", |m, s| {
        s.clear();
        for (id, inst, text) in contents {
            let parent = m.get(id).and_then(|n| n.parent).unwrap_or(m.default_layer());
            let ids = place_copy(m, game, parent, &text, &inst);
            if ids.is_empty() {
                continue;
            }

            m.remove(id);
            s.nodes.extend(ids);
        }
    });
}

/// Pastes clipboard `text` under `parent` placed as `inst` would place its prefab: moved and turned by its origin and
/// angles, every entity name prefixed with its fixup so copies keep their wiring apart. Returns the new root ids.
pub fn place_copy(m: &mut td_doc::Map, game: &td_formats::GameConfig, parent: NodeId, text: &str, inst: &td_doc::map::Instance) -> Vec<NodeId> {
    let Ok(ids) = format::paste_nodes(m, parent, text) else { return Vec::new() };
    let mut sel = td_doc::Selection::default();
    sel.nodes.extend(ids.iter().copied());
    ops::transform_selection(m, &sel, &crate::prefabs::instance_transform(inst), ops::EditOptions { uv_lock: true, grid: 0.0 });
    if inst.fixup.is_empty() {
        return ids;
    }

    for new_id in sel.transformables(m) {
        if let Some(e) = m.entity_mut(new_id) {
            let declared = game.entity(&e.classname).into_iter().flat_map(|d| &d.properties);
            let declared = declared
                .filter(|p| matches!(p.ty, td_formats::game::PropertyType::TargetSource | td_formats::game::PropertyType::TargetDestination))
                .map(|p| p.name.as_str());
            let keys: std::collections::BTreeSet<&str> = td_doc::map::FIXUP_KEYS.into_iter().chain(declared).collect();
            for key in keys {
                if let Some(v) = e.properties.get_mut(key)
                    && let Some(fixed) = inst.fixup_name(v)
                {
                    *v = fixed;
                }
            }

            for o in &mut e.outputs {
                if let Some(fixed) = inst.fixup_name(&o.target) {
                    o.target = fixed;
                }
            }
        }

        if let Some(td_doc::NodeKind::Instance(nested)) = m.get_mut(new_id).map(|n| &mut n.kind) {
            nested.fixup = inst.nested_fixup(&nested.fixup);
        }
    }

    ids
}

fn first_selected_material(state: &EditorState) -> Option<String> {
    let map = &state.doc.map;
    if let Some((id, f)) = state.doc.selection.faces.iter().next() {
        return map
            .brush(*id)
            .map(|b| b.faces[*f].data.material.clone())
            .or_else(|| map.mesh(*id).and_then(|m| m.faces.get(*f)).map(|f| f.data.material.clone()));
    }

    state.doc.selection.brushes(map).first().and_then(|id| map.brush(*id)).map(|b| b.faces[0].data.material.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_has_an_english_label_and_a_title_in_the_editor_language() {
        use crate::i18n::{Lang, scope, test_catalogue};
        let _cat = test_catalogue(
            Lang::De,
            r#"{ "Rotate {axis} {degrees}°": "{axis} um {degrees}° drehen", "Save As": "Speichern unter",
                 "Place {n} Entity": { "one": "{n} Entität platzieren", "other": "{n} Entitäten platzieren" } }"#,
        );
        let rotate = Action::Rotate { axis: 2, degrees: 22.5 };
        let place = |n: usize| Action::PlaceEntities { classnames: vec!["light".to_string(); n], at: None, normal: None, row: DVec3::X };
        let _de = scope(Lang::De);
        assert_eq!(rotate.title(), "Z um 22.5° drehen");
        assert_eq!(rotate.label(), "Rotate Z 22.5°", "the keymap and undo labels stay English");
        assert_eq!(Action::SaveAs.title(), "Speichern unter");
        assert_eq!(Action::SaveAs.label(), "Save As");
        assert_eq!((place(3).title(), place(3).label()), ("3 Entitäten platzieren".to_string(), "Place 3 Entities".to_string()));
        assert_eq!(place(1).title(), "Create light", "one class has its own name, still English without a key");
        assert_eq!(Action::SetTool(ToolKind::Clip).title(), "Clip Tool", "no key, English");
        assert_eq!(crate::i18n::current(), Lang::De, "label restores the language it borrowed");
    }

    #[test]
    fn bindable_actions_have_readable_labels() {
        for action in bindable_actions() {
            let label = action.label();
            // The Debug form of a variant joins words without spaces and puts its payload in parentheses.
            let camel = label
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !["glTF", "TrenchBroom"].contains(w))
                .any(|w| w.chars().zip(w.chars().skip(1)).any(|(a, b)| a.is_lowercase() && b.is_uppercase()));
            let payload = label.chars().zip(label.chars().skip(1)).any(|(a, b)| a.is_alphanumeric() && b == '(');
            assert!(!camel && !payload, "{action:?} reads {label}");
        }
    }

    #[test]
    fn the_empty_bookmark_hint_follows_the_keymap() {
        let mut state = EditorState::new(Default::default());
        assert_eq!(shortcut_hint(&state.prefs, &Action::StoreCamera(3)).as_deref(), Some("Ctrl+Shift+3"));
        state.prefs.key_overrides.insert(Action::StoreCamera(3).binding_id(), "Alt+F7".into());
        assert_eq!(shortcut_hint(&state.prefs, &Action::StoreCamera(3)).as_deref(), Some("Alt+F7"));
    }

    #[test]
    fn each_theme_takes_its_own_key() {
        use crate::state::UiTheme;
        let mut state = EditorState::new(Default::default());
        let light = Action::SetTheme(UiTheme::Light);
        assert_eq!(shortcut_hint(&state.prefs, &light), None);
        state.prefs.key_overrides.insert(light.binding_id(), "Alt+F7".into());
        state.prefs.key_overrides.insert(Action::SetTheme(UiTheme::Dark).binding_id(), "Alt+F8".into());
        assert_eq!(light.binding_id(), "SetThemeLight");
        assert_eq!(shortcut_hint(&state.prefs, &light).as_deref(), Some("Alt+F7"));
        assert_eq!(shortcut_hint(&state.prefs, &Action::SetTheme(UiTheme::Dark)).as_deref(), Some("Alt+F8"));
        assert_eq!(shortcut_hint(&state.prefs, &Action::SetTheme(UiTheme::System)), None);
    }

    #[test]
    fn each_language_takes_its_own_key() {
        use crate::i18n::Lang;
        let mut state = EditorState::new(Default::default());
        let ids: Vec<String> = Lang::ALL.iter().map(|l| Action::SetLanguage(*l).binding_id()).collect();
        assert_eq!(
            ids,
            ["SetLanguageEn", "SetLanguageDe", "SetLanguageFr", "SetLanguageEs", "SetLanguagePt", "SetLanguageRu", "SetLanguageZhHans", "SetLanguageJa"]
        );
        let all = bindable_actions();
        for l in Lang::ALL {
            assert!(all.contains(&Action::SetLanguage(l)), "{l:?} is missing from the action list");
            assert_eq!(shortcut_hint(&state.prefs, &Action::SetLanguage(l)), None);
        }

        state.prefs.key_overrides.insert(Action::SetLanguage(Lang::Ja).binding_id(), "Alt+F7".into());
        assert_eq!(shortcut_hint(&state.prefs, &Action::SetLanguage(Lang::Ja)).as_deref(), Some("Alt+F7"));
        assert_eq!(shortcut_hint(&state.prefs, &Action::SetLanguage(Lang::De)), None);
        assert_eq!(shortcut_hint(&state.prefs, &Action::SetLanguage(Lang::ZhHans)), None);
    }

    #[test]
    fn setting_the_language_words_its_status_in_it_and_keeps_the_english_one() {
        use crate::i18n::Lang;
        let _reset = crate::i18n::scope(Lang::En);
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        for (lang, shown) in [(Lang::Ru, "Язык: Русский"), (Lang::ZhHans, "语言：简体中文"), (Lang::De, "Sprache: Deutsch"), (Lang::En, "Language: English")]
        {
            execute(&mut state, Action::SetLanguage(lang), &ctx);
            assert_eq!(state.prefs.language, lang.code());
            assert_eq!(state.prefs.lang(), lang);
            assert_eq!(crate::i18n::current(), lang);
            assert_eq!(state.status, format!("Language: {}", lang.name()));
            assert_eq!(state.status_shown(), shown);
        }
    }

    #[test]
    fn file_dialogs_start_in_the_map_folder_else_the_project() {
        let mut state = EditorState::new(Default::default());
        assert_eq!(dialog_dir(&state), None);
        let project = std::env::temp_dir().join(format!("td_dialog_dir_{}", std::process::id()));
        let maps = project.join("maps");
        std::fs::create_dir_all(&maps).unwrap();
        state.game.project_root = Some(project.clone());
        assert_eq!(dialog_dir(&state).as_deref(), Some(project.as_path()), "an unsaved map starts in the project");
        state.doc.path = Some(maps.join("level.tdm"));
        assert_eq!(dialog_dir(&state).as_deref(), Some(maps.as_path()), "a saved map starts in its own folder");
        std::fs::remove_dir_all(&project).ok();
    }

    #[test]
    fn an_offscreen_editor_opens_no_file_dialog() {
        set_native_dialogs(false);
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        for action in [Action::Save, Action::SaveAs, Action::OpenMap] {
            state.set_status(msg!("Undo {l}", l = "Move"));
            execute(&mut state, action.clone(), &ctx);
            assert!(state.status.contains("--offscreen") && state.status.contains("map_file") && state.status_failed(), "{action:?}: {}", state.status);
        }

        assert_eq!(state.doc.path, None);
        assert_eq!(file_dialog_in(Some(std::env::temp_dir()), rfd::FileDialog::pick_file), None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kept.tdm");
        state.doc.path = Some(path.clone());
        execute(&mut state, Action::Save, &ctx);
        assert!(path.is_file() && !state.status_failed(), "a map with a path still saves: {}", state.status);
    }

    #[test]
    fn open_in_godot_shows_the_editor_that_has_the_project() {
        let mut state = EditorState::new(Default::default());
        let root = std::path::PathBuf::from("/games/court");
        state.game.project_root = Some(root.clone());
        state.trust_for_session(&root);
        state.link_state = crate::live_link::LinkState {
            connected: true,
            project: Some(crate::live_link::path_key(&crate::live_link::godot_path(&root))),
            ..Default::default()
        };
        state.link = Some(crate::live_link::LiveLink::idle());
        execute(&mut state, Action::OpenGodotEditor, &egui::Context::default());
        let requests = state.link.as_ref().unwrap().take_requests();
        assert!(matches!(requests[..], [crate::live_link::Request::Focus]), "asks Godot to come forward, once");
        assert_eq!(state.status, "The Godot editor already has this project open, showing it", "no second editor is launched");
    }

    #[test]
    fn run_project_has_the_godot_editor_save_and_play() {
        let mut state = EditorState::new(Default::default());
        let root = std::env::temp_dir().join(format!("td_play_{}", std::process::id()));
        state.game.project_root = Some(root.clone());
        state.trust_for_session(&root);
        // Stands in for Godot when the editor falls back to starting the game itself, it exits right away.
        state.prefs.godot_path = std::env::current_exe().unwrap();
        state.link_state = crate::live_link::LinkState {
            connected: true,
            project: Some(crate::live_link::path_key(&crate::live_link::godot_path(&root))),
            ..Default::default()
        };
        state.link = Some(crate::live_link::LiveLink::idle());
        let ctx = egui::Context::default();
        let answer = |state: &mut EditorState, reply: serde_json::Value| {
            execute(state, Action::RunGodotProject, &ctx);
            let requests = state.link.as_ref().unwrap().take_requests();
            let [crate::live_link::Request::Play { .. }] = &requests[..] else { panic!("asks the Godot editor to play") };
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(Ok(reply)).unwrap();
            state.play_reply = Some(rx);
            poll_play(state);
        };

        answer(&mut state, serde_json::json!({ "ok": true }));
        assert_eq!(state.status, "Godot saved its open scenes and runs the main scene", "no second Godot is started");
        answer(&mut state, serde_json::json!({ "ok": true, "stale": ["res://crypt.tscn"] }));
        assert!(state.status.contains(". res://crypt.tscn was built with other entity definitions"), "{}", state.status);
        answer(&mut state, serde_json::json!({ "ok": false, "error": "the project has no main scene" }));
        assert_eq!(state.status, "Godot could not run the project: the project has no main scene");
        answer(&mut state, serde_json::json!({ "ok": false, "error": "unknown event" }));
        assert!(state.status.starts_with("Launched ") && state.status.ends_with(UNSAVED_IN_GODOT), "an older addon: {}", state.status);
        assert!(state.play_reply.is_none());
    }

    #[test]
    fn a_preset_starts_a_new_scatter_set_on_its_own_layer() {
        let mut state = EditorState::new(Default::default());
        let layers = state.doc.map.layers.len();
        execute(&mut state, Action::ScatterPreset("rocks".into()), &egui::Context::default());
        let id = state.active_scatter.expect("the new set is active");
        let set = state.doc.map.scatter(id).unwrap();
        assert_eq!(set.name, "rocks");
        assert_eq!(set.items, td_doc::scatter::preset("rocks").unwrap().1);
        assert_eq!(state.doc.map.layers.len(), layers + 1);
        execute(&mut state, Action::ScatterPreset("rocks".into()), &egui::Context::default());
        assert_eq!(state.doc.map.scatter(state.active_scatter.unwrap()).unwrap().name, "rocks 2", "a second one gets its own name");
    }

    #[test]
    fn duplicate_move_leaves_the_original_and_moves_the_copy_in_one_step() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        execute(&mut state, Action::CreateBrushFromBounds, &ctx);
        let original: Vec<NodeId> = state.doc.selection.nodes.iter().copied().collect();
        let before = state.doc.map.bounds_of(original.iter().copied());
        let undo_before = state.doc.history.undo_labels().count();
        execute(&mut state, Action::DuplicateMove(DVec3::new(0.0, 0.0, -16.0)), &ctx);
        assert_eq!(state.doc.map.bounds_of(original.iter().copied()), before);
        let copy = state.doc.map.bounds_of(state.doc.selection.nodes.iter().copied());
        assert!(!state.doc.selection.nodes.contains(&original[0]), "the copy is selected");
        assert_eq!(copy.min, before.min + DVec3::new(0.0, 0.0, -16.0));
        assert_eq!(state.doc.history.undo_labels().count(), undo_before + 1);
        execute(&mut state, Action::RepeatLast, &ctx);
        assert_eq!(state.doc.map.bounds_of(state.doc.selection.nodes.iter().copied()).min, before.min + DVec3::new(0.0, 0.0, -32.0));
    }

    #[test]
    fn repeat_last_runs_the_last_transform_again() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        execute(&mut state, Action::RepeatLast, &ctx);
        execute(&mut state, Action::CreateBrushFromBounds, &ctx);
        execute(&mut state, Action::Nudge(DVec3::new(16.0, 0.0, 0.0)), &ctx);
        execute(&mut state, Action::SelectAll, &ctx);
        execute(&mut state, Action::RepeatLast, &ctx);
        let b = state.doc.map.bounds_of(state.doc.selection.nodes.iter().copied());
        assert_eq!(b.min.x, 32.0, "nudged twice");
    }

    #[test]
    fn new_map_keeps_unsaved_work_in_its_tab() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        execute(&mut state, Action::CreateBrushFromBounds, &ctx);
        assert!(state.doc.is_modified());
        execute(&mut state, Action::NewMap, &ctx);
        assert_eq!(state.tabs.len(), 1, "the modified map stays open in a tab");
        assert!(state.tabs[0].doc.is_modified() && !state.doc.is_modified());
        execute(&mut state, Action::NewMap, &ctx);
        assert_eq!(state.tabs.len(), 1, "an untouched map is simply replaced");
    }

    #[test]
    fn presets_and_overrides() {
        let mut prefs = Prefs::default();
        let tb = shortcuts(&prefs);
        assert!(tb.iter().any(|(s, a)| *a == Action::ToggleEditMode && s.logical_key == Key::Tab));
        prefs.keymap_preset = "hammer".into();
        let hammer = shortcuts(&prefs);
        assert!(hammer.iter().any(|(s, a)| *a == Action::SetTool(ToolKind::Clip) && s.modifiers.shift && s.logical_key == Key::X));
        assert!(hammer.iter().any(|(s, a)| *a == Action::SetTool(ToolKind::Clip) && s.logical_key == Key::C), "moved actions keep their old key");
        assert!(hammer.iter().any(|(s, a)| *a == Action::MoveToWorld && *s == sc(CTRL, Key::W)));
        assert!(!hammer.iter().any(|(s, a)| *a == Action::CloseTab && *s == sc(CTRL, Key::W)), "a taken chord leaves its old action");
        for (action, chord) in [(Action::SetTool(ToolKind::Texture), "Shift+A"), (Action::IsolateSelected, "Ctrl+H"), (Action::CloseTab, "Ctrl+F4")] {
            assert_eq!(shortcut_hint(&prefs, &action).as_deref(), Some(chord), "menus show the preset's own chord");
        }

        prefs.key_overrides.insert(Action::CsgSubtract.binding_id(), "Ctrl+Shift+Q".into());
        let custom = shortcuts(&prefs);
        let (s, _) = custom.iter().find(|(_, a)| *a == Action::CsgSubtract).unwrap();
        assert_eq!(shortcut_to_text(s), "Ctrl+Shift+Q");
        assert_eq!(parse_shortcut("Alt+H").map(|s| s.logical_key), Some(Key::H));
        let ids: Vec<String> = bindable_actions().iter().map(|a| a.binding_id()).collect();
        let unique: std::collections::BTreeSet<&String> = ids.iter().collect();
        assert_eq!(ids.len(), unique.len());
    }

    fn holders(prefs: &Prefs, chord: KeyboardShortcut) -> Vec<Action> {
        shortcuts(prefs).into_iter().filter(|(s, _)| *s == chord).map(|(_, a)| a).collect()
    }

    fn chords_of(prefs: &Prefs, action: &Action) -> Vec<String> {
        shortcuts(prefs).iter().filter(|(_, a)| a == action).map(|(s, _)| shortcut_to_text(s)).collect()
    }

    #[test]
    fn chord_conflict_names_the_other_holder_and_ignores_the_action_itself() {
        let mut prefs = Prefs::default();
        let id = Action::CsgSubtract.binding_id();
        assert_eq!(chord_conflict(&prefs, &id, &sc(CTRL, Key::E)), Some(Action::SelectInside));
        assert_eq!(chord_conflict(&prefs, &id, &sc(CTRL, Key::K)), None, "its own chord");
        assert_eq!(chord_conflict(&prefs, &id, &sc(CTRL.plus(Modifiers::ALT), Key::E)), None, "same key, other modifiers");
        assert_eq!(chord_conflict(&prefs, &id, &sc(Modifiers::ALT, Key::F20)), None);
        let both = Modifiers { ctrl: true, command: true, ..Default::default() };
        assert_eq!(chord_conflict(&prefs, &id, &sc(both, Key::E)), Some(Action::SelectInside), "ctrl with command is Ctrl");

        prefs.key_overrides.insert(Action::SelectInside.binding_id(), "Ctrl+Shift+Y".into());
        assert_eq!(chord_conflict(&prefs, &id, &sc(CTRL_SHIFT, Key::Y)), Some(Action::SelectInside), "an override chord");
        assert_eq!(chord_conflict(&prefs, &id, &sc(CTRL, Key::E)), None, "the override gave it up");

        prefs.key_overrides.insert(Action::SelectInside.binding_id(), String::new());
        assert_eq!(chord_conflict(&prefs, &id, &sc(CTRL, Key::E)), None, "a cleared action holds nothing");
    }

    #[test]
    fn replace_takes_the_chord_and_the_other_action_loses_only_it() {
        let mut prefs = Prefs::default();
        let (ctrl_e, ctrl_k) = (sc(CTRL, Key::E), sc(CTRL, Key::K));
        let id = Action::CsgSubtract.binding_id();
        let before = shortcuts(&prefs).len();
        apply_rebind(&mut prefs, &id, &ctrl_e, Resolve::Replace);
        assert_eq!(holders(&prefs, ctrl_e), [Action::CsgSubtract]);
        assert_eq!(holders(&prefs, ctrl_k), Vec::<Action>::new(), "the old chord is free");
        assert_eq!(chords_of(&prefs, &Action::SelectInside), Vec::<String>::new());
        assert_eq!(chords_of(&prefs, &Action::CsgSubtract), ["Ctrl+E"]);
        assert_eq!(shortcuts(&prefs).len(), before - 1);
        assert_eq!(prefs.key_overrides.len(), 1, "a preset chord needs no override on the loser");
    }

    #[test]
    fn replace_clears_an_override_chord_whichever_action_sorts_first() {
        let first = Action::CsgIntersect;
        let second = Action::CsgSubtract;
        assert!(first.binding_id() < second.binding_id());
        for (taker, holder) in [(&first, &second), (&second, &first)] {
            let mut prefs = Prefs::default();
            let chord = sc(CTRL_SHIFT, Key::Y);
            prefs.key_overrides.insert(holder.binding_id(), "Ctrl+Shift+Y".into());
            apply_rebind(&mut prefs, &taker.binding_id(), &chord, Resolve::Replace);
            assert_eq!(holders(&prefs, chord), std::slice::from_ref(taker));
            assert_eq!(chords_of(&prefs, holder), Vec::<String>::new());
        }
    }

    #[test]
    fn swap_hands_the_holder_the_chord_the_action_had() {
        let mut prefs = Prefs::default();
        let (ctrl_e, ctrl_k) = (sc(CTRL, Key::E), sc(CTRL, Key::K));
        let id = Action::CsgSubtract.binding_id();
        assert_eq!(swap_chord(&prefs, &id), Some(ctrl_k));
        apply_rebind(&mut prefs, &id, &ctrl_e, Resolve::Swap);
        assert_eq!(holders(&prefs, ctrl_e), [Action::CsgSubtract]);
        assert_eq!(holders(&prefs, ctrl_k), [Action::SelectInside]);
        assert_eq!(chords_of(&prefs, &Action::CsgSubtract), ["Ctrl+E"]);
        assert_eq!(chords_of(&prefs, &Action::SelectInside), ["Ctrl+K"]);
        assert_eq!(prefs.key_overrides.len(), 2);
    }

    #[test]
    fn swap_with_an_override_chord_on_the_action_and_on_the_holder() {
        let mut prefs = Prefs::default();
        let id = Action::CsgSubtract.binding_id();
        prefs.key_overrides.insert(id.clone(), "Ctrl+Shift+Q".into());
        prefs.key_overrides.insert(Action::SelectInside.binding_id(), "Alt+F7".into());
        apply_rebind(&mut prefs, &id, &sc(Modifiers::ALT, Key::F7), Resolve::Swap);
        assert_eq!(chords_of(&prefs, &Action::CsgSubtract), ["Alt+F7"]);
        assert_eq!(chords_of(&prefs, &Action::SelectInside), ["Ctrl+Shift+Q"]);
        assert!(chords_of(&prefs, &Action::CsgIntersect).contains(&"Ctrl+L".to_string()), "bystanders keep their keys");
    }

    #[test]
    fn swap_without_an_old_chord_is_not_offered_and_acts_as_replace() {
        let mut prefs = Prefs::default();
        let id = Action::CsgSubtract.binding_id();
        prefs.key_overrides.insert(id.clone(), String::new());
        assert_eq!(swap_chord(&prefs, &id), None);
        let ctrl_e = sc(CTRL, Key::E);
        apply_rebind(&mut prefs, &id, &ctrl_e, Resolve::Swap);
        assert_eq!(holders(&prefs, ctrl_e), [Action::CsgSubtract]);
        assert_eq!(chords_of(&prefs, &Action::SelectInside), Vec::<String>::new());
    }

    #[test]
    fn a_free_chord_or_the_own_chord_changes_only_the_one_override() {
        let mut prefs = Prefs::default();
        let id = Action::CsgSubtract.binding_id();
        let before = shortcuts(&prefs);
        apply_rebind(&mut prefs, &id, &sc(CTRL, Key::K), Resolve::Replace);
        assert_eq!(shortcuts(&prefs).len(), before.len());
        assert_eq!(chords_of(&prefs, &Action::CsgSubtract), ["Ctrl+K"]);
        assert_eq!(prefs.key_overrides.len(), 1);

        let free = sc(Modifiers::ALT, Key::F20);
        assert_eq!(chord_conflict(&prefs, &id, &free), None);
        apply_rebind(&mut prefs, &id, &free, Resolve::Swap);
        assert_eq!(chords_of(&prefs, &Action::CsgSubtract), ["Alt+F20"]);
        assert_eq!(prefs.key_overrides.len(), 1, "nobody else was touched");
        assert_eq!(chords_of(&prefs, &Action::SelectInside), ["Ctrl+E"]);
    }

    #[test]
    fn shift_r_picks_the_shear_tool_in_every_preset() {
        for preset in PRESETS {
            let taken: Vec<Action> = preset_bindings(preset).into_iter().filter(|(s, _)| *s == sc(SHIFT, Key::R)).map(|(_, a)| a).collect();
            assert_eq!(taken, [Action::SetTool(ToolKind::Shear)], "{preset}");
        }
    }

    #[test]
    fn f2_renames_in_every_preset_and_shading_keeps_a_key() {
        for preset in PRESETS {
            let bindings = preset_bindings(preset);
            let key = |action: &Action| bindings.iter().filter(|(_, a)| a == action).map(|(s, _)| shortcut_to_text(s)).collect::<Vec<_>>();
            assert_eq!(key(&Action::Rename), ["F2"], "{preset}");
            assert!(!key(&Action::ToggleTextured).is_empty(), "{preset}");
        }

        assert!(preset_bindings("trenchbroom").contains(&(sc(NONE, Key::F4), Action::ToggleTextured)));
    }

    #[test]
    fn ctrl_f_finds_in_every_preset() {
        for preset in PRESETS {
            let on_ctrl_f: Vec<_> = preset_bindings(preset).into_iter().filter(|(s, _)| *s == sc(CTRL, Key::F)).map(|(_, a)| a).collect();
            assert_eq!(on_ctrl_f, [Action::ShowFindDialog], "{preset}");
        }
    }

    #[test]
    fn rename_needs_one_selected_object() {
        let mut state = EditorState::new(Prefs::default());
        let ctx = egui::Context::default();
        let layer = state.doc.map.default_layer();
        let (a, _) = state.doc.edit("add", |m, s| {
            let a = m.insert(layer, td_doc::NodeKind::Entity(td_doc::Entity::new("light")));
            let b = m.insert(layer, td_doc::NodeKind::Entity(td_doc::Entity::new("light")));
            s.select_node(a);
            s.select_node(b);
            (a, b)
        });
        execute(&mut state, Action::Rename, &ctx);
        assert_eq!(state.renaming, None);
        state.doc.select(|_, s| {
            s.clear();
            s.select_node(a);
        });
        execute(&mut state, Action::Rename, &ctx);
        assert_eq!((state.renaming, state.outliner_reveal), (Some(a), Some(a)), "the Outliner shows the row with its name field");
    }

    #[test]
    fn every_preset_keeps_a_key_for_every_default_action() {
        for preset in PRESETS {
            let bindings = preset_bindings(preset);
            for (_, action) in base_bindings() {
                // Hammer gives Ctrl+Shift+A to Brush Faces, Ctrl+E to centering the views and Shift+E to its Entity tool,
                // and has no key for Select None, Select Inside or the Volume tool, which the Tools popup still lists. Its
                // selection box does what Select Inside does.
                if preset == "hammer" && matches!(action, Action::SelectNone | Action::SelectInside | Action::SetTool(ToolKind::Volume)) {
                    continue;
                }

                assert!(bindings.iter().any(|(_, a)| *a == action), "{preset} leaves {action:?} unbound");
            }

            let chords: Vec<&KeyboardShortcut> = bindings.iter().map(|(s, _)| s).collect();
            assert!(chords.iter().enumerate().all(|(i, c)| !chords[..i].contains(c)), "{preset} binds a chord twice");
            let has = |action: Action, s: KeyboardShortcut| bindings.iter().any(|(b, a)| *a == action && *b == s);
            assert!(has(Action::Delete, sc(NONE, Key::Delete)), "{preset}");
            assert!(has(Action::Cancel, sc(NONE, Key::Escape)), "{preset}");
            assert_eq!(bindings.iter().filter(|(b, _)| *b == sc(NONE, Key::Escape)).count(), 1, "{preset}");
            assert!(has(Action::ShowCommandPalette, sc(CTRL_SHIFT, Key::P)), "{preset}");
            assert_eq!(has(Action::SelectNone, sc(CTRL_SHIFT, Key::A)), preset != "hammer", "{preset}");
            assert_eq!(has(Action::SelectBrushFaces, sc(CTRL_SHIFT, Key::A)), preset == "hammer", "{preset}");
            assert!(has(Action::SelectAll, sc(CTRL, Key::A)), "{preset}");
            assert_eq!(has(Action::SelectInside, sc(CTRL, Key::E)), preset != "hammer", "{preset}");
            assert_eq!(has(Action::SelectTouching, sc(CTRL, Key::T)), preset != "hammer", "{preset}");
            assert_eq!(has(Action::SelectTouching, sc(CTRL_SHIFT, Key::T)), preset == "hammer", "{preset}");
            assert_eq!(has(Action::TieToEntity, sc(CTRL, Key::T)), preset == "hammer", "{preset}");
            assert_eq!(bindings.iter().any(|(_, a)| *a == Action::TieToEntity), preset == "hammer", "{preset}: only Hammer binds Tie to Entity");
            assert_eq!(bindings.iter().filter(|(b, _)| *b == sc(CTRL_SHIFT, Key::T)).count(), usize::from(preset == "hammer"), "{preset}");
            assert!(bindings.iter().any(|(_, a)| *a == Action::SelectTouching), "{preset} leaves Select Touching unbound");
            assert_eq!(bindings.iter().any(|(_, a)| *a == Action::SelectBrushFaces), preset == "hammer", "{preset}: only Hammer binds Brush Faces");
            let hammer = preset == "hammer";
            let trenchbroom = preset == "trenchbroom";
            assert_eq!(has(Action::SelectInverse, sc(CTRL, Key::I)), preset == "blender", "{preset}");
            assert_eq!(has(Action::SelectInverse, sc(CTRL_ALT, Key::A)), trenchbroom, "{preset}");
            assert_eq!(has(Action::IsolateSelected, sc(CTRL, Key::I)), trenchbroom, "{preset}");
            assert_eq!(has(Action::HideSelected, sc(CTRL_ALT, Key::I)), trenchbroom, "{preset}");
            assert_eq!(has(Action::CsgMerge, sc(CTRL, Key::J)), trenchbroom, "{preset}");
            assert_eq!(has(Action::ToggleUvLock, sc(NONE, Key::U)), trenchbroom, "{preset}");
            assert_eq!(has(Action::FocusSelection, sc(CTRL, Key::E)), hammer, "{preset}");
            assert_eq!(has(Action::Ungroup, sc(CTRL, Key::U)), hammer, "{preset}");
            assert_eq!(has(Action::CsgSubtract, sc(CTRL_SHIFT, Key::C)), hammer, "{preset}");
            assert_eq!(has(Action::ToggleMaximizeView, sc(SHIFT, Key::Z)), hammer, "{preset}");
            assert_eq!(has(Action::ToggleSnap, sc(SHIFT, Key::W)), hammer, "{preset}");
            assert_eq!(has(Action::ToggleUvLock, sc(SHIFT, Key::L)), hammer, "{preset}");
            assert_eq!(has(Action::SelectInverse, sc(CTRL_SHIFT, Key::I)), hammer, "{preset}");
            assert_eq!(has(Action::CsgIntersect, sc(CTRL, Key::L)), !hammer, "{preset}");
            assert_eq!(has(Action::FlipHorizontal, sc(CTRL, Key::L)), hammer, "{preset}");
            assert_eq!(has(Action::FlipVertical, sc(CTRL, Key::I)), hammer, "{preset}");
            assert_eq!(has(Action::Rotate { axis: 1, degrees: 90.0 }, sc(CTRL_SHIFT, Key::R)), hammer, "{preset}");
            assert_eq!(has(Action::SetTool(ToolKind::Block), sc(SHIFT, Key::B)), hammer, "{preset}");
            assert_eq!(bindings.iter().any(|(_, a)| *a == Action::SetTool(ToolKind::Block)), hammer, "{preset}: only Hammer binds the Block tool");
            assert_eq!(has(Action::ShowTransformDialog, sc(CTRL, Key::M)), hammer, "{preset}");
            assert_eq!(bindings.iter().any(|(_, a)| *a == Action::ShowTransformDialog), hammer, "{preset}: only Hammer binds Transform Selection");
            assert!(has(Action::ShowShapeDialog, sc(CTRL_SHIFT, Key::B)), "{preset}: the Shape Generator keeps its base key");
            assert_eq!(bindings.iter().any(|(_, a)| matches!(a, Action::FlipHorizontal | Action::FlipVertical | Action::Rotate { .. })), hammer, "{preset}");
            let blender = preset == "blender";
            assert_eq!(has(Action::ObjectMode, sc(NONE, Key::Num1)), blender, "{preset}");
            assert_eq!(has(Action::FaceMode, sc(NONE, Key::Num3)), blender, "{preset}");
            assert_eq!(has(Action::SelectAllInMode, sc(NONE, Key::A)), blender, "{preset}");
            assert_eq!(has(Action::SelectNone, sc(ALT, Key::A)), blender, "{preset}");
            assert_eq!(has(Action::ExtrudeFaces, sc(NONE, Key::E)), blender, "{preset}");
            for key in [Key::A, Key::E] {
                assert_eq!(bindings.iter().filter(|(b, _)| *b == sc(NONE, key)).count(), usize::from(blender), "{preset} {key:?}");
            }

            for key in [Key::Num1, Key::Num3] {
                let bound = bindings.iter().filter(|(b, _)| *b == sc(NONE, key)).count();
                assert_eq!(bound, usize::from(blender || preset == "trenchbroom"), "{preset} {key:?}");
            }

            for action in [Action::CloseTab, Action::CsgMerge, Action::CsgIntersect, Action::ShowShapeDialog, Action::ShowCommandPalette] {
                assert!(bindings.iter().any(|(_, a)| *a == action), "{preset} leaves {action:?} unbound");
            }
        }
    }

    fn solid_class(name: &str) -> td_formats::EntityDef {
        serde_json::from_value(serde_json::json!({ "classname": name, "type": "solid" })).unwrap()
    }

    fn point_class(name: &str) -> td_formats::EntityDef {
        serde_json::from_value(serde_json::json!({ "classname": name, "type": "point" })).unwrap()
    }

    fn tie_state(classes: Vec<td_formats::EntityDef>) -> EditorState {
        let mut state = EditorState::new(Default::default());
        state.game.entities = classes;
        state
    }

    #[test]
    fn tie_to_entity_picks_func_detail_then_a_detail_class_then_the_first_solid_class() {
        let default_class = |classes: Vec<td_formats::EntityDef>| {
            let mut state = tie_state(classes);
            let id = brush_at(&mut state, 40.0);
            state.doc.select(|_, s| s.select_node(id));
            tie_to_entity_class(&state).map_err(|m| m.en)
        };
        let ok = |name: &str| Ok(name.to_string());
        let with_point_detail = vec![point_class("func_detail"), solid_class("worldspawn"), solid_class("func_door"), solid_class("trigger_once")];
        assert_eq!(default_class(with_point_detail), ok("func_door"), "worldspawn and a point class of that name never win");
        let both = vec![solid_class("func_door"), solid_class("my_detail_wall"), solid_class("func_detail")];
        assert_eq!(default_class(both), ok("func_detail"));
        let detail_only = vec![solid_class("func_door"), solid_class("my_detail_wall"), solid_class("trigger_detail")];
        assert_eq!(default_class(detail_only), ok("my_detail_wall"));
        assert_eq!(default_class(vec![solid_class("func_detail")]), ok("func_detail"), "one class");
    }

    #[test]
    fn tie_to_entity_refuses_without_brushes_or_without_brush_classes() {
        let mut state = tie_state(vec![solid_class("func_door")]);
        assert_eq!(tie_to_entity_class(&state).unwrap_err().en, "Select brushes first", "nothing selected");

        let a = brush_at(&mut state, 40.0);
        state.doc.select(|_, s| s.select_node(a));
        assert_eq!(tie_to_entity_class(&state).map_err(|m| m.en), Ok("func_door".to_string()), "one brush is enough");

        let parent = state.insert_parent();
        let point = state.doc.edit("Create Entity", |m, _| ops::create_point_entity(m, parent, "light", DVec3::new(8.0, 16.0, 24.0)));
        state.doc.select(|_, s| {
            s.clear();
            s.select_node(point);
        });
        assert_eq!(tie_to_entity_class(&state).unwrap_err().en, "Select brushes first", "a point entity is no geometry");

        state.doc.select(|_, s| s.select_node(a));
        state.game.entities = vec![point_class("light"), solid_class("worldspawn")];
        assert_eq!(tie_to_entity_class(&state).unwrap_err().en, "No brush entities, open a Godot project with a game config");
    }

    #[test]
    fn tie_to_entity_stops_on_a_selection_that_is_already_one_whole_entity() {
        let mut state = tie_state(vec![solid_class("func_detail"), solid_class("func_door")]);
        let ctx = egui::Context::default();
        let (a, b, c) = (brush_at(&mut state, 40.0), brush_at(&mut state, 104.0), brush_at(&mut state, -88.0));
        state.doc.select(|_, s| s.nodes.extend([a, b]));
        execute(&mut state, Action::CreateBrushEntity("func_door".into()), &ctx);
        let door = state.doc.map.owning_entity(a).unwrap();
        assert_eq!(state.doc.map.owning_entity(b), Some(door));

        state.doc.select(|_, s| {
            s.clear();
            s.nodes.extend([a, b]);
        });
        assert_eq!(tie_to_entity_class(&state).unwrap_err().en, "Already a func_door, change its class in the Inspector", "both brushes");
        assert_eq!(already_tied(&state), Some(door));
        state.doc.select(|_, s| {
            s.clear();
            s.select_node(door);
        });
        assert_eq!(already_tied(&state), Some(door), "the entity itself");

        let ties = |state: &EditorState| tie_to_entity_class(state).map_err(|m| m.en) == Ok("func_detail".to_string());
        state.doc.select(|_, s| {
            s.clear();
            s.select_node(a);
        });
        assert!(ties(&state) && already_tied(&state).is_none(), "one of the door's two brushes leaves the other behind");
        state.doc.select(|_, s| s.nodes.extend([b, c]));
        assert!(ties(&state) && already_tied(&state).is_none(), "two brushes of the door plus a world brush");
    }

    #[test]
    fn a_refused_tie_leaves_the_map_alone_and_selects_the_entity_it_already_is() {
        let mut state = tie_state(vec![solid_class("func_door")]);
        let ctx = egui::Context::default();
        let (a, b) = (brush_at(&mut state, 40.0), brush_at(&mut state, 104.0));
        state.doc.select(|_, s| s.nodes.extend([a, b]));
        execute(&mut state, Action::CreateBrushEntity("func_door".into()), &ctx);
        let door = state.doc.map.owning_entity(a).unwrap();
        state.doc.select(|_, s| {
            s.clear();
            s.nodes.extend([b, a]);
        });
        state.doc.mark_saved();
        let steps = state.doc.history.undo_labels().count();
        assert_eq!(tie_to_entity_check(&mut state), None);
        assert!(state.status_failed(), "{}", state.status);
        assert_eq!(state.status, "Already a func_door, change its class in the Inspector");
        assert_eq!(state.doc.selection.nodes.iter().copied().collect::<Vec<_>>(), vec![door]);
        assert!(!state.doc.is_modified());
        assert_eq!(state.doc.history.undo_labels().count(), steps);

        state.doc.select(|_, s| s.clear());
        assert_eq!(tie_to_entity_check(&mut state), None);
        assert_eq!(state.status, "Select brushes first");
        state.doc.select(|_, s| s.nodes.extend([a, b]));
        state.game.entities.clear();
        assert_eq!(tie_to_entity_check(&mut state), None);
        assert!(state.status.starts_with("No brush entities"), "{}", state.status);
        assert_eq!(state.doc.selection.nodes.len(), 2, "only the Already refusal swaps the selection for the entity");
        state.doc.select(|_, s| {
            s.clear();
            s.select_node(a);
        });

        state.game.entities = vec![solid_class("func_door")];
        assert_eq!(tie_to_entity_check(&mut state).as_deref(), Some("func_door"), "one of two brushes may be tied, it leaves the door");
    }

    #[test]
    fn move_to_world_with_nothing_selected_records_nothing() {
        let mut state = tie_state(vec![solid_class("func_door")]);
        let ctx = egui::Context::default();
        let a = brush_at(&mut state, 40.0);
        state.doc.select(|_, s| s.select_node(a));
        execute(&mut state, Action::CreateBrushEntity("func_door".into()), &ctx);
        let door = state.doc.map.owning_entity(a).unwrap();
        state.doc.select(|_, s| s.clear());
        state.doc.mark_saved();
        let steps = state.doc.history.undo_labels().count();
        execute(&mut state, Action::MoveToWorld, &ctx);
        assert!(state.status_failed(), "{}", state.status);
        assert_eq!(state.status, "Select brushes first");
        assert!(!state.doc.is_modified());
        assert_eq!(state.doc.history.undo_labels().count(), steps);

        state.doc.select(|_, s| s.select_node(door));
        execute(&mut state, Action::MoveToWorld, &ctx);
        assert_eq!(state.doc.map.owning_entity(a), None);
        assert!(state.doc.is_modified());
    }

    #[test]
    fn select_none_clears_everything_and_keeps_the_tool() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let (a, b) = (brush_at(&mut state, 72.0), brush_at(&mut state, -136.0));
        state.doc.select(|_, s| {
            s.select_face(b, 2);
            s.nodes.extend([a, b]);
        });
        state.tool = ToolKind::Sculpt;
        execute(&mut state, Action::SelectNone, &ctx);
        assert_eq!((state.tool, state.doc.selection.is_empty()), (ToolKind::Sculpt, true));
        execute(&mut state, Action::SelectNone, &ctx);
        assert_eq!((state.tool, state.doc.selection.is_empty()), (ToolKind::Sculpt, true), "nothing selected stays so");
    }

    #[test]
    fn cancel_steps_back_faces_then_objects_then_the_tool() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let (a, b) = (brush_at(&mut state, 72.0), brush_at(&mut state, -136.0));
        let selection = |state: &EditorState| {
            (state.doc.selection.nodes.iter().copied().collect::<Vec<_>>(), state.doc.selection.faces.iter().copied().collect::<Vec<_>>())
        };

        state.doc.select(|_, s| {
            s.select_face(b, 3);
            s.select_face(b, 1);
            s.nodes.extend([a, b]);
        });
        state.tool = ToolKind::Vertex;
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!((selection(&state), state.tool), ((vec![a, b], vec![]), ToolKind::Vertex), "faces go first, objects and tool stay");
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!((selection(&state), state.tool), ((vec![], vec![]), ToolKind::Vertex), "then the objects, the tool stays");
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!(state.tool, ToolKind::Select, "then the tool");
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!((selection(&state), state.tool), ((vec![], vec![]), ToolKind::Select), "with nothing left it does nothing");
    }

    #[test]
    fn hammer_cancel_keeps_the_block_tool_once_nothing_is_selected() {
        let ctx = egui::Context::default();
        for (preset, kept) in [("hammer", ToolKind::Block), ("trenchbroom", ToolKind::Select)] {
            let mut state = EditorState::new(Default::default());
            state.prefs.keymap_preset = preset.into();
            let a = brush_at(&mut state, 72.0);
            state.doc.select(|_, s| s.select_node(a));
            state.tool = ToolKind::Block;
            execute(&mut state, Action::Cancel, &ctx);
            assert_eq!((state.doc.selection.is_empty(), state.tool), (true, ToolKind::Block), "{preset}: the selection goes first");
            execute(&mut state, Action::Cancel, &ctx);
            assert_eq!(state.tool, kept, "{preset}");
        }

        let mut state = EditorState::new(Default::default());
        state.prefs.keymap_preset = "hammer".into();
        state.tool = ToolKind::Clip;
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!(state.tool, ToolKind::Select, "other tools still fall back to Select");
    }

    fn nested_groups(state: &mut EditorState) -> (NodeId, NodeId, NodeId) {
        let (a, b) = (brush_at(state, 72.0), brush_at(state, -136.0));
        let parent = state.insert_parent();
        state.doc.edit("Group", |m, s| {
            s.clear();
            s.nodes.insert(a);
            let inner = ops::group_selection(m, s, "Inner", parent).unwrap();
            s.clear();
            s.nodes.extend([inner, b]);
            let outer = ops::group_selection(m, s, "Outer", parent).unwrap();
            (a, inner, outer)
        })
    }

    #[test]
    fn cancel_closes_the_open_groups_one_level_per_press_once_nothing_else_is_left() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let (brush, inner, outer) = nested_groups(&mut state);
        state.open_groups = vec![outer, inner];
        state.doc.select(|_, s| {
            s.select_face(brush, 2);
            s.nodes.insert(brush);
        });
        state.tool = ToolKind::Vertex;
        let open = |state: &EditorState| (state.open_groups.clone(), state.doc.selection.faces.len(), state.doc.selection.nodes.len(), state.tool);

        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!(open(&state), (vec![outer, inner], 0, 1, ToolKind::Vertex), "faces go before any group");
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!(open(&state), (vec![outer, inner], 0, 0, ToolKind::Vertex), "objects go before any group");
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!(open(&state), (vec![outer, inner], 0, 0, ToolKind::Select), "the tool goes before any group");
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!(state.open_groups, [outer], "then the innermost group closes");
        assert!(state.status.starts_with("Closed group Inner"), "{}", state.status);
        execute(&mut state, Action::Cancel, &ctx);
        assert!(state.open_groups.is_empty());
        assert!(state.status.starts_with("Closed group Outer"), "{}", state.status);
    }

    #[test]
    fn cancel_that_closes_nothing_drops_the_old_group_message() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let (brush, inner, outer) = nested_groups(&mut state);
        state.open_groups = vec![outer];
        state.doc.select(|_, s| s.clear());
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!(state.status, "Closed group Outer");
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!(state.status, "", "nothing left to close");

        state.open_groups = vec![outer, inner];
        state.doc.select(|_, s| s.select_node(brush));
        state.set_status(msg!("Opened group Inner, double click empty space or press Esc to close it"));
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!((state.open_groups.len(), state.status.as_str()), (2, ""), "clearing the selection closes no group");

        state.doc.select(|_, s| s.select_node(brush));
        state.set_status(msg!("marker"));
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!(state.status, "marker", "other messages stay");
    }

    #[test]
    fn open_group_says_what_it_opened_and_why_it_did_nothing() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let (brush, inner, outer) = nested_groups(&mut state);
        state.doc.select(|_, s| s.clear());
        state.set_status(msg!("marker"));
        execute(&mut state, Action::OpenGroup, &ctx);
        assert_eq!((state.open_groups.is_empty(), state.status.as_str()), (true, "Select a group to open it"));

        state.doc.select(|_, s| s.select_node(brush));
        state.set_status(msg!("marker"));
        execute(&mut state, Action::OpenGroup, &ctx);
        assert_eq!((state.open_groups.is_empty(), state.status.as_str()), (true, "Select a group to open it"), "a brush is no group");

        state.doc.select(|_, s| s.select_node(outer));
        execute(&mut state, Action::OpenGroup, &ctx);
        assert_eq!(state.open_groups, [outer]);
        assert!(state.doc.selection.nodes.is_empty(), "no cursor to pick a part from");
        assert_eq!(state.status, "Opened group Outer, click a part to select it");

        state.doc.select(|_, s| s.select_node(inner));
        execute(&mut state, Action::OpenGroup, &ctx);
        assert_eq!(state.open_groups, [outer, inner]);
        assert_eq!(state.status, "Opened group Inner, click a part to select it");

        state.doc.select(|_, s| s.select_node(inner));
        execute(&mut state, Action::OpenGroup, &ctx);
        assert_eq!(state.open_groups, [outer, inner]);
        assert_eq!(state.doc.selection.nodes.iter().copied().collect::<Vec<_>>(), [inner], "an open group stays selected");
        assert_eq!(state.status, "Group Inner is already open");
    }

    #[test]
    fn close_group_closes_one_level_selects_it_and_says_so() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let (brush, inner, outer) = nested_groups(&mut state);
        state.open_groups = vec![outer, inner];
        state.doc.select(|_, s| s.select_node(brush));
        let selected = |state: &EditorState| state.doc.selection.nodes.iter().copied().collect::<Vec<_>>();

        execute(&mut state, Action::CloseGroup, &ctx);
        assert_eq!((state.open_groups.clone(), selected(&state)), (vec![outer], vec![inner]));
        assert_eq!(state.status, "Closed group Inner");
        execute(&mut state, Action::CloseGroup, &ctx);
        assert_eq!((state.open_groups.clone(), selected(&state)), (vec![], vec![outer]));
        assert_eq!(state.status, "Closed group Outer");

        state.set_status(msg!("marker"));
        execute(&mut state, Action::CloseGroup, &ctx);
        assert_eq!((selected(&state), state.status.as_str()), (vec![outer], "marker"), "nothing open, nothing changes");
    }

    #[test]
    fn cancel_with_no_open_group_changes_nothing_once_the_rest_is_cleared() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let (_, _, outer) = nested_groups(&mut state);
        state.set_status(msg!("marker"));
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!((state.open_groups.is_empty(), state.tool, state.status.as_str()), (true, ToolKind::Select, "marker"));
        state.open_groups = vec![outer];
        state.doc.map.nodes.remove(&outer);
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!(state.status, "marker", "a group that no longer exists is not closed");
    }

    #[test]
    fn cancel_from_faces_alone_in_the_texture_tool_keeps_the_tool_once() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let a = brush_at(&mut state, 72.0);
        let _other = brush_at(&mut state, -136.0);
        state.doc.select(|_, s| s.select_face(a, 4));
        state.tool = ToolKind::Texture;
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!((state.doc.selection.is_empty(), state.tool), (true, ToolKind::Texture));
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!(state.tool, ToolKind::Select);
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!((state.doc.selection.is_empty(), state.tool), (true, ToolKind::Select));
    }

    fn mode_state() -> (EditorState, NodeId, NodeId, NodeId, NodeId) {
        let mut state = EditorState::new(Default::default());
        state.prefs.keymap_preset = "blender".into();
        let (a, b) = (brush_at(&mut state, 96.0), brush_at(&mut state, -160.0));
        let (mesh, _) = mesh_at(&mut state, 224.0);
        let parent = state.insert_parent();
        let light = state.doc.edit("Create Light", |m, _| m.insert(parent, td_doc::NodeKind::Entity(td_doc::Entity::new("light"))));
        (state, a, b, mesh, light)
    }

    fn selected(state: &EditorState) -> (Vec<NodeId>, FaceSet) {
        (state.doc.selection.nodes.iter().copied().collect(), state.doc.selection.faces.clone())
    }

    #[test]
    fn face_mode_turns_brushes_and_meshes_into_their_faces_and_object_mode_turns_them_back() {
        use crate::state::SelectMode;
        let ctx = egui::Context::default();
        let (mut state, a, b, mesh, light) = mode_state();
        assert_eq!(state.select_mode, SelectMode::Object);
        state.doc.select(|_, s| s.nodes.extend([a, b, light]));
        execute(&mut state, Action::FaceMode, &ctx);
        assert_eq!(state.select_mode, SelectMode::Face);
        assert_eq!(selected(&state), (vec![], all_faces(&[(a, 6), (b, 6)])), "the light drops out");

        state.doc.select(|_, s| {
            s.clear();
            s.select_face(b, 4);
            s.select_face(b, 1);
            s.select_face(mesh, 2);
        });
        execute(&mut state, Action::ObjectMode, &ctx);
        assert_eq!(state.select_mode, SelectMode::Object);
        assert_eq!(selected(&state), (vec![b, mesh], FaceSet::new()), "each owner once, faces gone");

        execute(&mut state, Action::FaceMode, &ctx);
        let mesh_faces = state.doc.map.mesh(mesh).unwrap().faces.len();
        assert_eq!(selected(&state), (vec![], all_faces(&[(b, 6), (mesh, mesh_faces)])));
    }

    #[test]
    fn open_group_opens_the_closed_parents_of_a_nested_group_and_drops_other_open_groups() {
        let ctx = egui::Context::default();
        let (mut state, a, b, _mesh, _light) = mode_state();
        let parent = state.insert_parent();
        let (inner, middle, outer, sibling) = state.doc.edit("Group", |m, s| {
            s.clear();
            s.nodes.insert(a);
            let inner = ops::group_selection(m, s, "Inner", parent).unwrap();
            s.clear();
            s.nodes.insert(inner);
            let middle = ops::group_selection(m, s, "Middle", parent).unwrap();
            s.clear();
            s.nodes.insert(middle);
            let outer = ops::group_selection(m, s, "Outer", parent).unwrap();
            s.clear();
            s.nodes.insert(b);
            let sibling = ops::group_selection(m, s, "Sibling", parent).unwrap();
            (inner, middle, outer, sibling)
        });
        state.open_groups = vec![sibling];
        state.doc.select(|_, s| {
            s.clear();
            s.select_node(inner);
        });
        execute(&mut state, Action::OpenGroup, &ctx);
        assert_eq!(state.open_groups, [outer, middle, inner], "the closed parents open outer first and the unrelated group closes");
        assert!(state.doc.selection.nodes.is_empty());

        state.doc.select(|_, s| {
            s.clear();
            s.select_node(inner);
        });
        execute(&mut state, Action::OpenGroup, &ctx);
        assert_eq!(state.open_groups, [outer, middle, inner], "an already open group is not pushed again");
    }

    #[test]
    fn object_mode_selects_what_a_click_would_and_keeps_objects_picked_beside_the_faces() {
        let ctx = egui::Context::default();
        let (mut state, a, b, mesh, light) = mode_state();
        let parent = state.insert_parent();
        let plain = state.doc.edit("Group", |m, s| {
            s.clear();
            s.nodes.extend([a, b]);
            ops::group_selection(m, s, "Plain", parent).unwrap()
        });
        let linked = state.doc.edit("Group", |m, s| {
            s.clear();
            s.nodes.insert(mesh);
            ops::group_selection(m, s, "Linked", parent).unwrap()
        });
        state.doc.edit("Duplicate Linked", |m, s| {
            s.clear();
            s.nodes.insert(linked);
            ops::duplicate_linked(m, s, DVec3::new(0.0, 96.0, 0.0), Default::default())
        });
        assert!(state.open_groups.is_empty());

        state.doc.select(|_, s| {
            s.clear();
            s.select_face(b, 3);
            s.select_face(b, 0);
            s.select_face(mesh, 1);
            s.nodes.insert(light);
        });
        execute(&mut state, Action::ObjectMode, &ctx);
        assert_eq!(selected(&state), (vec![light, plain, linked], FaceSet::new()), "the closed plain group, as a click selects it");
    }

    #[test]
    fn face_mode_refuses_a_selection_without_brushes_or_meshes_and_keeps_it() {
        use crate::state::SelectMode;
        let ctx = egui::Context::default();
        let (mut state, .., light) = mode_state();
        state.doc.select(|_, s| s.select_node(light));
        execute(&mut state, Action::FaceMode, &ctx);
        assert_eq!((state.select_mode, selected(&state)), (SelectMode::Object, (vec![light], FaceSet::new())));
        assert_eq!(state.status, "Select a brush or mesh first");
    }

    #[test]
    fn face_mode_with_faces_keeps_them_and_with_nothing_selected_stays_empty() {
        use crate::state::SelectMode;
        let ctx = egui::Context::default();
        let (mut state, a, ..) = mode_state();
        let before = state.doc.is_modified();
        execute(&mut state, Action::FaceMode, &ctx);
        assert_eq!((state.select_mode, selected(&state)), (SelectMode::Face, (vec![], FaceSet::new())));
        execute(&mut state, Action::ObjectMode, &ctx);
        assert_eq!((state.select_mode, selected(&state)), (SelectMode::Object, (vec![], FaceSet::new())));
        assert_eq!(state.doc.is_modified(), before, "switching mode is no edit");

        state.doc.select(|_, s| s.select_face(a, 5));
        execute(&mut state, Action::FaceMode, &ctx);
        assert_eq!(selected(&state), (vec![], FaceSet::from([(a, 5)])), "the one face stays");
        execute(&mut state, Action::ObjectMode, &ctx);
        assert_eq!(selected(&state), (vec![a], FaceSet::new()));
        execute(&mut state, Action::ObjectMode, &ctx);
        assert_eq!(selected(&state), (vec![a], FaceSet::new()), "the same mode again changes nothing");
    }

    #[test]
    fn a_selects_every_object_or_every_face_of_the_visible_unlocked_brushes_and_meshes() {
        use crate::state::SelectMode;
        let ctx = egui::Context::default();
        let (mut state, a, b, mesh, light) = mode_state();
        let (hidden, locked) = (brush_at(&mut state, 400.0), brush_at(&mut state, 640.0));
        state.doc.edit("Hide", |m, _| ops::set_hidden(m, &[hidden], true));
        state.doc.edit("Lock", |m, _| ops::set_locked(m, &[locked], true));
        state.doc.select(|_, s| s.select_face(a, 2));

        execute(&mut state, Action::SelectAllInMode, &ctx);
        assert_eq!(state.select_mode, SelectMode::Object);
        assert_eq!(selected(&state), (vec![a, b, mesh, light], FaceSet::new()), "the faces clear, hidden and locked stay out");

        state.select_mode = SelectMode::Face;
        execute(&mut state, Action::SelectAllInMode, &ctx);
        let mesh_faces = state.doc.map.mesh(mesh).unwrap().faces.len();
        assert_eq!(state.select_mode, SelectMode::Face);
        assert_eq!(selected(&state), (vec![], all_faces(&[(a, 6), (b, 6), (mesh, mesh_faces)])), "no light, hidden or locked brush, no objects");
    }

    #[test]
    fn alt_a_and_escape_keep_face_mode_and_ctrl_a_leaves_it() {
        use crate::state::SelectMode;
        let ctx = egui::Context::default();
        let (mut state, a, b, ..) = mode_state();
        state.doc.select(|_, s| s.nodes.extend([a, b]));
        execute(&mut state, Action::FaceMode, &ctx);
        execute(&mut state, Action::SelectNone, &ctx);
        state.sync_select_mode();
        assert_eq!((state.select_mode, selected(&state)), (SelectMode::Face, (vec![], FaceSet::new())), "Alt+A keeps the mode");

        state.doc.select(|_, s| s.select_face(b, 3));
        state.tool = ToolKind::Vertex;
        for step in 0..2 {
            execute(&mut state, Action::Cancel, &ctx);
            state.sync_select_mode();
            assert_eq!(state.select_mode, SelectMode::Face, "Esc step {step} never switches the mode");
        }

        assert_eq!(state.tool, ToolKind::Select);
        execute(&mut state, Action::SelectAll, &ctx);
        assert_eq!((state.select_mode, state.doc.selection.nodes.len()), (SelectMode::Object, 4), "Ctrl+A picks objects");
    }

    #[test]
    fn ctrl_a_on_an_empty_map_still_goes_to_object_mode() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        state.select_mode = crate::state::SelectMode::Face;
        execute(&mut state, Action::SelectAll, &ctx);
        assert_eq!(state.select_mode, crate::state::SelectMode::Object);
    }

    #[test]
    fn the_mode_follows_whatever_wrote_the_selection() {
        use crate::state::SelectMode;
        let (mut state, a, b, ..) = mode_state();
        state.select_mode = SelectMode::Face;
        state.doc.select(|_, s| s.select_node(a));
        state.sync_select_mode();
        assert_eq!(state.select_mode, SelectMode::Object, "an Outliner click on an object means Object mode");
        state.doc.select(|_, s| {
            s.clear();
            s.select_face(b, 1);
        });
        state.sync_select_mode();
        assert_eq!(state.select_mode, SelectMode::Face, "faces mean Face mode");
        state.doc.select(|_, s| s.clear());
        state.sync_select_mode();
        assert_eq!(state.select_mode, SelectMode::Face, "an empty selection keeps it");
        state.doc.select(|_, s| s.select_node(b));
        state.sync_select_mode();
        assert_eq!(state.select_mode, SelectMode::Object);
    }

    #[test]
    fn outside_blender_no_faces_mean_object_mode_and_blender_then_starts_there() {
        use crate::state::SelectMode;
        let ctx = egui::Context::default();
        let (mut state, a, ..) = mode_state();
        for preset in ["trenchbroom", "hammer"] {
            state.prefs.keymap_preset = preset.into();
            state.doc.select(|_, s| s.select_face(a, 2));
            state.sync_select_mode();
            assert_eq!(state.select_mode, SelectMode::Face, "{preset}");
            execute(&mut state, Action::Cancel, &ctx);
            state.sync_select_mode();
            assert_eq!((state.select_mode, state.doc.selection.has_faces()), (SelectMode::Object, false), "{preset}: Esc leaves no faces");
        }

        state.prefs.keymap_preset = "blender".into();
        state.sync_select_mode();
        assert_eq!(state.select_mode, SelectMode::Object, "Blender starts in Object mode with no faces selected");
    }

    #[test]
    fn digit_shortcuts_match_the_physical_key_under_shift() {
        let mods = Modifiers { ctrl: true, command: true, shift: true, ..Modifiers::NONE };
        let press = |key, physical| egui::Event::Key { key, physical_key: Some(physical), pressed: true, repeat: false, modifiers: mods };
        let store = sc(CTRL_SHIFT, Key::Num1);
        let mut events = vec![press(Key::Exclamationmark, Key::Num1)];
        assert!(consume_physical_digit(&mut events, &store));
        assert!(events.is_empty());
        let mut events = vec![press(Key::Exclamationmark, Key::Num2)];
        assert!(!consume_physical_digit(&mut events, &store));
        assert!(!consume_physical_digit(&mut events, &sc(CTRL_SHIFT, Key::S)), "only digit bindings look at the physical key");
        assert_eq!(events.len(), 1);
    }

    fn brush_at(state: &mut EditorState, x: f64) -> NodeId {
        let parent = state.insert_parent();
        let min = DVec3::new(x, 0.0, 0.0);
        let brush = td_geom::Brush::from_aabb(&Aabb::new(min, min + DVec3::splat(32.0)), "dev/grey").unwrap();
        state.doc.edit("Create Brush", |m, _| ops::create_brush(m, parent, brush))
    }

    fn mesh_at(state: &mut EditorState, x: f64) -> (NodeId, usize) {
        let parent = state.insert_parent();
        let min = DVec3::new(x, 11.0, -5.0);
        let mesh = td_geom::Mesh::from_brush(&td_geom::Brush::from_aabb(&Aabb::new(min, min + DVec3::new(24.0, 40.0, 8.0)), "dev/grey").unwrap());
        let n = mesh.faces.len();
        (state.doc.edit("Create Mesh", |m, _| m.insert(parent, td_doc::NodeKind::Mesh(mesh))), n)
    }

    #[test]
    fn select_brush_faces_swaps_brushes_and_meshes_for_their_faces() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let (a, b, c) = (brush_at(&mut state, 96.0), brush_at(&mut state, -160.0), brush_at(&mut state, 400.0));
        let (m, mesh_faces) = mesh_at(&mut state, 224.0);

        execute(&mut state, Action::SelectBrushFaces, &ctx);
        assert!(state.status_failed(), "nothing selected");
        assert!(state.doc.selection.is_empty());

        state.doc.select(|_, s| {
            s.select_node(a);
            s.select_node(b);
            s.select_node(m);
        });
        execute(&mut state, Action::SelectBrushFaces, &ctx);
        let mut want: std::collections::BTreeSet<(NodeId, usize)> = (0..6).map(|f| (a, f)).chain((0..6).map(|f| (b, f))).collect();
        want.extend((0..mesh_faces).map(|f| (m, f)));
        assert!(state.doc.selection.nodes.is_empty());
        assert_eq!(state.doc.selection.faces, want);
        assert!(!state.status_failed());

        // A face already selected on another brush stays.
        state.doc.select(|_, s| {
            s.clear();
            s.select_face(c, 2);
            s.nodes.insert(a);
        });
        execute(&mut state, Action::SelectBrushFaces, &ctx);
        let want: std::collections::BTreeSet<(NodeId, usize)> = (0..6).map(|f| (a, f)).chain([(c, 2)]).collect();
        assert!(state.doc.selection.nodes.is_empty());
        assert_eq!(state.doc.selection.faces, want);
    }

    type FaceSet = std::collections::BTreeSet<(NodeId, usize)>;

    fn all_faces(ids: &[(NodeId, usize)]) -> FaceSet {
        ids.iter().flat_map(|(id, n)| (0..*n).map(move |f| (*id, f))).collect()
    }

    fn select_all_state(preset: &str, tool: ToolKind) -> EditorState {
        let mut state = EditorState::new(Default::default());
        state.prefs.keymap_preset = preset.into();
        state.tool = tool;
        state
    }

    #[test]
    fn select_all_picks_objects_and_clears_faces_except_in_the_hammer_texture_tool() {
        let ctx = egui::Context::default();
        for preset in PRESETS {
            for tool in [ToolKind::Select, ToolKind::Texture, ToolKind::Vertex] {
                let mut state = select_all_state(preset, tool);
                let (a, b) = (brush_at(&mut state, 96.0), brush_at(&mut state, -160.0));
                let (m, _) = mesh_at(&mut state, 224.0);
                state.doc.select(|_, s| s.select_face(b, 4));
                execute(&mut state, Action::SelectAll, &ctx);
                let what = format!("{preset} {tool:?}");
                if preset == "hammer" && tool == ToolKind::Texture {
                    assert!(state.doc.selection.nodes.is_empty(), "{what}");
                    assert_eq!(state.doc.selection.faces, all_faces(&[(b, 6)]), "{what}: the faces of the brush that owns the selected face");
                } else {
                    assert_eq!(state.doc.selection.nodes, [a, b, m].into(), "{what}");
                    assert!(state.doc.selection.faces.is_empty(), "{what}: faces clear");
                    assert_eq!(state.tool, tool, "{what}");
                }
            }
        }
    }

    #[test]
    fn only_the_hammer_preset_binds_mouse_look() {
        let preset = |p: &str| Prefs { keymap_preset: p.into(), ..Default::default() };
        let bound = |prefs: &Prefs| shortcuts(prefs).into_iter().filter(|(_, a)| *a == Action::ToggleMouseLook).map(|(s, _)| s).collect::<Vec<_>>();
        assert_eq!(bound(&preset("hammer")), [sc(NONE, Key::Z)]);
        assert!(bound(&preset("trenchbroom")).is_empty());
        assert!(bound(&preset("blender")).is_empty());
        assert!(shortcuts(&preset("blender")).contains(&(sc(NONE, Key::Z), Action::ToggleTextured)), "Blender keeps Z for the shading");

        let mut prefs = preset("trenchbroom");
        prefs.key_overrides.insert(Action::ToggleMouseLook.binding_id(), "Alt+Z".into());
        assert_eq!(bound(&prefs), [sc(ALT, Key::Z)]);
        prefs.key_overrides.insert("NoSuchAction".into(), "Z".into());
        assert_eq!(bound(&prefs), [sc(ALT, Key::Z)]);
        assert!(shortcuts(&prefs).iter().all(|(s, _)| *s != sc(NONE, Key::Z)), "an unknown action binds nothing");
    }

    #[test]
    fn binding_plain_space_turns_the_space_camera_off() {
        for preset in PRESETS {
            assert!(!plain_space_bound(&Prefs { keymap_preset: preset.into(), ..Default::default() }), "{preset} binds plain Space");
        }

        let mut prefs = Prefs { keymap_preset: "hammer".into(), ..Default::default() };
        prefs.key_overrides.insert(Action::ToggleMaximizeView.binding_id(), "Space".into());
        assert!(plain_space_bound(&prefs));
        prefs.key_overrides.insert(Action::ToggleMaximizeView.binding_id(), "Shift+Space".into());
        assert!(!plain_space_bound(&prefs));
    }

    #[test]
    fn hammer_texture_select_all_takes_every_face_of_the_selected_brushes_and_meshes() {
        let ctx = egui::Context::default();
        let mut state = select_all_state("hammer", ToolKind::Texture);
        let (a, b, c) = (brush_at(&mut state, 96.0), brush_at(&mut state, -160.0), brush_at(&mut state, 400.0));
        let (m, mesh_faces) = mesh_at(&mut state, 224.0);
        let inner = brush_at(&mut state, 800.0);
        state.doc.select(|_, s| s.select_node(inner));
        execute(&mut state, Action::Group, &ctx);
        let group = state.doc.selection.nodes.iter().copied().next().expect("the new group is selected");
        assert_ne!(group, inner);

        state.doc.select(|_, s| {
            s.clear();
            s.select_node(a);
            s.select_node(b);
        });
        execute(&mut state, Action::SelectAll, &ctx);
        assert!(state.doc.selection.nodes.is_empty());
        assert_eq!(state.doc.selection.faces, all_faces(&[(a, 6), (b, 6)]));
        assert_eq!(state.doc.selection.faces.len(), 12);
        assert!(!state.status_failed());

        state.doc.select(|_, s| {
            s.clear();
            s.select_node(m);
        });
        execute(&mut state, Action::SelectAll, &ctx);
        assert_eq!(state.doc.selection.faces, all_faces(&[(m, mesh_faces)]), "one mesh");

        state.doc.select(|_, s| {
            s.clear();
            s.select_node(group);
        });
        execute(&mut state, Action::SelectAll, &ctx);
        assert!(state.doc.selection.faces.contains(&(inner, 0)), "a group gives the faces of its brushes");

        state.doc.select(|_, s| {
            s.clear();
            s.select_face(c, 2);
            s.select_face(a, 5);
            s.select_face(a, 1);
        });
        execute(&mut state, Action::SelectAll, &ctx);
        assert!(state.doc.selection.nodes.is_empty());
        assert_eq!(state.doc.selection.faces, all_faces(&[(a, 6), (c, 6)]), "every face of the brushes that own the selected faces");

        state.doc.select(|_, s| {
            s.clear();
            s.select_face(c, 2);
            s.select_node(b);
        });
        execute(&mut state, Action::SelectAll, &ctx);
        assert_eq!(state.doc.selection.faces, all_faces(&[(b, 6)]), "selected objects win over stale faces");
    }

    #[test]
    fn hammer_texture_select_all_is_refused_without_a_brush_or_mesh() {
        let ctx = egui::Context::default();
        let mut state = select_all_state("hammer", ToolKind::Texture);
        let a = brush_at(&mut state, 32.0);
        let parent = state.insert_parent();
        let light = state.doc.edit("Create Light", |m, _| m.insert(parent, td_doc::NodeKind::Entity(td_doc::Entity::new("light"))));
        let undo = state.doc.history.undo_labels().count();

        state.doc.select(|_, s| s.clear());
        execute(&mut state, Action::SelectAll, &ctx);
        assert!(state.status_failed(), "nothing selected");
        assert_eq!(state.status, "Select a brush or mesh first");
        assert!(state.doc.selection.is_empty());

        state.doc.select(|_, s| s.select_node(light));
        execute(&mut state, Action::SelectAll, &ctx);
        assert!(state.status_failed(), "a light has no faces");
        assert_eq!(state.doc.selection.nodes, [light].into());
        assert!(state.doc.selection.faces.is_empty());
        assert_eq!(state.doc.history.undo_labels().count(), undo);
        assert!(state.doc.map.brush(a).is_some());
    }

    #[test]
    fn select_brush_faces_does_nothing_without_a_brush_or_mesh() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let a = brush_at(&mut state, 32.0);
        let parent = state.insert_parent();
        let light = state.doc.edit("Create Light", |m, _| m.insert(parent, td_doc::NodeKind::Entity(td_doc::Entity::new("light"))));
        state.doc.select(|_, s| s.select_face(a, 3));
        execute(&mut state, Action::SelectBrushFaces, &ctx);
        assert!(state.status_failed(), "faces only");
        assert_eq!(state.doc.selection.faces, std::collections::BTreeSet::from([(a, 3)]));

        state.doc.select(|_, s| s.select_node(light));
        execute(&mut state, Action::SelectBrushFaces, &ctx);
        assert!(state.status_failed(), "a light has no faces");
        assert_eq!(state.doc.selection.nodes, std::collections::BTreeSet::from([light]));
        assert!(state.doc.selection.faces.is_empty());
    }

    #[test]
    fn a_status_about_the_selection_clears_when_the_selection_changes() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let a = brush_at(&mut state, 72.0);
        let b = brush_at(&mut state, 200.0);

        state.doc.select(|_, s| s.select_face(a, 3));
        execute(&mut state, Action::SelectInside, &ctx);
        state.expire_selection_status();
        assert_eq!(state.status, "Select Inside needs brushes selected.", "the selection it judged still stands");
        state.doc.select(|_, s| s.select_node(b));
        execute(&mut state, Action::SelectAllInMode, &ctx);
        state.expire_selection_status();
        assert_eq!(state.status, "");
        assert!(!state.status_failed());

        state.doc.select(|_, s| {
            s.clear();
            s.select_node(a);
        });
        execute(&mut state, Action::SelectBrushFaces, &ctx);
        assert_eq!(state.status, "Selected 6 faces");
        execute(&mut state, Action::Cancel, &ctx);
        assert!(state.doc.selection.faces.is_empty());
        state.expire_selection_status();
        assert_eq!(state.status, "");

        state.doc.select(|_, s| {
            s.clear();
            s.select_node(a);
        });
        execute(&mut state, Action::FaceMode, &ctx);
        assert_eq!(state.status, "Selected 6 faces");
        state.doc.select(|_, s| s.select_face(b, 0));
        state.expire_selection_status();
        assert_eq!(state.status, "");

        state.set_status("Saved");
        state.doc.select(|_, s| {
            s.clear();
            s.select_node(a);
        });
        state.expire_selection_status();
        assert_eq!(state.status, "Saved", "other news outlasts a selection change");

        state.selection_box =
            Some(crate::selection_box::SelectionBox { view: crate::camera::ViewKind::Top, a: DVec3::splat(-512.0), b: DVec3::splat(512.0), add: false });
        execute(&mut state, Action::Cancel, &ctx);
        state.expire_selection_status();
        assert_eq!(state.status, "Dropped the selection box", "the first Esc keeps the selection");
        execute(&mut state, Action::Cancel, &ctx);
        state.expire_selection_status();
        assert_eq!(state.status, "", "the second Esc drops the selection and the status about it");

        state.selection_box =
            Some(crate::selection_box::SelectionBox { view: crate::camera::ViewKind::Top, a: DVec3::splat(-512.0), b: DVec3::splat(512.0), add: false });
        crate::selection_box::confirm(&mut state);
        assert_eq!(state.status, "Selected 2 objects");
        execute(&mut state, Action::Cancel, &ctx);
        state.expire_selection_status();
        assert_eq!(state.status, "");
    }

    #[test]
    fn a_status_about_the_selection_clears_after_an_edit() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        brush_at(&mut state, 72.0);
        execute(&mut state, Action::Undo, &ctx);
        state.expire_selection_status();
        assert!(state.status.starts_with("Undo "), "{}", state.status);

        let b = brush_at(&mut state, 200.0);
        state.expire_selection_status();
        assert_eq!(state.status, "", "an edit that keeps the selection still outdates it");

        state.show_cycle_hint(msg!("2 objects under the cursor"));
        state.expire_selection_status();
        state.doc.select(|_, s| s.select_node(b));
        state.expire_selection_status();
        assert_eq!(state.status, "");

        state.set_status("Saved");
        brush_at(&mut state, 300.0);
        state.expire_selection_status();
        assert_eq!(state.status, "Saved");
    }

    #[test]
    fn the_block_tool_key_toggles_back_to_select() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        execute(&mut state, Action::SetTool(ToolKind::Block), &ctx);
        assert_eq!(state.tool, ToolKind::Block);
        assert_eq!(state.status, "Block tool");
        execute(&mut state, Action::SetTool(ToolKind::Block), &ctx);
        assert_eq!(state.tool, ToolKind::Select);
    }

    #[test]
    fn undo_and_tool_statuses_clear_once_they_no_longer_hold() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let a = brush_at(&mut state, 72.0);
        let b = brush_at(&mut state, 200.0);
        state.doc.select(|_, s| s.select_node(a));
        execute(&mut state, Action::Nudge(DVec3::X * 16.0), &ctx);

        execute(&mut state, Action::Undo, &ctx);
        state.expire_selection_status();
        assert_eq!(state.status, "Undo Move");
        state.doc.select(|_, s| s.select_node(b));
        state.expire_selection_status();
        assert_eq!(state.status, "", "the undo is old news once the selection moves on");

        execute(&mut state, Action::SetTool(ToolKind::Texture), &ctx);
        state.expire_selection_status();
        assert_eq!(state.status, "Texture tool");
        execute(&mut state, Action::Cancel, &ctx);
        execute(&mut state, Action::Cancel, &ctx);
        assert_eq!(state.tool, ToolKind::Select);
        state.expire_selection_status();
        assert_eq!(state.status, "", "the tool it named is gone");
    }

    #[test]
    fn a_failure_clears_once_a_later_edit_lands() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let a = brush_at(&mut state, 72.0);
        state.doc.select(|_, s| s.select_node(a));
        state.fail_status("Nothing to paste");
        state.expire_selection_status();
        state.doc.select(|_, s| s.clear());
        state.expire_selection_status();
        assert_eq!(state.status, "Nothing to paste", "a selection change is no edit");

        state.doc.select(|_, s| s.select_node(a));
        execute(&mut state, Action::Nudge(DVec3::X * 16.0), &ctx);
        state.fail_status("Nothing to paste");
        state.expire_selection_status();
        assert_eq!(state.status, "Nothing to paste", "the edit came before the failure");
        state.doc.edit("drag", |m, s| ops::translate_selection(m, s, DVec3::X * 16.0, ops::EditOptions::default()));
        state.expire_selection_status();
        assert_eq!(state.status, "", "an edit after it moves on");
        assert!(!state.status_failed());
        assert!(state.status_log().back().is_some_and(|l| l.failed), "the bell still lists it");

        state.fail_status("Nothing to paste");
        state.expire_selection_status();
        state.doc.undo();
        state.expire_selection_status();
        assert_eq!(state.status, "", "so does an undo");
    }

    fn box_at(state: &mut EditorState, min: DVec3, size: DVec3) -> NodeId {
        let parent = state.insert_parent();
        let brush = td_geom::Brush::from_aabb(&Aabb::new(min, min + size), "dev/grey").unwrap();
        state.doc.edit("Create Brush", |m, _| ops::create_brush(m, parent, brush))
    }

    #[test]
    fn select_touching_and_inside_are_refused_without_brushes() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let a = brush_at(&mut state, 72.0);
        let parent = state.insert_parent();
        let light = state.doc.edit("Create Light", |m, _| m.insert(parent, td_doc::NodeKind::Entity(td_doc::Entity::new("light"))));
        state.doc.mark_saved();
        let steps = state.doc.history.undo_labels().count();
        let nodes_before = state.doc.map.nodes.len();
        for (action, text) in
            [(Action::SelectTouching, "Select Touching needs brushes selected."), (Action::SelectInside, "Select Inside needs brushes selected.")]
        {
            state.doc.select(|_, s| s.clear());
            execute(&mut state, action.clone(), &ctx);
            assert!(state.status_failed(), "{action:?} with nothing selected");
            assert_eq!(state.status, text);

            state.doc.select(|_, s| s.select_face(a, 3));
            execute(&mut state, action.clone(), &ctx);
            assert!(state.status_failed(), "{action:?} with faces only");
            assert_eq!(state.status, text);
            assert_eq!(state.doc.selection.faces, std::collections::BTreeSet::from([(a, 3)]));
            assert!(state.doc.selection.nodes.is_empty());

            state.doc.select(|_, s| s.select_node(light));
            execute(&mut state, action.clone(), &ctx);
            assert!(state.status_failed(), "{action:?} with an entity only");
            assert_eq!(state.status, text);
            assert_eq!(state.doc.selection.nodes, std::collections::BTreeSet::from([light]));

            assert!(!state.doc.is_modified(), "{action:?} marked the map modified");
            assert_eq!(state.doc.history.undo_labels().count(), steps, "{action:?} added an undo step");
            assert_eq!(state.doc.map.nodes.len(), nodes_before, "{action:?} changed the map");
        }

        let empty = box_at(&mut state, DVec3::new(900.0, -40.0, 24.0), DVec3::new(64.0, 48.0, 80.0));
        state.doc.select(|_, s| s.select_node(empty));
        execute(&mut state, Action::SelectInside, &ctx);
        assert_eq!((state.status_failed(), state.status.as_str()), (false, "Nothing inside, deleted 1 selecting brush"), "the refusal does not linger");
        assert!(!state.doc.map.contains(empty));

        let pair = [0.0, 300.0].map(|x| box_at(&mut state, DVec3::new(900.0 + x, -40.0, 24.0), DVec3::new(64.0, 48.0, 80.0)));
        state.doc.select(|_, s| s.nodes.extend(pair));
        execute(&mut state, Action::SelectTouching, &ctx);
        assert_eq!(state.status, "Nothing touching, deleted 2 selecting brushes");
    }

    #[test]
    fn select_inside_takes_what_lies_in_one_or_two_selected_brushes() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let big = DVec3::new(96.0, 48.0, 48.0);
        let stencil_a = box_at(&mut state, DVec3::new(-200.0, -8.0, -8.0), big);
        let stencil_b = box_at(&mut state, DVec3::new(300.0, -8.0, -8.0), big);
        let in_a = brush_at(&mut state, -168.0);
        let in_b = brush_at(&mut state, 340.0);
        let straddling = brush_at(&mut state, -110.0);

        state.doc.select(|_, s| s.select_node(stencil_a));
        execute(&mut state, Action::SelectInside, &ctx);
        assert!(!state.status_failed(), "{}", state.status);
        assert_eq!(state.doc.selection.nodes, std::collections::BTreeSet::from([in_a]), "one brush");
        assert_eq!(state.status, "Selected 1 object");
        assert!(!state.doc.map.contains(stencil_a));
        assert!(state.doc.map.contains(straddling));

        let stencil_c = box_at(&mut state, DVec3::new(-200.0, -8.0, -8.0), big);
        state.doc.select(|_, s| {
            s.clear();
            s.nodes.extend([stencil_c, stencil_b]);
        });
        execute(&mut state, Action::SelectInside, &ctx);
        assert_eq!(state.doc.selection.nodes, std::collections::BTreeSet::from([in_a, in_b]), "two brushes");
        assert_eq!(state.status, "Selected 2 objects");
        assert!(!state.doc.map.contains(stencil_b) && !state.doc.map.contains(stencil_c));
        assert!(state.doc.map.contains(straddling));
    }

    #[test]
    fn select_touching_takes_what_one_or_two_selected_brushes_touch() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let stencil_a = box_at(&mut state, DVec3::new(-200.0, -8.0, -8.0), DVec3::new(96.0, 48.0, 48.0));
        let stencil_b = box_at(&mut state, DVec3::new(300.0, -8.0, -8.0), DVec3::new(96.0, 48.0, 48.0));
        let inner = brush_at(&mut state, -168.0);
        let straddling = brush_at(&mut state, -110.0);
        let near_b = brush_at(&mut state, 380.0);
        let far = brush_at(&mut state, 1000.0);

        state.doc.select(|_, s| s.select_node(stencil_a));
        execute(&mut state, Action::SelectTouching, &ctx);
        assert_eq!(state.doc.selection.nodes, std::collections::BTreeSet::from([inner, straddling]), "one brush");
        assert!(!state.doc.map.contains(stencil_a));

        let stencil_c = box_at(&mut state, DVec3::new(-200.0, -8.0, -8.0), DVec3::new(96.0, 48.0, 48.0));
        state.doc.select(|_, s| {
            s.clear();
            s.nodes.extend([stencil_c, stencil_b]);
        });
        execute(&mut state, Action::SelectTouching, &ctx);
        assert_eq!(state.doc.selection.nodes, std::collections::BTreeSet::from([inner, straddling, near_b]), "two brushes");
        assert!(state.doc.map.contains(far));
    }

    #[test]
    fn undoing_a_new_layer_keeps_objects_on_a_real_layer() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        execute(&mut state, Action::AddLayer, &ctx);
        let layer = state.current_layer;
        execute(&mut state, Action::Undo, &ctx);
        assert_eq!(state.current_layer, state.doc.map.default_layer());

        // The removed layer's id comes back as the next node, it must not become a parent.
        let first = brush_at(&mut state, 0.0);
        assert_eq!(first, layer);
        let second = brush_at(&mut state, 64.0);
        let map = &state.doc.map;
        assert_eq!(map.get(second).unwrap().parent, Some(map.default_layer()));
        execute(&mut state, Action::Redo, &ctx);
        assert!(state.doc.map.layers.contains(&state.current_layer));

        state.open_groups.push(first);
        execute(&mut state, Action::SelectNone, &ctx);
        assert!(state.open_groups.is_empty(), "a brush is not an open group");
    }

    #[test]
    fn cutting_the_current_layer_falls_back_to_the_default_layer() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        execute(&mut state, Action::AddLayer, &ctx);
        let layer = state.current_layer;
        brush_at(&mut state, 0.0);
        state.doc.select(|_, s| s.select_node(layer));
        execute(&mut state, Action::Cut, &ctx);
        assert!(!state.doc.map.contains(layer));
        assert_eq!(state.current_layer, state.doc.map.default_layer(), "cutting the current layer falls back like delete");
    }

    #[test]
    fn failed_and_empty_commands_record_nothing() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        brush_at(&mut state, 0.0);
        execute(&mut state, Action::Undo, &ctx);
        state.doc.mark_saved();
        let steps = state.doc.history.undo_labels().count();
        for action in [
            Action::Group,
            Action::CsgMerge,
            Action::CsgIntersect,
            Action::JoinMeshes,
            Action::CreateBrushEntity("func_door".into()),
            Action::SelectTouching,
            Action::SelectInside,
            Action::DuplicateLinked,
            Action::MirrorLinked { axis: 0, gap: 0.0 },
            Action::SetMirrorGap { axis: None, gap: 8.0 },
            Action::MirrorAgain,
            Action::Paste("not a map".into()),
        ] {
            execute(&mut state, action.clone(), &ctx);
            assert!(!state.doc.is_modified(), "{action:?} marked the map modified");
            assert_eq!(state.doc.history.undo_labels().count(), steps, "{action:?} added an undo step");
            assert!(state.doc.history.can_redo(), "{action:?} dropped the redo step");
        }
    }

    #[test]
    fn align_and_distribute_that_move_nothing_record_nothing() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let ids = [0.0, 64.0, 128.0].map(|x| brush_at(&mut state, x));
        state.doc.select(|_, s| s.nodes.extend(ids));
        state.doc.mark_saved();
        let steps = state.doc.history.undo_labels().count();
        for action in [Action::Align { axis: 1, to: ops::AlignTo::Min }, Action::Distribute { axis: 0 }] {
            execute(&mut state, action.clone(), &ctx);
            assert!(state.status_failed(), "{action:?}: {}", state.status);
            assert!(!state.doc.is_modified(), "{action:?} marked the map modified");
            assert_eq!(state.doc.history.undo_labels().count(), steps, "{action:?} added an undo step");
        }

        execute(&mut state, Action::Align { axis: 0, to: ops::AlignTo::Max }, &ctx);
        assert_eq!(state.doc.history.undo_labels().count(), steps + 1, "an align that moves two objects is one step");
    }

    #[test]
    fn drop_to_floor_lands_on_the_brush_below_and_records_nothing_when_resting() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let floor = brush_at(&mut state, 0.0);
        let crate_id = brush_at(&mut state, 0.0);
        state.doc.edit("Move", |m, _| {
            let mut sel = td_doc::Selection::default();
            sel.select_node(crate_id);
            ops::translate_selection(m, &sel, DVec3::new(8.0, 100.0, 0.0), Default::default())
        });
        state.doc.select(|_, s| s.select_node(crate_id));
        let steps = state.doc.history.undo_labels().count();
        execute(&mut state, Action::DropToFloor, &ctx);
        assert!(!state.status_failed(), "{}", state.status);
        assert_eq!(state.doc.map.bounds_of([crate_id]).min.y, state.doc.map.bounds_of([floor]).max.y);
        assert_eq!(state.doc.history.undo_labels().count(), steps + 1);

        execute(&mut state, Action::DropToFloor, &ctx);
        assert!(state.status_failed(), "a resting object has nowhere to fall");
        assert_eq!(state.doc.history.undo_labels().count(), steps + 1);
    }

    #[test]
    fn snap_to_wall_slides_to_the_brush_beside_it_and_records_nothing_when_touching() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let wall = brush_at(&mut state, 0.0);
        let crate_id = brush_at(&mut state, 0.0);
        state.doc.edit("Move", |m, _| {
            let mut sel = td_doc::Selection::default();
            sel.select_node(crate_id);
            ops::translate_selection(m, &sel, DVec3::new(200.0, 8.0, 4.0), Default::default())
        });
        state.doc.select(|_, s| s.select_node(crate_id));
        let steps = state.doc.history.undo_labels().count();
        execute(&mut state, Action::SnapToWall, &ctx);
        assert!(!state.status_failed(), "{}", state.status);
        assert_eq!(state.doc.map.bounds_of([crate_id]).min.x, state.doc.map.bounds_of([wall]).max.x);
        assert_eq!(state.doc.history.undo_labels().count(), steps + 1);

        execute(&mut state, Action::SnapToWall, &ctx);
        assert!(state.status_failed(), "a touching object has nowhere to slide");
        assert_eq!(state.doc.history.undo_labels().count(), steps + 1);
    }

    #[test]
    fn duplicate_linked_is_one_undo_step_and_paste_lands_at_the_cursor() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let brush = brush_at(&mut state, 0.0);
        state.doc.select(|_, s| s.select_node(brush));
        let steps = state.doc.history.undo_labels().count();
        execute(&mut state, Action::DuplicateLinked, &ctx);
        assert_eq!(state.doc.history.undo_labels().count(), steps + 1);
        assert_eq!(state.doc.map.nodes.values().filter(|n| matches!(n.kind, td_doc::NodeKind::Group(_))).count(), 2);

        let text = format::nodes_to_string(&state.doc.map, &[brush]);
        state.cursor_world = Some(DVec3::new(512.0, 0.0, 512.0));
        execute(&mut state, Action::Paste(text), &ctx);
        assert_eq!(state.doc.history.undo_labels().next(), Some("Paste"));
        let b = state.doc.map.bounds_of(state.doc.selection.nodes.iter().copied());
        assert_eq!(b.center().x, 512.0);
        execute(&mut state, Action::Undo, &ctx);
        assert_eq!(state.doc.map.brushes().count(), 2, "one undo takes the paste and its move back");
    }

    fn slanted_brush(state: &mut EditorState) -> NodeId {
        let points = [
            DVec3::new(8.0, 2.0, -4.0),
            DVec3::new(40.0, 2.0, -4.0),
            DVec3::new(8.0, 2.0, 20.0),
            DVec3::new(40.0, 2.0, 20.0),
            DVec3::new(8.0, 30.0, -4.0),
            DVec3::new(8.0, 34.0, 20.0),
            DVec3::new(40.0, 14.0, -4.0),
            DVec3::new(40.0, 18.0, 20.0),
        ];
        let brush = td_geom::Brush::from_points(&points, &[], "wall").unwrap();
        let parent = state.insert_parent();
        state.doc.edit("Create Brush", |m, _| ops::create_brush(m, parent, brush))
    }

    #[test]
    fn flip_and_rotate_refuse_without_objects_and_edit_with_one() {
        let ctx = egui::Context::default();
        let cases = [(Action::Flip { axis: 2 }, "Select objects to flip"), (Action::Rotate { axis: 1, degrees: 90.0 }, "Select objects to rotate")];
        for (action, hint) in cases {
            let mut state = EditorState::new(Default::default());
            let brush = slanted_brush(&mut state);
            let other = brush_at(&mut state, 200.0);
            let before = state.doc.map.brush(brush).cloned();
            let steps = state.doc.history.undo_labels().count();

            state.doc.selection.clear();
            execute(&mut state, action.clone(), &ctx);
            assert_eq!(state.doc.history.undo_labels().count(), steps, "{action:?} with nothing selected made an undo step");
            assert_eq!((state.status.as_str(), state.status_failed()), (hint, true));

            state.doc.selection.select_face(brush, 1);
            state.doc.selection.select_face(other, 3);
            state.status.clear();
            execute(&mut state, action.clone(), &ctx);
            assert_eq!(state.doc.history.undo_labels().count(), steps, "{action:?} with only faces selected made an undo step");
            assert_eq!(state.status, hint);
            assert_eq!(state.doc.map.brush(brush).cloned(), before);

            state.doc.selection.select_node(brush);
            execute(&mut state, action.clone(), &ctx);
            assert_eq!(state.doc.history.undo_labels().count(), steps + 1, "{action:?} with a brush selected is one step");
            assert_ne!(state.doc.map.brush(brush).cloned(), before);
        }
    }

    #[test]
    fn flip_keeps_bounds_whose_center_falls_between_grid_lines() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let parent = state.insert_parent();
        let mut slab = |y0: f64, y1: f64| {
            let brush = td_geom::Brush::from_aabb(&Aabb::new(DVec3::new(0.0, y0, 0.0), DVec3::new(64.0, y1, 64.0)), "dev/grey").unwrap();
            state.doc.edit("Create Brush", |m, _| ops::create_brush(m, parent, brush))
        };
        let (platform, railing) = (slab(80.0, 96.0), slab(96.0, 128.0));
        let span = |state: &EditorState, id: NodeId| {
            let b = state.doc.map.bounds_of([id]);
            (b.min.y, b.max.y)
        };
        state.grid = 16.0;
        assert!(state.snap);
        state.doc.selection.select_node(platform);
        state.doc.selection.select_node(railing);
        execute(&mut state, Action::Flip { axis: 1 }, &ctx);
        assert_eq!((span(&state, platform), span(&state, railing)), ((112.0, 128.0), (80.0, 112.0)), "mirrored about 104, half a grid cell");
    }

    #[test]
    fn four_quarter_turns_return_a_selection_whose_center_is_off_the_grid() {
        let ctx = egui::Context::default();
        let boxes: [&[[f64; 4]]; 3] = [&[[0.0, 48.0, 0.0, 48.0], [64.0, 80.0, 0.0, 32.0]], &[[0.0, 48.0, 0.0, 32.0]], &[[-48.0, -16.0, 16.0, 80.0]]];
        for (case, spans) in boxes.into_iter().enumerate() {
            for degrees in [90.0, -90.0] {
                let mut state = EditorState::new(Default::default());
                state.grid = 16.0;
                assert!(state.snap);
                let parent = state.insert_parent();
                let ids: Vec<NodeId> = spans
                    .iter()
                    .map(|[x0, x1, z0, z1]| {
                        let brush = td_geom::Brush::from_aabb(&Aabb::new(DVec3::new(*x0, 0.0, *z0), DVec3::new(*x1, 16.0, *z1)), "dev/grey").unwrap();
                        state.doc.edit("Create Brush", |m, _| ops::create_brush(m, parent, brush))
                    })
                    .collect();
                for id in &ids {
                    state.doc.selection.select_node(*id);
                }

                let start = state.doc.map.bounds_of(ids.iter().copied());
                for step in 1..=4 {
                    execute(&mut state, Action::Rotate { axis: 1, degrees }, &ctx);
                    let now = state.doc.map.bounds_of(ids.iter().copied());
                    for p in [now.min, now.max] {
                        assert!(p.x % 16.0 == 0.0 && p.z % 16.0 == 0.0, "case {case} {degrees}, step {step}: {now:?} left the grid");
                    }

                    if step == 4 {
                        assert_eq!(now, start, "case {case} {degrees}");
                    }
                }
            }
        }
    }

    fn sorted(points: impl IntoIterator<Item = DVec3>) -> Vec<[i64; 3]> {
        let mut out: Vec<[i64; 3]> = points.into_iter().map(|p| [p.x, p.y, p.z].map(|v| (v * 1000.0).round() as i64)).collect();
        out.sort();
        out
    }

    #[test]
    fn mirror_linked_puts_the_copy_across_the_plane_each_choice_picks() {
        use td_doc::symmetry::{PlaneAt, PlaneChoice};
        let ctx = egui::Context::default();
        let bounds = [(8.0, 40.0), (2.0, 34.0), (-4.0, 20.0)];
        for axis in 0..3 {
            let (min, max) = bounds[axis];
            let typed = 71.5;
            let cases = [(PlaneAt::Center, (min + max) / 2.0), (PlaneAt::Max, max), (PlaneAt::Min, min), (PlaneAt::World, 0.0), (PlaneAt::Custom, typed)];
            for (at, plane) in cases {
                let mut state = EditorState::new(Default::default());
                let brush = slanted_brush(&mut state);
                let source = state.doc.map.brush(brush).unwrap().vertices.clone();
                state.doc.select(|_, s| s.select_node(brush));
                state.mirror_plane = PlaneChoice { at, custom: typed };
                let steps = state.doc.history.undo_labels().count();
                execute(&mut state, Action::MirrorLinked { axis, gap: 0.0 }, &ctx);
                let case = format!("axis {axis} {at:?}");
                assert!(!state.status_failed(), "{case}: {}", state.status);
                assert_eq!(state.doc.history.undo_labels().count(), steps + 1, "{case}: wrapping and mirroring are one step");
                assert_eq!(state.doc.history.undo_labels().next(), Some("Mirror Linked"), "{case}");

                let groups: Vec<_> = state
                    .doc
                    .map
                    .nodes
                    .iter()
                    .filter_map(|(id, n)| match &n.kind {
                        td_doc::NodeKind::Group(g) if g.name == "Mirrored" => Some((*id, g.link_id)),
                        _ => None,
                    })
                    .collect();
                assert_eq!(groups.len(), 2, "{case}: a loose brush is wrapped in Mirrored and copied");
                assert!(groups[0].1.is_some() && groups[0].1 == groups[1].1, "{case}: both halves share a link set");
                let copy = state.doc.selection.nodes.iter().copied().find(|id| groups.iter().any(|g| g.0 == *id)).expect("the copy is selected");
                assert_eq!(state.doc.selection.nodes.len(), 1, "{case}");
                let copied = state.doc.map.descendants(copy).into_iter().find_map(|id| state.doc.map.brush(id)).unwrap();
                let mut expected: Vec<DVec3> = source.clone();
                for v in &mut expected {
                    v[axis] = 2.0 * plane - v[axis];
                }

                assert_eq!(sorted(copied.vertices.iter().copied()), sorted(expected), "{case}");
                let at_text = crate::gizmos::fmt_num(plane);
                assert!(
                    state.status.contains(&format!("1 mirrored copy across the mirror plane {} = {at_text}.", axis_name(axis))),
                    "{case}: {}",
                    state.status
                );
            }
        }
    }

    #[test]
    fn mirror_linked_gap_moves_the_copy_further_and_clamps_at_the_width() {
        let ctx = egui::Context::default();
        for (gap, plane) in [(0.0, 40.0), (16.0, 48.0), (-10.0, 35.0), (-32.0, 24.0), (-500.0, 24.0)] {
            let mut state = EditorState::new(Default::default());
            let brush = slanted_brush(&mut state);
            let source = state.doc.map.brush(brush).unwrap().vertices.clone();
            state.doc.select(|_, s| s.select_node(brush));
            execute(&mut state, Action::MirrorLinked { axis: 0, gap }, &ctx);
            assert!(!state.status_failed(), "gap {gap}: {}", state.status);
            assert_eq!(state.doc.map.brush(brush).unwrap().vertices, source, "gap {gap}: the original stays");
            let copy = state.doc.map.nodes.iter().filter_map(|(id, _)| state.doc.map.brush(*id).map(|b| (*id, b))).find(|(id, _)| *id != brush).unwrap().1;
            let mut expected = source.clone();
            for v in &mut expected {
                v.x = 2.0 * plane - v.x;
            }

            assert_eq!(sorted(copy.vertices.iter().copied()), sorted(expected), "gap {gap}");
            assert!(state.status.contains(&format!("X = {}.", crate::gizmos::fmt_num(plane))), "gap {gap}: {}", state.status);
        }
    }

    #[test]
    fn mirror_linked_copies_a_selected_group_without_wrapping_it_again() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let brush = slanted_brush(&mut state);
        state.doc.select(|_, s| s.select_node(brush));
        execute(&mut state, Action::Group, &ctx);
        let groups = |state: &EditorState| state.doc.map.nodes.values().filter(|n| matches!(n.kind, td_doc::NodeKind::Group(_))).count();
        let before = groups(&state);
        execute(&mut state, Action::MirrorLinked { axis: 0, gap: 0.0 }, &ctx);
        assert_eq!(groups(&state), before + 1, "only the copy is new");
        assert_eq!(state.doc.map.brushes().count(), 2);
    }

    #[test]
    fn mirror_linked_wraps_loose_objects_beside_a_selected_group() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let grouped = slanted_brush(&mut state);
        state.doc.select(|_, s| s.select_node(grouped));
        execute(&mut state, Action::Group, &ctx);
        let group = state.doc.map.get(grouped).unwrap().parent.unwrap();
        let loose = slanted_brush(&mut state);
        state.doc.select(|_, s| {
            s.clear();
            s.nodes.extend([group, loose]);
        });
        let steps = state.doc.history.undo_labels().count();
        execute(&mut state, Action::MirrorLinked { axis: 0, gap: 0.0 }, &ctx);

        assert!(!state.status_failed(), "{}", state.status);
        assert_eq!(state.doc.history.undo_labels().count(), steps + 1);
        let wrapper = state.doc.map.get(loose).unwrap().parent.unwrap();
        assert!(matches!(&state.doc.map.get(wrapper).unwrap().kind, td_doc::NodeKind::Group(g) if g.name == "Mirrored"));
        assert_eq!(state.doc.map.get(grouped).unwrap().parent, Some(group), "the selected group is not wrapped again");
        assert_eq!(state.doc.map.brushes().count(), 4, "both the group and the loose box got a mirrored copy");
        assert_eq!(state.doc.selection.nodes.len(), 2, "the two copies are selected");
        assert!(state.status.starts_with("Made 2 mirrored copies across the mirror plane X"), "{}", state.status);
        let mirrored = |id: NodeId| td_doc::mirror::partners(&state.doc.map, id).len();
        assert_eq!((mirrored(group), mirrored(wrapper)), (1, 1));
    }

    #[test]
    fn mirror_linked_with_nothing_selected_fails_without_an_undo_step() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        slanted_brush(&mut state);
        state.doc.select(|_, s| s.clear());
        state.doc.mark_saved();
        let steps = state.doc.history.undo_labels().count();
        execute(&mut state, Action::MirrorLinked { axis: 1, gap: 0.0 }, &ctx);
        assert!(state.status_failed(), "{}", state.status);
        assert!(!state.doc.is_modified());
        assert_eq!(state.doc.history.undo_labels().count(), steps);
        assert!(state.doc.map.nodes.values().all(|n| !matches!(n.kind, td_doc::NodeKind::Group(_))), "no stray Mirrored group is left behind");
    }

    #[test]
    fn a_nudge_across_both_halves_fails_without_an_undo_step() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let brush = slanted_brush(&mut state);
        state.doc.select(|_, s| s.select_node(brush));
        execute(&mut state, Action::MirrorLinked { axis: 0, gap: 0.0 }, &ctx);
        let half = state.doc.map.get(brush).unwrap().parent.unwrap();
        let copy = td_doc::mirror::partners(&state.doc.map, half)[0].0;
        let other = state.doc.map.get(copy).unwrap().children[0];
        state.doc.select(|_, s| {
            s.clear();
            s.nodes.extend([brush, other]);
        });
        let (nodes, steps) = (state.doc.map.nodes.clone(), state.doc.history.undo_labels().count());

        execute(&mut state, Action::Nudge(DVec3::new(16.0, 0.0, -16.0)), &ctx);
        assert!(state.status_failed(), "{}", state.status);
        assert!(state.status.starts_with("Linked copies would end up different"), "{}", state.status);
        assert!(state.doc.map.nodes == nodes, "nothing moved");
        assert_eq!(state.doc.history.undo_labels().count(), steps, "no undo step");
        assert_eq!(state.doc.selection.nodes.len(), 2, "the selection stays");

        state.doc.select(|_, s| {
            s.nodes.remove(&other);
        });
        execute(&mut state, Action::Nudge(DVec3::new(16.0, 0.0, -16.0)), &ctx);
        assert_eq!(state.doc.history.undo_labels().count(), steps + 1, "a nudge inside one half goes through");
        assert!(state.doc.map.nodes != nodes);
        assert!(!state.doc.take_link_conflict(), "the refusal was reported once");
    }

    fn offset_box(state: &mut EditorState) -> NodeId {
        let parent = state.insert_parent();
        let brush = td_geom::Brush::from_aabb(&Aabb::new(DVec3::new(8.0, 2.0, -4.0), DVec3::new(40.0, 34.0, 20.0)), "wall").unwrap();
        state.doc.edit("Create Brush", |m, _| ops::create_brush(m, parent, brush))
    }

    #[test]
    fn apply_mirror_joins_the_halves_in_one_undo_step() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let half = offset_box(&mut state);
        state.doc.select(|_, s| s.select_node(half));
        execute(&mut state, Action::MirrorLinked { axis: 0, gap: 0.0 }, &ctx);
        assert_eq!(state.doc.map.brushes().count(), 2);
        let steps = state.doc.history.undo_labels().count();

        execute(&mut state, Action::ApplyMirror { distance: 0.5 }, &ctx);
        assert!(!state.status_failed(), "{}", state.status);
        assert_eq!(state.status, "Applied the mirror, 1 piece now spans both halves");
        assert_eq!(state.doc.history.undo_labels().count(), steps + 1);
        assert_eq!(state.doc.history.undo_labels().next(), Some("Apply Mirror"));
        let brushes: Vec<_> = state.doc.map.brushes().map(|(id, b)| (id, b.bounds())).collect();
        assert_eq!(brushes.len(), 1);
        assert_eq!((brushes[0].1.min, brushes[0].1.max), (DVec3::new(8.0, 2.0, -4.0), DVec3::new(72.0, 34.0, 20.0)));
        assert_eq!(state.replaced.len(), 2, "the removed brush and the removed group are reported");
        assert!(state.replaced.values().all(|v| v.len() == 1), "each removed node maps to the one that took its place");
        assert!(state.replaced.values().any(|v| v == &[brushes[0].0]));
        let applied = state.applied_mirror.as_ref().unwrap();
        assert_eq!((applied.groups.len(), applied.joined, applied.welded), (1, 1, 0));
        assert!(state.doc.map.nodes.values().all(|n| !matches!(&n.kind, td_doc::NodeKind::Group(g) if g.link_id.is_some())), "the survivor is unlinked");
        assert!(td_doc::mirror::selection_planes(&state.doc.map, &state.doc.selection).is_empty());

        state.doc.undo();
        assert_eq!(state.doc.map.brushes().count(), 2, "one undo restores both halves");
        assert_eq!(td_doc::mirror::selection_planes(&state.doc.map, &state.doc.selection).len(), 1);
    }

    #[test]
    fn apply_mirror_refuses_a_selection_that_is_not_mirrored_without_an_undo_step() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let loose = offset_box(&mut state);
        state.doc.select(|_, s| s.select_node(loose));
        state.doc.mark_saved();
        let steps = state.doc.history.undo_labels().count();
        let before = state.doc.map.nodes.clone();
        execute(&mut state, Action::ApplyMirror { distance: 0.5 }, &ctx);
        assert!(state.status_failed());
        assert_eq!(state.status, "Select one half of a mirrored pair to apply the mirror");
        assert!(!state.doc.is_modified());
        assert_eq!(state.doc.history.undo_labels().count(), steps);
        assert!(state.doc.map.nodes == before);
        assert!(state.applied_mirror.is_none());
    }

    #[test]
    fn apply_mirror_needs_the_halves_within_the_distance() {
        use td_doc::symmetry::{PlaneAt, PlaneChoice};
        let ctx = egui::Context::default();
        for (distance, meets) in [(0.5, false), (0.75, false), (1.49, false), (1.5, true), (16.0, true)] {
            let mut state = EditorState::new(Default::default());
            let half = offset_box(&mut state);
            state.doc.select(|_, s| s.select_node(half));
            state.mirror_plane = PlaneChoice { at: PlaneAt::Custom, custom: 40.75 };
            execute(&mut state, Action::MirrorLinked { axis: 0, gap: 0.0 }, &ctx);
            state.doc.mark_saved();
            let steps = state.doc.history.undo_labels().count();
            let before = state.doc.map.nodes.clone();
            execute(&mut state, Action::ApplyMirror { distance }, &ctx);
            let case = format!("distance {distance}: {}", state.status);
            assert_eq!(!state.status_failed(), meets, "{case}");
            if meets {
                assert_eq!(state.doc.history.undo_labels().count(), steps + 1, "{case}");
                assert_eq!(state.doc.map.brushes().count(), 2, "{case}: a gap keeps the boxes apart");
                assert!(state.status.contains("do not form one convex brush"), "{case}");
            } else {
                assert_eq!(state.status, "The mirrored halves do not meet. Separate Linked Groups keeps them as plain copies", "{case}");
                assert_eq!(state.doc.history.undo_labels().count(), steps, "{case}");
                assert!(state.doc.map.nodes == before, "{case}");
            }
        }
    }

    #[test]
    fn set_mirror_gap_moves_both_halves_and_keeps_the_plane() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let brush = slanted_brush(&mut state);
        state.doc.select(|_, s| s.select_node(brush));
        execute(&mut state, Action::MirrorLinked { axis: 0, gap: 0.0 }, &ctx);
        let steps = state.doc.history.undo_labels().count();
        let plane = |state: &EditorState| td_doc::mirror::selection_planes(&state.doc.map, &state.doc.selection).remove(0);
        for (gap, expected) in [(24.0, 24.0), (0.0, 0.0), (-10.0, -10.0), (-32.0, -32.0), (-500.0, -32.0)] {
            execute(&mut state, Action::SetMirrorGap { axis: Some(0), gap }, &ctx);
            assert!(!state.status_failed(), "gap {gap}: {}", state.status);
            let m = plane(&state);
            assert_eq!((td_doc::mirror::gap(&state.doc.map, &m), m.plane.at), (expected, 40.0), "gap {gap}");
            assert!(state.status.contains(&format!("to {} units", crate::gizmos::fmt_num(expected))), "gap {gap}: {}", state.status);
        }

        assert_eq!(state.doc.history.undo_labels().count(), steps + 4, "-500 clamps to the -32 already set and moves nothing");
        assert_eq!(state.doc.history.undo_labels().next(), Some("Set Mirror Gap"));
        let nodes = state.doc.map.nodes.clone();
        execute(&mut state, Action::SetMirrorGap { axis: None, gap: -32.0 }, &ctx);
        assert!(!state.status_failed() && state.status.contains(&format!("to {} units", crate::gizmos::fmt_num(-32.0))), "{}", state.status);
        assert!(state.doc.map.nodes == nodes && state.doc.history.undo_labels().count() == steps + 4, "the same gap again adds no undo step");
    }

    #[test]
    fn mirror_pairs_keep_the_gap_until_the_map_or_the_selection_changes() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let brush = slanted_brush(&mut state);
        state.doc.select(|_, s| s.select_node(brush));
        execute(&mut state, Action::MirrorLinked { axis: 0, gap: 0.0 }, &ctx);
        let shown = |state: &EditorState| {
            let (planes, gaps, _) = state.mirror_pairs();
            let direct: Vec<f64> = planes.iter().map(|m| td_doc::mirror::gap(&state.doc.map, m)).collect();
            assert_eq!(gaps, direct, "the cached gaps match a fresh walk");
            gaps
        };
        assert_eq!(shown(&state), [0.0]);
        for gap in [24.0, -10.0, 7.5] {
            execute(&mut state, Action::SetMirrorGap { axis: Some(0), gap }, &ctx);
            assert_eq!(shown(&state), [gap], "a gap change refreshes the cache");
        }

        let (half, partner) = {
            let m = &state.mirror_pairs().0[0];
            (m.group, m.partner)
        };
        state.doc.select(|_, s| s.select_node(partner));
        assert_eq!(shown(&state), [7.5], "the other half selected shows the same gap");
        state.doc.select(|_, s| s.clear());
        assert!(shown(&state).is_empty(), "nothing selected has no plane to show");
        state.doc.select(|_, s| s.select_node(half));
        assert_eq!(shown(&state), [7.5]);
    }

    #[test]
    fn set_mirror_gap_without_a_mirrored_half_fails_without_an_undo_step() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let brush = slanted_brush(&mut state);
        state.doc.select(|_, s| s.select_node(brush));
        execute(&mut state, Action::MirrorLinked { axis: 0, gap: 0.0 }, &ctx);
        let steps = state.doc.history.undo_labels().count();
        let nodes = state.doc.map.nodes.clone();
        execute(&mut state, Action::SetMirrorGap { axis: Some(2), gap: 9.0 }, &ctx);
        assert!(state.status_failed(), "the pair has a plane on X only");
        assert!(state.doc.map.nodes == nodes && state.doc.history.undo_labels().count() == steps);
        let plain = slanted_brush(&mut state);
        state.doc.select(|_, s| {
            s.clear();
            s.select_node(plain);
        });
        let before_plain = (state.doc.history.undo_labels().count(), state.doc.map.nodes.clone());
        execute(&mut state, Action::SetMirrorGap { axis: None, gap: 9.0 }, &ctx);
        assert!(state.status_failed(), "a brush with no partner has no plane");
        assert_eq!((state.doc.history.undo_labels().count(), state.doc.map.nodes.clone()), before_plain);
        assert_eq!(before_plain.0, steps + 1, "only the brush insert was added since");
    }

    #[test]
    fn mirror_again_puts_the_partner_back_and_says_how_far() {
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let brush = slanted_brush(&mut state);
        state.doc.select(|_, s| s.select_node(brush));
        execute(&mut state, Action::MirrorLinked { axis: 0, gap: 0.0 }, &ctx);
        execute(&mut state, Action::MirrorAgain, &ctx);
        assert!(state.status_failed(), "a pair on its plane has nothing to fix: {}", state.status);
        assert!(state.mirrored_again.is_none());
        state.doc.edit("move", |m, s| ops::translate_selection(m, s, DVec3::new(0.0, 0.0, 12.0), ops::EditOptions::default()));
        assert!(td_doc::mirror::selection_planes(&state.doc.map, &state.doc.selection).is_empty());
        let steps = state.doc.history.undo_labels().count();
        execute(&mut state, Action::MirrorAgain, &ctx);
        assert!(!state.status_failed(), "{}", state.status);
        assert!(state.status.contains("12 units") && state.status.contains("X = 40"), "{}", state.status);
        let (moved, distance, plane) = state.mirrored_again.unwrap();
        assert_eq!((moved, distance, plane.axis, plane.at), (1, 12.0, 0, 40.0));
        assert_eq!(state.doc.history.undo_labels().count(), steps + 1);
        assert_eq!(state.doc.history.undo_labels().next(), Some("Mirror Again"));
        assert_eq!(td_doc::mirror::selection_planes(&state.doc.map, &state.doc.selection).len(), 1);
    }

    #[test]
    fn mirror_gap_and_again_move_a_hidden_copy_and_refuse_a_locked_one() {
        let ctx = egui::Context::default();
        let flag = |state: &mut EditorState, id, hidden, locked| {
            state.doc.edit("flags", |m, _| {
                ops::set_hidden(m, &[id], hidden);
                ops::set_locked(m, &[id], locked);
            });
        };
        let mut state = EditorState::new(Default::default());
        let brush = slanted_brush(&mut state);
        state.doc.select(|_, s| s.select_node(brush));
        execute(&mut state, Action::MirrorLinked { axis: 0, gap: 0.0 }, &ctx);
        state.doc.select(|_, s| {
            s.clear();
            s.select_node(brush);
        });
        let (half, copy) = (state.mirror_pairs().0[0].group, state.mirror_pairs().0[0].partner);
        let left = |state: &EditorState| state.doc.map.solid_bounds(copy).min.x;
        let start = left(&state);

        flag(&mut state, copy, true, false);
        execute(&mut state, Action::SetMirrorGap { axis: Some(0), gap: 24.0 }, &ctx);
        assert!(!state.status_failed(), "{}", state.status);
        assert_eq!(left(&state) - start, 12.0, "a hidden copy moves with its half");

        flag(&mut state, copy, false, true);
        let (nodes, steps) = (state.doc.map.nodes.clone(), state.doc.history.undo_labels().count());
        let name = state.doc.map.get(copy).unwrap().name();
        for gap in [-6.0, 48.0] {
            execute(&mut state, Action::SetMirrorGap { axis: Some(0), gap }, &ctx);
            assert!(state.status_failed() && state.status.contains(&name) && state.status.contains("locked"), "{}", state.status);
            assert!(state.doc.map.nodes == nodes && state.doc.history.undo_labels().count() == steps, "gap {gap}: nothing moves");
        }

        execute(&mut state, Action::SetMirrorGap { axis: Some(0), gap: 24.0 }, &ctx);
        assert!(!state.status_failed(), "a gap already set moves nothing and so passes: {}", state.status);

        flag(&mut state, copy, false, false);
        state.doc.select(|_, s| s.select_node(half));
        execute(&mut state, Action::SetMirrorGap { axis: Some(0), gap: 0.0 }, &ctx);
        let moved_to = left(&state);
        state.doc.edit("move", |m, s| ops::translate_selection(m, s, DVec3::new(0.0, 5.0, 12.0), ops::EditOptions::default()));

        flag(&mut state, copy, false, true);
        let (nodes, steps) = (state.doc.map.nodes.clone(), state.doc.history.undo_labels().count());
        execute(&mut state, Action::MirrorAgain, &ctx);
        assert!(state.status_failed() && state.status.contains(&name) && state.status.contains("locked"), "{}", state.status);
        assert!(state.mirrored_again.is_none());
        assert!(state.doc.map.nodes == nodes && state.doc.history.undo_labels().count() == steps, "nothing moves");

        flag(&mut state, copy, true, false);
        state.doc.select(|_, s| s.select_node(half));
        execute(&mut state, Action::MirrorAgain, &ctx);
        assert!(!state.status_failed(), "{}", state.status);
        assert_eq!(state.mirrored_again.map(|a| a.0), Some(1));
        assert_eq!(left(&state), moved_to, "the hidden copy came back across");
        assert_eq!(state.doc.map.solid_bounds(copy).min.z - state.doc.map.solid_bounds(half).min.z, 0.0);
    }

    #[test]
    fn repeat_last_mirrors_the_copy_again() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let brush = slanted_brush(&mut state);
        state.doc.select(|_, s| s.select_node(brush));
        execute(&mut state, Action::MirrorLinked { axis: 0, gap: 0.0 }, &ctx);
        execute(&mut state, Action::RepeatLast, &ctx);
        let xs: Vec<(f64, f64)> = {
            let mut v: Vec<_> = state.doc.map.brushes().map(|(_, b)| (b.bounds().min.x, b.bounds().max.x)).collect();
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            v
        };
        assert_eq!(xs, [(8.0, 40.0), (40.0, 72.0), (72.0, 104.0)], "each repeat mirrors across the newest copy's far side");
        assert_eq!(state.doc.selection.nodes.len(), 1);
    }

    #[test]
    fn paste_beside_ignores_a_stale_cursor_and_moves_one_grid_step() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let brush = brush_at(&mut state, 64.0);
        let text = format::nodes_to_string(&state.doc.map, &[brush]);
        let before = state.doc.map.bounds_of([brush]).center();
        state.cursor_world = Some(DVec3::new(-1280.0, 0.0, 900.0));
        let grid = state.grid;
        execute(&mut state, Action::PasteBeside(text), &ctx);
        assert_eq!(state.doc.history.undo_labels().next(), Some("Paste"));
        assert_eq!(state.doc.map.brushes().count(), 2);
        let pasted = state.doc.map.bounds_of(state.doc.selection.nodes.iter().copied()).center();
        assert_eq!((pasted.x - before.x, pasted.z - before.z), (grid, grid), "next to the original like Duplicate, not at the cursor");
        assert_eq!(pasted.y, before.y);
    }

    #[test]
    fn camera_bookmarks_survive_undo() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        brush_at(&mut state, 0.0);
        let bookmark = td_doc::map::CameraBookmark { position: DVec3::splat(5.0), yaw: 1.0, pitch: 0.5 };
        state.doc.map.editor.cameras.insert(3, bookmark);
        execute(&mut state, Action::Undo, &ctx);
        assert!(state.doc.map.editor.cameras.contains_key(&3));
        execute(&mut state, Action::Redo, &ctx);
        assert!(state.doc.map.editor.cameras.contains_key(&3));
    }

    #[test]
    fn restricted_mode_asks_before_godot_runs_the_project() {
        let dir = std::env::temp_dir().join(format!("td_restricted_run_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("project.godot"), "config_version=5\n").unwrap();
        std::fs::write(dir.join("main.gd"), "extends Node\n").unwrap();
        let root = crate::state::absolute(&dir);
        let mut state = EditorState::new(Default::default());
        state.load_project(&dir);
        state.link = Some(crate::live_link::LiveLink::idle());
        state.link_state = crate::live_link::LinkState {
            connected: true,
            project: Some(crate::live_link::path_key(&crate::live_link::godot_path(&root))),
            maps: [(crate::live_link::path_key(&crate::live_link::godot_path(&root.join("level.tdm"))), 1)].into(),
            ..Default::default()
        };
        state.doc.path = Some(root.join("level.tdm"));
        let ctx = egui::Context::default();
        for action in
            [Action::RunGodotProject, Action::OpenGodotEditor, Action::FocusGodot, Action::BuildInGodot, Action::ToggleLiveMode, Action::ToggleWalkable]
        {
            state.trust_request = None;
            execute(&mut state, action.clone(), &ctx);
            assert_eq!(state.status, crate::trust::BLOCKED, "{action:?}");
            assert!(state.status_failed());
            assert_eq!(state.trust_request, Some(crate::state::TrustRequest::Run(root.clone(), action.clone())), "the person is asked");
        }

        assert!(state.link.as_ref().unwrap().take_requests().is_empty(), "Godot was not asked to build or show anything");
        assert!(!state.prefs.live_mode && !state.walkable.on);
        state.prefs.live_mode = true;
        assert!(!state.live_active(), "live edits stay home while the project is restricted");
        execute(&mut state, Action::ToggleLiveMode, &ctx);
        assert!(!state.prefs.live_mode, "turning live mode off needs no trust");

        state.trust_project(&root, false);
        state.prefs.live_mode = true;
        assert!(state.live_active());
        execute(&mut state, Action::FocusGodot, &ctx);
        assert!(matches!(state.link.as_ref().unwrap().take_requests()[..], [crate::live_link::Request::Focus]));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn live_mode_needs_the_live_link() {
        let mut state = EditorState::new(Default::default());
        state.prefs.live_link = false;
        execute(&mut state, Action::ToggleLiveMode, &egui::Context::default());
        assert!(!state.prefs.live_mode);
        assert_eq!(state.status, LIVE_LINK_OFF);
    }

    #[test]
    fn model_props_never_reference_files_outside_the_project() {
        let mut state = EditorState::new(Default::default());
        let outside = std::env::temp_dir().join("td_outside_model.glb");
        assert!(import_model(&mut state, &outside, ModelImport::Prop, DVec3::ZERO).is_err());
        assert!(import_model(&mut state, &outside, ModelImport::Brushes, DVec3::ZERO).is_err());
        assert_eq!(state.doc.map.entity_count(), 0);
    }

    /// A Godot project with nothing in it but `project.godot`, like one made in the Godot project manager.
    fn fresh_project(name: &str) -> (EditorState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("td_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("project.godot"), "config_version=5\n").unwrap();
        let mut state = EditorState::new(Default::default());
        state.game.project_root = Some(dir.clone());
        (state, dir)
    }

    /// Copies the demo project's nature folder into the project, as the content wizard's download does.
    fn add_nature_pack(dir: &std::path::Path) {
        fn copy(from: &std::path::Path, to: &std::path::Path) {
            std::fs::create_dir_all(to).unwrap();
            for entry in std::fs::read_dir(from).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    copy(&path, &to.join(path.file_name().unwrap()));
                } else if path.extension().is_none_or(|e| e != "import") {
                    std::fs::copy(&path, to.join(path.file_name().unwrap())).unwrap();
                }
            }
        }

        copy(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../godot/trenchdot/nature"), &dir.join("trenchdot/nature"));
    }

    #[test]
    fn a_blockbench_preset_adds_only_the_models_it_lacks() {
        let (mut state, dir) = fresh_project("preset_rocks");
        let nature = dir.join("trenchdot/nature");
        std::fs::create_dir_all(&nature).unwrap();
        std::fs::write(nature.join("rock.bbmodel"), td_formats::nature::all()[0].1.as_str()).unwrap();
        execute(&mut state, Action::ScatterPreset("rocks".into()), &egui::Context::default());
        assert_eq!(state.doc.map.scatters().count(), 1);
        assert!(state.status.ends_with("its 3 missing models were added to res://trenchdot/nature"), "{}", state.status);
        let mut files: Vec<String> = std::fs::read_dir(&nature).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        files.sort();
        assert_eq!(files, ["boulder.bbmodel", "boulder_mossy.bbmodel", "rock.bbmodel", "rock_flat.bbmodel"], "nothing the preset does not use");
        assert_eq!(std::fs::read_to_string(nature.join("rock.bbmodel")).unwrap(), td_formats::nature::all()[0].1, "a file already there is kept");
        let names: Vec<&str> = state.model_library.entries.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"nature/boulder"), "the Models panel lists them right away: {names:?}");

        execute(&mut state, Action::ScatterPreset("rocks".into()), &egui::Context::default());
        assert!(state.status.ends_with("on its own layer"), "{}", state.status);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_pack_preset_asks_for_the_download_instead_of_pointing_at_missing_models() {
        let (mut state, dir) = fresh_project("preset_forest");
        execute(&mut state, Action::ScatterPreset("forest".into()), &egui::Context::default());
        assert_eq!(state.doc.map.scatters().count(), 0);
        assert!(state.status.contains("Add Content to Project"), "{}", state.status);
        assert!(matches!(&state.content_request, Some(crate::state::ContentRequest::NaturePack(why)) if why.contains("forest")));
        assert!(!dir.join("trenchdot").exists(), "nothing is written");
        state.content_request = None;
        assert_eq!(state.prefs.scatter.preset, "forest", "the template painting starts a set from");
        assert!(crate::scatter_tool::active_or_new_set(&mut state).is_some(), "painting without a set falls back to the built-in trees");
        assert_eq!(state.prefs.scatter.preset, crate::scatter_tool::FALLBACK_PRESET);
        assert!(state.status.contains("needs the nature pack") && state.content_request.is_none(), "{}", state.status);
        assert_eq!(state.doc.map.scatters().count(), 1);

        add_nature_pack(&dir);
        state.content_request = None;
        for preset in td_doc::scatter::PRESETS {
            execute(&mut state, Action::ScatterPreset(preset.to_string()), &egui::Context::default());
            for item in td_doc::scatter::preset(preset).unwrap().1 {
                let path = dir.join(item.source.trim_start_matches("res://"));
                let model = state.models.get(&path, 32.0).unwrap_or_else(|| panic!("{preset}: {} does not load", item.source));
                let textured = |p: &crate::models::ModelPart| model.textures.iter().any(|(k, img, _)| *k == p.material && img.width() > 4);
                assert!(model.parts.iter().all(textured), "{preset}: {} draws without its texture", item.source);
            }
        }

        assert_eq!(state.doc.map.scatters().count(), td_doc::scatter::PRESETS.len() + 1);
        assert_eq!(state.content_request, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn placed_models_keep_their_textures_in_a_fresh_project() {
        let (mut state, dir) = fresh_project("place_textures");
        add_nature_pack(&dir);
        let game = state.game.clone();
        state.model_library.rescan(&game);
        assert!(state.game.texture_root().is_some_and(|t| !t.exists()), "a fresh project has no texture folder");
        let nature = dir.join("trenchdot/nature");
        let materials = |state: &EditorState| -> Vec<String> {
            let mesh = state.doc.selection.nodes.iter().find_map(|id| state.doc.map.mesh(*id)).expect("the model is placed and selected");
            let mut names: Vec<String> = mesh.faces.iter().map(|f| f.data.material.clone()).collect();
            names.sort();
            names.dedup();
            names
        };

        let placed = place_model_mesh(&mut state, &nature.join("oak.bbmodel"), DVec3::ZERO).unwrap().en;
        assert!(!placed.contains("Open a Godot project"), "{placed}");
        assert_eq!(materials(&state), ["models/nature/oak/tex0"], "not the grey placeholder");
        for (file, folder) in [("trees/oak.glb", "models/nature/trees/oak/"), ("bushes/fern_clump.glb", "models/nature/bushes/fern_clump/")] {
            place_model_mesh(&mut state, &nature.join(file), DVec3::ZERO).unwrap();
            let names = materials(&state);
            assert!(names.iter().all(|m| m.starts_with(folder) && state.materials.find(m).is_some()), "{file}: {names:?}");
        }

        let small = state.materials.load_image("models/nature/oak/tex0").unwrap();
        assert_eq!(small.width(), 64, "the glTF oak did not overwrite the Blockbench oak's texture");

        // Godot draws the placed mesh like the model: grass cards cut out and pixel sharp, not black squares.
        place_model_mesh(&mut state, &nature.join("grass_tall.bbmodel"), DVec3::ZERO).unwrap();
        let grass = state.materials.info("models/nature/grass_tall/tex0").expect("a material resource next to the image");
        assert_eq!(grass.transparency, td_formats::godot_material::Transparency::Scissor(0.5));
        assert_eq!(grass.nearest, Some(true));
        assert_eq!(grass.albedo_texture.as_deref(), Some("res://textures/models/nature/grass_tall/tex0.png"));
        assert_eq!(materials(&state), ["models/nature/grass_tall/tex0"]);
        let oak: Vec<_> = ["models/nature/trees/oak/tex0", "models/nature/trees/oak/tex1", "models/nature/trees/oak/tex2"]
            .into_iter()
            .filter_map(|m| state.materials.info(m).map(|i| (i.transparency, i.nearest)))
            .collect();
        assert!(oak.iter().any(|(t, _)| matches!(t, td_formats::godot_material::Transparency::Scissor(_))), "the oak's leaf cards are cut out: {oak:?}");
        assert!(oak.iter().all(|(_, nearest)| *nearest != Some(true)), "photo textures stay smooth");
        import_model(&mut state, &nature.join("pine.bbmodel"), ModelImport::Mesh, DVec3::ZERO).unwrap();
        assert_eq!(materials(&state), ["models/nature/pine/pine_0"]);
        assert!(state.materials.load_image("models/nature/pine/pine_0").is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bridge_faces_fills_the_gap_between_two_platforms() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let layer = state.doc.map.default_layer();
        let add = |state: &mut EditorState, min: DVec3, max: DVec3| {
            let b = td_geom::Brush::from_aabb(&Aabb::new(min, max), "dev/grey").unwrap();
            state.doc.edit("add", |m, _| m.insert(layer, td_doc::NodeKind::Brush(b)))
        };
        let low = add(&mut state, DVec3::ZERO, DVec3::new(64.0, 16.0, 64.0));
        let high = add(&mut state, DVec3::new(128.0, 0.0, 0.0), DVec3::new(192.0, 64.0, 64.0));
        let top = |state: &EditorState, id| state.doc.map.brush(id).unwrap().faces.iter().position(|f| f.plane.normal.y > 0.99).unwrap();

        state.doc.selection.faces.insert((low, top(&state, low)));
        execute(&mut state, Action::BridgeFaces, &ctx);
        assert!(state.status.starts_with("Select two faces"), "{}", state.status);

        state.doc.selection.faces.insert((high, top(&state, high)));
        execute(&mut state, Action::BridgeFaces, &ctx);
        let ramp = *state.doc.selection.nodes.iter().next().expect("the ramp is selected");
        assert!(state.doc.selection.faces.is_empty());
        let bounds = state.doc.map.brush(ramp).unwrap().bounds();
        assert!(bounds.min.distance(DVec3::new(0.0, 16.0, 0.0)) < 1e-6 && bounds.max.distance(DVec3::new(192.0, 64.0, 64.0)) < 1e-6, "{bounds:?}");
        assert_eq!(state.doc.map.get(ramp).and_then(|n| n.parent), Some(layer));
    }

    #[test]
    fn csg_that_changes_nothing_says_why_and_keeps_the_selection() {
        let mut state = EditorState::new(Default::default());
        let ctx = egui::Context::default();
        let layer = state.doc.map.default_layer();
        let add = |state: &mut EditorState, min: f64, max: f64| {
            let b = td_geom::Brush::from_aabb(&Aabb::new(DVec3::splat(min), DVec3::splat(max)), "dev/grey").unwrap();
            state.doc.edit("add", |m, _| m.insert(layer, td_doc::NodeKind::Brush(b)))
        };
        let (wall, ceiling) = (add(&mut state, 0.0, 64.0), add(&mut state, 200.0, 264.0));
        execute(&mut state, Action::CsgSubtract, &ctx);
        assert!(state.status.starts_with("Select the box to cut out"), "{}", state.status);

        // Like a refocus click that picked the ceiling instead of the door cutter.
        state.doc.select(|_, s| s.select_node(ceiling));
        let steps = state.doc.history.undo_labels().count();
        execute(&mut state, Action::CsgSubtract, &ctx);
        assert!(state.status.starts_with(&format!("Nothing to cut, the selected brush{} overlaps no other brush", ceiling.0)), "{}", state.status);
        assert!(state.doc.map.contains(ceiling) && state.doc.map.contains(wall), "the brush is not deleted");
        assert_eq!(state.doc.history.undo_labels().count(), steps, "no undo step");
        assert!(state.doc.selection.nodes.contains(&ceiling));

        state.hollow_thickness = 40.0;
        execute(&mut state, Action::CsgHollow, &ctx);
        assert!(state.status.starts_with("Nothing to hollow"), "{}", state.status);
        assert_eq!(state.doc.history.undo_labels().count(), steps);
    }

    /// The face materials of the selected mesh, sorted.
    fn placed_materials(state: &EditorState) -> Vec<String> {
        let mesh = state.doc.selection.nodes.iter().find_map(|id| state.doc.map.mesh(*id)).expect("the model is placed and selected");
        let mut names: Vec<String> = mesh.faces.iter().map(|f| f.data.material.clone()).collect();
        names.sort();
        names.dedup();
        names
    }

    /// A Blockbench model of the demo project's nature pack.
    fn nature_model(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../godot/trenchdot/nature").join(format!("{name}.bbmodel"))
    }

    #[test]
    fn placing_a_model_never_overwrites_files_in_the_project() {
        let (mut state, dir) = fresh_project("place_keeps_files");
        let models = dir.join("models");
        std::fs::create_dir_all(&models).unwrap();
        std::fs::copy(nature_model("grass_tall"), models.join("rock.bbmodel")).unwrap();
        let gltf = crate::models::emissive_gltf(&models);
        std::fs::rename(&gltf, models.join("rock.gltf")).unwrap();
        state.model_library.rescan(&state.game);

        place_model_mesh(&mut state, &models.join("rock.bbmodel"), DVec3::ZERO).unwrap();
        assert_eq!(placed_materials(&state), ["models/rock/tex0"]);
        let tex = dir.join("textures/models/rock");
        let (png, tres) = (std::fs::read(tex.join("tex0.png")).unwrap(), tex.join("tex0.tres"));
        let tuned = format!("{}metallic_specular = 0.0\n", std::fs::read_to_string(&tres).unwrap());
        std::fs::write(&tres, &tuned).unwrap();
        place_model_mesh(&mut state, &models.join("rock.bbmodel"), DVec3::ZERO).unwrap();
        assert_eq!(placed_materials(&state), ["models/rock/tex0"], "placed again it uses the same textures");
        assert_eq!(std::fs::read_to_string(&tres).unwrap(), tuned, "a material tuned in Godot is kept");

        // rock.gltf shares the name in the Models panel, its textures get their own folder.
        place_model_mesh(&mut state, &models.join("rock.gltf"), DVec3::ZERO).unwrap();
        assert!(placed_materials(&state).iter().all(|m| m.starts_with("models/rock_2/")), "{:?}", placed_materials(&state));
        assert_eq!(std::fs::read(tex.join("tex0.png")).unwrap(), png, "the Blockbench rock's texture is untouched");

        // So do two models of the same file name imported from elsewhere, here with a texture of the same name too.
        for (i, source) in ["oak", "pine"].into_iter().enumerate() {
            let outside = dir.with_file_name(format!("td_place_outside_{i}_{}", std::process::id()));
            std::fs::create_dir_all(&outside).unwrap();
            let mut bb: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(nature_model(source)).unwrap()).unwrap();
            bb["textures"][0]["name"] = "bark.png".into();
            std::fs::write(outside.join("tree.bbmodel"), bb.to_string()).unwrap();
            import_model(&mut state, &outside.join("tree.bbmodel"), ModelImport::Mesh, DVec3::ZERO).unwrap();
            let _ = std::fs::remove_dir_all(outside);
        }

        assert_eq!(placed_materials(&state), ["models/tree_2/bark_0"]);
        let oak = std::fs::read(dir.join("textures/models/tree/bark_0.png")).unwrap();
        assert_ne!(std::fs::read(dir.join("textures/models/tree_2/bark_0.png")).unwrap(), oak, "the first tree keeps its bark");
        assert!(std::fs::read_dir(&tex).unwrap().all(|f| !f.unwrap().file_name().to_string_lossy().ends_with(".tmp")), "no temporary files are left");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn placing_again_compares_pixels_not_file_bytes() {
        use image::ImageEncoder;
        let (mut state, dir) = fresh_project("place_same_pixels");
        let models = dir.join("models");
        std::fs::create_dir_all(&models).unwrap();
        std::fs::copy(nature_model("grass_tall"), models.join("tuft.bbmodel")).unwrap();
        state.model_library.rescan(&state.game);
        place_model_mesh(&mut state, &models.join("tuft.bbmodel"), DVec3::ZERO).unwrap();
        assert_eq!(placed_materials(&state), ["models/tuft/tex0"]);

        // Saved again by another program: other bytes, the same pixels.
        let png = dir.join("textures/models/tuft/tex0.png");
        let img = image::open(&png).unwrap().to_rgba8();
        let mut resaved = Vec::new();
        let encoder =
            image::codecs::png::PngEncoder::new_with_quality(&mut resaved, image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Paeth);
        encoder.write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8).unwrap();
        assert_ne!(resaved, std::fs::read(&png).unwrap());
        std::fs::write(&png, &resaved).unwrap();
        place_model_mesh(&mut state, &models.join("tuft.bbmodel"), DVec3::ZERO).unwrap();
        assert_eq!(placed_materials(&state), ["models/tuft/tex0"], "the same pixels are the same texture");

        // Painted over, it no longer shows the model, so the next placement gets copies of its own.
        let mut retouched = img.clone();
        retouched.put_pixel(0, 0, image::Rgba([255, 0, 255, 255]));
        retouched.save(&png).unwrap();
        place_model_mesh(&mut state, &models.join("tuft.bbmodel"), DVec3::ZERO).unwrap();
        assert_eq!(placed_materials(&state), ["models/tuft_2/tex0"]);
        assert_eq!(image::open(&png).unwrap().to_rgba8(), retouched, "the retouched texture is kept");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_placed_model_keeps_its_glow_in_godot() {
        let (mut state, dir) = fresh_project("place_glow");
        let gltf = crate::models::emissive_gltf(&dir);
        let status = place_model_mesh(&mut state, &gltf, DVec3::ZERO).unwrap().en;
        assert!(!status.contains("untextured"), "{status}");
        let names = placed_materials(&state);
        assert_eq!(names, ["models/glow/tex0", "models/glow/tex1", "models/glow/tex2"]);
        let lamp = state.materials.info("models/glow/tex1").expect("a material for the emissiveFactor");
        assert!(lamp.is_emissive() && lamp.emission_texture.is_none() && lamp.emission_energy == 6.0, "{lamp:?}");
        let flame = state.materials.info("models/glow/tex2").expect("a material for the emissiveTexture");
        assert_eq!(flame.emission_texture.as_deref(), Some("res://textures/models/glow/tex2_emission.png"));
        assert!(state.materials.find("models/glow/tex2_emission").is_none(), "the emission map is no material of its own");
        assert!(state.materials.load_material("models/glow/tex2").is_some_and(|m| m.emission.is_some()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn placed_model_materials_follow_the_project_settings() {
        let (mut state, dir) = fresh_project("place_material_dir");
        state.game.textures.material_dir = "res://materials".into();
        place_model_mesh(&mut state, &nature_model("grass_tall"), DVec3::ZERO).unwrap();
        assert!(dir.join("materials/models/grass_tall/tex0.tres").is_file(), "TrenchDot looks for it in its material folder");
        assert!(!dir.join("textures/models/grass_tall/tex0.tres").exists());
        let grass = state.materials.info("models/grass_tall/tex0").expect("the editor finds it there too");
        assert_eq!(grass.transparency, td_formats::godot_material::Transparency::Scissor(0.5));

        // Only text resources are written, TrenchDot makes the material from its default one otherwise.
        state.game.textures.material_extension = "material".into();
        place_model_mesh(&mut state, &nature_model("fern"), DVec3::ZERO).unwrap();
        assert_eq!(placed_materials(&state), ["models/fern/tex0"]);
        assert!(dir.join("textures/models/fern/tex0.png").is_file());
        assert!(!dir.join("materials/models/fern").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_model_whose_textures_cannot_be_written_is_placed_untextured() {
        let (mut state, dir) = fresh_project("place_blocked");
        // A file where the texture folder would be stops even a user who may write anywhere.
        std::fs::write(dir.join("textures"), "").unwrap();
        let status = place_model_mesh(&mut state, &nature_model("oak"), DVec3::ZERO).unwrap().en;
        assert!(status.contains("Its textures could not be written, so it is untextured"), "{status}");
        assert_eq!(placed_materials(&state), ["dev/grey"]);
        let (_, status) = import_model(&mut state, &nature_model("pine"), ModelImport::Brushes, DVec3::ZERO).unwrap();
        let status = status.en;
        assert!(status.contains("untextured"), "{status}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn blockbench_texture_names_become_safe_file_names() {
        let (mut state, dir) = fresh_project("bb_texture_names");
        let model_dir = dir.join("art/crate");
        std::fs::create_dir_all(&model_dir).unwrap();
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([120, 80, 40, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let source = format!("data:image/png;base64,{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &png));
        let names = ["../../../evil", r"C:\evil", "con", ""];
        let faces: serde_json::Map<String, serde_json::Value> =
            ["north", "south", "east", "west"].iter().zip(0..).map(|(f, i)| (f.to_string(), serde_json::json!({ "uv": [0, 0, 2, 2], "texture": i }))).collect();
        let bb = serde_json::json!({
            "meta": { "format_version": "4.10", "model_format": "free", "box_uv": false },
            "resolution": { "width": 2, "height": 2 },
            "elements": [{ "name": "box", "type": "cube", "uuid": "a", "from": [0, 0, 0], "to": [2, 2, 2], "origin": [0, 0, 0], "faces": faces }],
            "textures": names.map(|name| serde_json::json!({ "name": name, "source": source }))
        });
        std::fs::write(model_dir.join("crate.bbmodel"), bb.to_string()).unwrap();

        import_model(&mut state, &model_dir.join("crate.bbmodel"), ModelImport::Mesh, DVec3::ZERO).unwrap();
        let mut images: Vec<String> =
            std::fs::read_dir(dir.join("textures/models/crate")).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect();
        images.retain(|f| f.ends_with(".png"));
        images.sort();
        assert_eq!(images, ["_________evil_0.png", "_con_2.png", "c__evil_1.png", "unnamed_3.png"]);
        assert!(!dir.join("evil_0.png").exists() && !dir.with_file_name("evil_0.png").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn blockbench_import_writes_only_images_from_beside_the_model() {
        let (mut state, dir) = fresh_project("bb_texture_files");
        let outside = dir.with_file_name(format!("td_bb_texture_files_outside_{}", std::process::id()));
        let model_dir = outside.join("tree");
        std::fs::create_dir_all(&model_dir).unwrap();
        let key = b"-----BEGIN OPENSSH PRIVATE KEY-----\nsecret\n";
        std::fs::write(outside.join("secret.bin"), key).unwrap();
        std::fs::write(model_dir.join("id_ed25519"), key).unwrap();
        let bark = image::RgbaImage::from_pixel(2, 2, image::Rgba([120, 80, 40, 255]));
        let mut bmp = Vec::new();
        bark.write_to(&mut std::io::Cursor::new(&mut bmp), image::ImageFormat::Bmp).unwrap();
        std::fs::write(model_dir.join("bark.png"), &bmp).unwrap();
        bark.save(model_dir.join("leaf.png")).unwrap();

        let paths = ["../secret.bin", &outside.join("art/bark.png").to_string_lossy(), "id_ed25519", r"\\host\share\leaf.png"].map(String::from);
        let faces: serde_json::Map<String, serde_json::Value> = ["north", "south", "east", "west"]
            .iter()
            .enumerate()
            .map(|(i, f)| (f.to_string(), serde_json::json!({ "uv": [0, 0, 2, 2], "texture": i })))
            .collect();
        let textures: Vec<serde_json::Value> =
            ["secret", "bark", "key", "leaf"].iter().zip(&paths).map(|(name, path)| serde_json::json!({ "name": name, "path": path })).collect();
        let bb = serde_json::json!({
            "meta": { "format_version": "4.10", "model_format": "free", "box_uv": false },
            "resolution": { "width": 2, "height": 2 },
            "elements": [{ "name": "trunk", "type": "cube", "uuid": "a", "from": [0, 0, 0], "to": [2, 2, 2], "origin": [0, 0, 0], "faces": faces }],
            "textures": textures
        });
        std::fs::write(model_dir.join("tree.bbmodel"), bb.to_string()).unwrap();

        let (_, status) = import_model(&mut state, &model_dir.join("tree.bbmodel"), ModelImport::Mesh, DVec3::ZERO).unwrap();
        let status = status.en;
        assert!(status.ends_with("Left out textures that are not images: key"), "{status}");
        let written = dir.join("textures/models/tree");
        let mut images: Vec<String> = std::fs::read_dir(&written).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect();
        images.retain(|f| f.ends_with(".png"));
        images.sort();
        assert_eq!(images, ["bark_1.png", "leaf_3.png"], "the file outside the model's folder is not read");
        let copy = std::fs::read(written.join("bark_1.png")).unwrap();
        assert!(copy.starts_with(b"\x89PNG") && copy != bmp, "written as a PNG of its pixels, not the bytes it had");
        assert_eq!(image::load_from_memory(&copy).unwrap().to_rgba8(), bark);
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(outside);
    }

    #[test]
    fn save_all_saves_every_tab_and_discard_closes_one() {
        let dir = std::env::temp_dir().join(format!("td_save_all_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut state = EditorState::new(Default::default());
        state.prefs.live_link = false;
        let ctx = egui::Context::default();
        for name in ["a.tdm", "b.tdm"] {
            state.open_tab(Document::from_map(td_doc::Map::new(), Some(dir.join(name))));
            brush_at(&mut state, 0.0);
        }

        state.switch_tab(0);
        assert_eq!(state.modified_tabs(), vec![1, 2]);
        assert!(save_all(&mut state, &ctx));
        assert!(state.modified_tabs().is_empty());
        assert_eq!(state.active_tab, 0);
        assert!(dir.join("a.tdm").exists() && dir.join("b.tdm").exists());

        state.switch_tab(2);
        brush_at(&mut state, 64.0);
        state.discard_tab();
        assert_eq!(state.tabs.len(), 1);
        assert!(state.modified_tabs().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_drop_lands_on_the_first_surface_and_alt_passes_the_roof_in_2d() {
        use crate::camera::ViewKind;
        use td_core::Ray;
        let mut state = EditorState::new(Default::default());
        let layer = state.doc.map.default_layer();
        let room = Aabb::new(DVec3::ZERO, DVec3::new(256.0, 128.0, 256.0));
        let block = |m: &mut td_doc::Map, min: DVec3, max: DVec3| {
            m.insert(layer, td_doc::NodeKind::Brush(td_geom::Brush::from_aabb(&Aabb::new(min, max), "crate").unwrap()));
        };
        state.doc.edit("room", |m, _| {
            for part in td_geom::csg::hollow(&td_geom::Brush::from_aabb(&room, "wall").unwrap(), 16.0) {
                m.insert(layer, td_doc::NodeKind::Brush(part));
            }

            block(m, DVec3::new(512.0, 0.0, 0.0), DVec3::new(576.0, 64.0, 64.0));
            let trigger = m.insert(layer, td_doc::NodeKind::Entity(td_doc::Entity::new("trigger_once")));
            let volume = Aabb::new(DVec3::new(512.0, 64.0, 0.0), DVec3::new(576.0, 256.0, 64.0));
            m.insert(trigger, td_doc::NodeKind::Brush(td_geom::Brush::from_aabb(&volume, "tools/trigger").unwrap()));
            // An upper floor over the ground floor, with nothing around them.
            block(m, DVec3::new(1024.0, 0.0, 0.0), DVec3::new(1280.0, 16.0, 256.0));
            block(m, DVec3::new(1024.0, 128.0, 0.0), DVec3::new(1280.0, 144.0, 256.0));
        });

        let down = |x: f64, z: f64| Ray::new(DVec3::new(x, 4096.0, z), -DVec3::Y);
        let (at, normal) = drop_target(&state, &down(128.0, 128.0), ViewKind::Top, false).unwrap();
        assert_eq!((at, normal), (DVec3::new(128.0, 128.0, 128.0), Some(DVec3::Y)), "on the roof, the first surface under the pointer");
        let (at, normal) = drop_target(&state, &down(128.0, 128.0), ViewKind::Top, true).unwrap();
        assert_eq!((at, normal), (DVec3::new(128.0, 16.0, 128.0), Some(DVec3::Y)), "Alt passes the roof and lands on the floor");

        let front = Ray::new(DVec3::new(128.0, 64.0, 4096.0), -DVec3::Z);
        assert_eq!(drop_target(&state, &front, ViewKind::Front, false).unwrap().0, DVec3::new(128.0, 64.0, 256.0), "on the near wall");
        let (at, normal) = drop_target(&state, &front, ViewKind::Front, true).unwrap();
        assert_eq!((at, normal), (DVec3::new(128.0, 64.0, 128.0), None), "halfway between the front and back walls");

        let (at, _) = drop_target(&state, &down(128.0, 128.0), ViewKind::Perspective, true).unwrap();
        assert_eq!(at.y, 128.0, "the 3D view drops on the surface it shows");

        for through in [false, true] {
            let (at, _) = drop_target(&state, &down(544.0, 32.0), ViewKind::Top, through).unwrap();
            assert_eq!(at.y, 64.0, "a solid block takes the drop on top, under the trigger volume around it");
        }

        let (at, _) = drop_target(&state, &down(1152.0, 128.0), ViewKind::Top, false).unwrap();
        assert_eq!(at.y, 144.0, "on the upper floor, not the one under it");
        let (at, _) = drop_target(&state, &down(1152.0, 128.0), ViewKind::Top, true).unwrap();
        assert_eq!(at.y, 16.0, "Alt reaches the floor below");
        assert!(drop_target(&state, &down(2000.0, 0.0), ViewKind::Top, false).is_none());
    }

    #[test]
    fn statuses_are_worded_in_the_editor_language_while_status_stays_english() {
        use crate::i18n::{Lang, scope, test_catalogue};
        let _cat = test_catalogue(
            Lang::De,
            r#"{ "Select one object to rename it": "Wähle ein Objekt zum Umbenennen", "Deleted {n} objects": "{n} Objekte gelöscht",
                 "Grid {grid}": "Raster {grid}", "Shading: {shade}": "Schattierung: {shade}", "Flat": "Flach" }"#,
        );
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        let _de = scope(Lang::De);
        let said = |state: &EditorState| (state.status.clone(), state.status_shown().to_string(), state.status_failed());
        let (rename, deleted) = ("Select one object to rename it", "Wähle ein Objekt zum Umbenennen");
        execute(&mut state, Action::Rename, &ctx);
        assert_eq!(said(&state), (rename.into(), deleted.into(), true), "nothing selected");

        let (a, b) = (brush_at(&mut state, 96.0), brush_at(&mut state, -160.0));
        execute(&mut state, Action::SelectAll, &ctx);
        execute(&mut state, Action::Rename, &ctx);
        assert_eq!(said(&state), (rename.into(), deleted.into(), true), "two selected");

        state.doc.select(|_, s| {
            s.clear();
            s.select_node(b);
        });
        state.status.clear();
        execute(&mut state, Action::Rename, &ctx);
        assert_eq!(state.renaming, Some(b), "exactly one selected renames it");
        assert!(state.status.is_empty());

        state.grid = 0.75;
        execute(&mut state, Action::GridUp, &ctx);
        assert_eq!(said(&state), ("Grid 1.5".into(), "Raster 1.5".into(), false));

        execute(&mut state, Action::SetShade(Shade::Flat), &ctx);
        assert_eq!(said(&state), ("Shading: Flat".into(), "Schattierung: Flach".into(), false), "a nested word is looked up on its own");

        execute(&mut state, Action::SelectAll, &ctx);
        execute(&mut state, Action::Delete, &ctx);
        assert_eq!(said(&state), ("Deleted 2 objects".into(), "2 Objekte gelöscht".into(), false));
        assert!(state.doc.map.brush(a).is_none() && state.doc.map.brush(b).is_none());

        let _en = scope(Lang::En);
        execute(&mut state, Action::GridUp, &ctx);
        assert_eq!(said(&state), ("Grid 3".into(), "Grid 3".into(), false), "English scope shows English");
    }

    #[test]
    fn joined_statuses_keep_both_texts() {
        use crate::i18n::{Lang, scope, test_catalogue};
        let _cat = test_catalogue(
            Lang::De,
            r#"{ "The game runs the scene saved in Godot, which may lack your latest map changes. Save it there first": "Das Spiel nutzt die gespeicherte Szene",
                 "Launched {exe}": "{exe} gestartet" }"#,
        );
        let mut state = EditorState::new(Default::default());
        let _de = scope(Lang::De);
        state.set_status(msg!("Launched {exe}", exe = "godot"));
        unsaved_in_godot(&mut state);
        assert_eq!(state.status, format!("Launched godot. {UNSAVED_IN_GODOT}"));
        assert_eq!(state.status_shown(), "godot gestartet. Das Spiel nutzt die gespeicherte Szene");

        state.fail_status(msg!("Nothing to cut, the selected brushes overlap no other brush"));
        unsaved_in_godot(&mut state);
        assert_eq!(state.status, "Nothing to cut, the selected brushes overlap no other brush", "a failure is left as it is");
    }

    #[test]
    fn the_displacement_refusal_names_the_face_click_of_the_keymap_preset() {
        let ctx = egui::Context::default();
        for (preset, click) in [("trenchbroom", "Shift+click"), ("hammer", "Click in the Texture tool"), ("blender", "Click (Face mode)")] {
            let mut state = EditorState::new(Default::default());
            state.prefs.keymap_preset = preset.into();
            execute(&mut state, Action::CreateDisplacement(3), &ctx);
            assert!(state.status_msg().en.contains(&format!("({click})")), "{preset}: {}", state.status_msg().en);
        }

        let _de = i18n::scope(Lang::De);
        let mut state = EditorState::new(Default::default());
        execute(&mut state, Action::CreateDisplacement(3), &ctx);
        let status = state.status_msg();
        assert!(status.en.contains("(Shift+click)"), "MCP reads English whatever the language: {}", status.en);
        assert!(status.shown.contains("Shift+Klick"), "{}", status.shown);
    }

    #[test]
    fn plus_raises_the_grid_and_the_interface_on_layouts_where_it_is_not_shift_equals() {
        for preset in PRESETS {
            let bindings = preset_bindings(preset);
            let has = |chord: KeyboardShortcut, action: Action| bindings.iter().any(|(c, a)| *c == chord && *a == action);
            assert!(has(sc(NONE, Key::Plus), Action::GridUp), "{preset}");
            assert!(has(sc(CTRL, Key::Plus), Action::UiScaleUp), "{preset}");
            assert_eq!(
                bindings.iter().find(|(_, a)| *a == Action::UiScaleUp).map(|(c, _)| *c),
                Some(sc(CTRL, Key::Equals)),
                "{preset} menus keep showing Ctrl+="
            );
        }
    }

    #[test]
    fn number_keys_set_the_grid_in_the_trenchbroom_preset() {
        let tb = preset_bindings("trenchbroom");
        for (i, key) in DIGITS.iter().enumerate() {
            assert!(tb.contains(&(sc(NONE, *key), Action::SetGrid(i as u8 + 1))), "{key:?}");
        }

        assert!(!preset_bindings("hammer").iter().any(|(_, a)| matches!(a, Action::SetGrid(_))));
        let ctx = egui::Context::default();
        let mut state = EditorState::new(Default::default());
        for (n, grid) in [(1, 1.0), (4, 8.0), (9, 256.0)] {
            execute(&mut state, Action::SetGrid(n), &ctx);
            assert_eq!(state.grid, grid);
        }

        assert_eq!(Action::SetGrid(5).label(), "Grid 16");
    }
}
