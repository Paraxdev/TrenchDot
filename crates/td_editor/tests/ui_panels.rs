//! Headless widget tests for the editor panels using egui_kittest (AccessKit based queries).

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use td_core::{Aabb, DVec3, NodeId};
use td_doc::{NodeKind, ops};
use td_editor::commands::Action;
use td_editor::panels::{self, PanelState};
use td_editor::state::{EditorState, Prefs};
use td_editor::tools::ToolKind;
use td_geom::Brush;

struct Fixture {
    state: EditorState,
    panels: PanelState,
    actions: Vec<Action>,
}

impl Fixture {
    /// A state that knows the Gameplay entities pack, like a project that installed it.
    fn new() -> Self {
        let mut state = EditorState::new(Prefs::default());
        state.game = td_formats::GameConfig::with_gameplay_pack();
        Self { state, panels: PanelState::default(), actions: Vec::new() }
    }

    fn with_light() -> (Self, td_core::NodeId) {
        let mut f = Self::new();
        let layer = f.state.doc.map.default_layer();
        let id = f.state.doc.edit("add", |m, s| {
            let id = ops::create_point_entity(m, layer, "light", DVec3::new(8.0, 16.0, 32.0));
            s.select_node(id);
            id
        });
        (f, id)
    }
}

#[test]
fn the_app_takes_the_links_to_open_and_only_opens_web_links() {
    let ctx = egui::Context::default();
    let mut state = EditorState::new(Prefs::default());
    ctx.begin_pass(Default::default());
    ctx.open_url(egui::OpenUrl::new_tab("file:///etc/passwd"));
    let urls = panels::take_open_urls(&ctx);
    assert_eq!(urls, ["file:///etc/passwd"]);
    panels::open_link(&mut state, &ctx, &urls[0]);
    let out = ctx.end_pass();
    let commands = out.platform_output.commands.clone();
    out.drop_without_applying_deltas();
    assert!(state.status.starts_with("Only web links open in the browser, file:///etc/passwd is copied"), "{}", state.status);
    assert_eq!(commands, [egui::OutputCommand::CopyText("file:///etc/passwd".into())], "nothing is left for eframe, which cannot open links");
}

#[test]
fn a_link_no_browser_opened_is_copied() {
    let ctx = egui::Context::default();
    let mut state = EditorState::new(Prefs::default());
    // What the app does each frame, returning what it copied.
    let frame = |state: &mut EditorState| {
        ctx.begin_pass(Default::default());
        panels::copy_unopened_links(state, &ctx);
        let out = ctx.end_pass();
        let commands = out.platform_output.commands.clone();
        out.drop_without_applying_deltas();
        commands
    };
    let (tx, opened) = std::sync::mpsc::channel();
    panels::open_link_with(&mut state, &ctx, "https://example.com/?a=1&b=2", move |url| {
        tx.send(url.to_string()).unwrap();
        Ok(())
    });
    assert_eq!(opened.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), "https://example.com/?a=1&b=2", "the opener gets the whole link");
    assert_eq!(state.status, "Opening https://example.com/?a=1&b=2 in your browser");
    assert!(frame(&mut state).is_empty(), "an opened link is not copied");

    // Like xdg-open exiting with 3 when it finds no browser, after it started fine.
    panels::open_link_with(&mut state, &ctx, "https://example.com/guide", |_| Err(std::io::Error::other("xdg-open exit status: 3")));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let copied = loop {
        let commands = frame(&mut state);
        if !commands.is_empty() || std::time::Instant::now() > deadline {
            break commands;
        }

        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert_eq!(copied, [egui::OutputCommand::CopyText("https://example.com/guide".into())]);
    assert_eq!(state.status, "No browser opened https://example.com/guide, the link is copied to the clipboard");
}

#[test]
fn entity_browser_selects_several_cards_and_places_them() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 1400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::entity_browser(ui, &mut f.state, &mut f.panels, &mut f.actions), Fixture::new());
    harness.run();
    harness.get_by_label("func_door").click();
    harness.run();
    assert_eq!(harness.state().panels.entity_selection, vec!["func_door".to_string()]);
    assert!(harness.state().actions.is_empty(), "a click only selects");

    harness.get_by_label("info_player_start").click_modifiers(egui::Modifiers::COMMAND);
    harness.run();
    assert_eq!(harness.state().panels.entity_selection, vec!["func_door".to_string(), "info_player_start".to_string()]);
    harness.get_by_label("func_door").click_modifiers(egui::Modifiers::COMMAND);
    harness.run();
    assert_eq!(harness.state().panels.entity_selection, vec!["info_player_start".to_string()]);
    harness.get_by_label("func_door").click_modifiers(egui::Modifiers::COMMAND);
    harness.run();

    harness.get_by_label("Place 2").click();
    harness.run();
    assert_eq!(
        harness.state().actions,
        vec![Action::PlaceEntities { classnames: vec!["info_player_start".into(), "func_door".into()], at: None, normal: None, row: DVec3::X }]
    );
}

#[test]
fn entity_browser_shift_click_selects_a_range() {
    let mut ps = PanelState::default();
    let order: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
    panels::select_entity_card(&mut ps, &order, "b".into(), egui::Modifiers::NONE);
    panels::select_entity_card(&mut ps, &order, "d".into(), egui::Modifiers::SHIFT);
    assert_eq!(ps.entity_selection, ["b", "c", "d"].map(String::from).to_vec());
    panels::select_entity_card(&mut ps, &order, "a".into(), egui::Modifiers::NONE);
    assert_eq!(ps.entity_selection, vec!["a".to_string()]);
}

#[test]
fn placing_entities_lines_them_up_and_gives_brush_entities_a_box() {
    let mut f = Fixture::new();
    f.state.snap = true;
    f.state.grid = 16.0;
    let classnames = vec!["info_player_start".to_string(), "func_door".to_string(), "light".to_string()];
    let action = Action::PlaceEntities { classnames, at: Some(DVec3::ZERO), normal: Some(DVec3::Y), row: DVec3::X };
    td_editor::commands::execute(&mut f.state, action, &egui::Context::default());
    let map = &f.state.doc.map;
    let placed: Vec<td_core::NodeId> = f.state.doc.selection.nodes.iter().copied().collect();
    assert_eq!(placed.len(), 3);
    let mut boxes: Vec<(String, Aabb)> = placed.iter().map(|id| (map.entity(*id).unwrap().classname.clone(), map.bounds(*id))).collect();
    boxes.sort_by(|a, b| a.1.center().x.total_cmp(&b.1.center().x));
    let names: Vec<&str> = boxes.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["info_player_start", "func_door", "light"]);
    let door = placed.iter().find(|id| map.entity(**id).unwrap().classname == "func_door").unwrap();
    let brush = map.get(*door).unwrap().children[0];
    let bounds = map.brush(brush).unwrap().bounds();
    assert_eq!(bounds.min.y, 0.0, "the box rests on the floor");
    assert_eq!(bounds.size(), DVec3::splat(64.0));
    assert!(boxes.windows(2).all(|w| w[0].1.max.x <= w[1].1.min.x), "no overlaps: {boxes:?}");
    assert_eq!(f.state.doc.history.undo_labels().next(), Some("Place 3 Entities"));
}

#[test]
fn outliner_reveals_an_object_picked_in_a_view() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let inner = f.state.doc.edit("add", |m, _| {
        for i in 0..300 {
            let min = DVec3::new(i as f64 * 64.0, 0.0, 0.0);
            m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(min, min + DVec3::splat(32.0)), "dev/grey").unwrap()));
        }

        let outer = m.insert(layer, NodeKind::Group(td_doc::Group::new("outer")));
        let inner = m.insert(outer, NodeKind::Group(td_doc::Group::new("inner")));
        m.insert(inner, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(8.0)), "dev/grey").unwrap()));
        inner
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 500.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    assert!(harness.query_by_label_contains("inner").is_none());

    harness.state_mut().state.outliner_reveal = Some(inner);
    harness.run();
    let row = harness.get_by_label_contains("inner").rect();
    assert!(row.min.y > 0.0 && row.max.y < 500.0, "the row is scrolled into sight, got {row:?}");
    harness.get_by_label_contains("outer");
}

#[test]
fn inspector_adds_io_output() {
    let (fixture, id) = Fixture::with_light();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), fixture);
    harness.run();
    harness.get_by_label("Properties");
    harness.get_by_label("+ Add Output").click();
    harness.run();
    let entity = harness.state().state.doc.map.entity(id).unwrap().clone();
    assert_eq!(entity.outputs.len(), 1);
    harness.get_by_label("Remove").click();
    harness.run();
    assert!(harness.state().state.doc.map.entity(id).unwrap().outputs.is_empty());
    assert!(harness.state().state.doc.history.can_undo());
}

#[test]
fn output_target_drop_down_lists_overlay_targets_sorted_and_filtered() {
    let (mut f, id) = Fixture::with_light();
    let layer = f.state.doc.map.default_layer();
    f.state.doc.edit("wire", |m, _| {
        for i in 0..30 {
            let lamp = ops::create_point_entity(m, layer, "light", DVec3::new(i as f64 * 32.0, 0.0, 0.0));
            m.entity_mut(lamp).unwrap().properties.insert("targetname".into(), format!("lamp_{:02}", i % 15));
        }

        let conn = td_doc::IoConnection { output: "on".into(), target: "COURT".into(), input: String::new(), parameter: String::new(), delay: 0.0, times: -1 };
        m.entity_mut(id).unwrap().outputs = vec![conn];
    });
    let sidecar = r#"{ "format": "trenchdot-overlay", "overlays": [{ "name": "Court", "items": [
        { "name": "Breaker", "min": [0, 0, 0], "max": [8, 8, 8], "targetnames": ["court_breaker"] },
        { "name": "Fireflies", "min": [0, 0, 0], "max": [8, 8, 8], "targetnames": ["court_fireflies"] }
    ] }] }"#;
    f.state.overlay_ghosts.items = td_editor::overlays::parse(sidecar).unwrap();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 1200.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();

    let drop_down = |harness: &Harness<'_, Fixture>, label: &str| {
        let row = harness.get_by_label(label).rect().center().y;
        harness.get_all_by_value("▾").min_by(|a, b| (a.rect().center().y - row).abs().total_cmp(&(b.rect().center().y - row).abs())).unwrap().click();
    };
    let target_drop_down = |harness: &Harness<'_, Fixture>| drop_down(harness, "target");
    target_drop_down(&harness);
    harness.run();
    assert!(harness.query_by_label_contains("lamp_").is_none(), "what was typed filters the list");
    assert!(harness.query_by_label("court_fireflies   (Godot overlay)").is_some());
    harness.get_by_label("court_breaker   (Godot overlay)").click();
    harness.run();
    assert_eq!(harness.state().state.doc.map.entity(id).unwrap().outputs[0].target, "court_breaker");

    target_drop_down(&harness);
    harness.run();
    assert_eq!(harness.get_all_by_label("lamp_03").count(), 1, "a targetname shared by several entities is listed once");
    let overlay = harness.get_by_label("court_breaker   (Godot overlay)").rect();
    let first_lamp = harness.get_by_label("lamp_00").rect();
    assert!(overlay.min.y < first_lamp.min.y, "the list is sorted by name, overlay targets are not left at the end");
    harness.key_press(egui::Key::Escape);
    harness.run();

    drop_down(&harness, "fixture");
    harness.run();
    assert_eq!(harness.get_all_by_label("lamp_03").count(), 1, "target keys list the same targets");
    harness.get_by_label("court_fireflies   (Godot overlay)").click();
    harness.run();
    assert_eq!(harness.state().state.doc.map.entity(id).unwrap().properties.get("fixture").map(String::as_str), Some("court_fireflies"));
}

#[test]
fn inspector_shows_worldspawn_without_selection() {
    let mut harness = Harness::new_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), Fixture::new());
    harness.run();
    harness.get_by_label("Map (worldspawn)");
}

#[test]
fn help_lines_are_short_and_the_preference_hides_them() {
    let line = "Nothing selected, these settings apply to the whole map";
    let mut harness = Harness::new_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), Fixture::new());
    harness.run();
    assert!(harness.query_by_label(line).is_some());
    harness.state_mut().state.prefs.help_text = false;
    harness.run();
    assert!(harness.query_by_label(line).is_none(), "hidden for people who know their way around");
    harness.get_by_label("Map (worldspawn)");

    let line = "Drag a card into a view, or double click it";
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::entity_browser(ui, &mut f.state, &mut f.panels, &mut f.actions), Fixture::new());
    harness.run();
    assert!(harness.query_by_label(line).is_some());
    harness.state_mut().state.prefs.help_text = false;
    harness.run();
    assert!(harness.query_by_label(line).is_none());
}

#[test]
fn face_inspector_reset_is_undoable() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let brush = Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "dev/grey").unwrap();
    let id = f.state.doc.edit("add", |m, s| {
        let id = m.insert(layer, NodeKind::Brush(brush));
        s.select_face(id, 0);
        id
    });
    f.state.doc.edit("scale", |m, _| m.brush_mut(id).unwrap().faces[0].data.uv.scale = td_core::DVec2::new(4.0, 4.0));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Reset").click();
    harness.run();
    let face = &harness.state().state.doc.map.brush(id).unwrap().faces[0];
    assert_eq!(face.data.uv.scale, td_core::DVec2::ONE);
    assert_eq!(harness.state().state.doc.history.undo_labels().next(), Some("Reset UV"));
}

/// Two brushes and one mesh off the origin, so the face counts differ from a single cube.
fn texture_tool_fixture() -> (Fixture, [NodeId; 3]) {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let a = Brush::from_aabb(&Aabb::new(DVec3::new(10.0, -20.0, 5.0), DVec3::new(74.0, 44.0, 69.0)), "dev/grey").unwrap();
    let b = Brush::from_aabb(&Aabb::new(DVec3::new(200.0, 0.0, 0.0), DVec3::new(232.0, 96.0, 160.0)), "dev/grey").unwrap();
    let mesh = td_geom::mesh_shapes::cylinder(&Aabb::new(DVec3::new(400.0, 3.0, 9.0), DVec3::new(460.0, 70.0, 80.0)), 8, "dev/grey");
    let ids = f.state.doc.edit("add", |m, _| [m.insert(layer, NodeKind::Brush(a)), m.insert(layer, NodeKind::Brush(b)), m.insert(layer, NodeKind::Mesh(mesh))]);
    (f, ids)
}

fn inspector_harness(f: Fixture) -> Harness<'static, Fixture> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(460.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness
}

#[test]
fn the_texture_tool_shows_the_face_panel_for_the_faces_it_acts_on() {
    let (mut f, [a, b, _]) = texture_tool_fixture();
    f.state.doc.select(|_, s| {
        s.clear();
        s.select_node(a);
        s.select_node(b);
    });
    f.state.tool = ToolKind::Select;
    let mut harness = inspector_harness(f);
    assert!(harness.query_by_label("12 faces").is_none(), "the Select tool keeps the selection summary");

    harness.state_mut().state.tool = ToolKind::Texture;
    harness.run();
    harness.get_by_label("12 faces");
    assert_eq!(harness.state().state.doc.selection.nodes.len(), 2, "showing the panel does not convert the selection");
    assert!(!harness.state().state.doc.selection.has_faces());

    harness.state_mut().state.doc.select(|_, s| {
        s.clear();
        s.select_node(a);
    });
    harness.run();
    harness.get_by_label("6 faces");

    harness.state_mut().state.doc.select(|_, s| {
        s.clear();
        s.select_face(b, 3);
    });
    harness.run();
    harness.get_by_label("1 face");

    harness.state_mut().state.tool = ToolKind::Clip;
    harness.run();
    assert!(harness.query_by_label("1 face").is_some(), "selected faces show in any tool, as before");
}

#[test]
fn the_texture_tool_counts_mesh_faces_and_shows_map_settings_without_a_selection() {
    let (mut f, [_, _, mesh]) = texture_tool_fixture();
    let sides = f.state.doc.map.mesh(mesh).unwrap().faces.len();
    f.state.tool = ToolKind::Texture;
    f.state.doc.select(|_, s| {
        s.clear();
        s.select_node(mesh);
    });
    let mut harness = inspector_harness(f);
    harness.get_by_label(&format!("{sides} mesh faces"));

    harness.state_mut().state.doc.select(|_, s| s.clear());
    harness.run();
    assert!(harness.query_by_label(&format!("{sides} mesh faces")).is_none());
    assert!(harness.query_by_label("Texture Settings").is_none(), "no face panel without faces to act on");
    harness.get_by_label("Map (worldspawn)");
}

#[test]
fn face_inspector_texture_settings_apply_to_the_whole_texture() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let brush = Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "dev/grey").unwrap();
    f.state.doc.edit("add", |m, s| {
        let id = m.insert(layer, NodeKind::Brush(brush));
        s.select_face(id, 0);
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(460.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    assert!(harness.query_by_label("World").is_none(), "closed while the texture has no settings");
    harness.get_by_label("Texture Settings").click();
    harness.run();
    harness.get_by_label("World").click();
    harness.run();
    harness.get_by_label("Bake light onto it").click();
    harness.run();
    let set = harness.state().state.doc.map.texture("dev/grey");
    assert_eq!((set.projection, set.bake), (td_doc::textures::Projection::World, false));
    assert_eq!(harness.state().state.doc.history.undo_labels().next(), Some("Texture Settings"));
}

#[test]
fn face_inspector_texture_tools() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let mesh = td_geom::mesh_shapes::cylinder(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), 8, "dev/grey");
    let brush = Brush::from_aabb(&Aabb::new(DVec3::new(100.0, 0.0, 0.0), DVec3::splat(164.0)), "dev/grey").unwrap();
    let (mesh_id, brush_id) = f.state.doc.edit("add", |m, s| {
        let b = m.insert(layer, NodeKind::Brush(brush));
        let me = m.insert(layer, NodeKind::Mesh(mesh));
        s.select_face(b, 0);
        (me, b)
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(460.0, 800.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("× 2").click();
    harness.run();
    assert_eq!(harness.state().state.doc.map.brush(brush_id).unwrap().faces[0].data.uv.scale, td_core::DVec2::splat(2.0));
    harness.get_by_label("Left").click();
    harness.get_by_label("0.5").click();
    harness.run();
    assert_eq!(harness.state().actions, vec![Action::Justify(td_geom::Justify::Left), Action::TexelDensity(0.5)]);

    // Mesh faces offer the UV projections.
    harness.state_mut().actions.clear();
    harness.state_mut().state.doc.select(|_, s| {
        s.clear();
        s.select_face(mesh_id, 2);
    });
    harness.run();
    harness.get_by_label("Cylinder Y").click();
    harness.run();
    assert_eq!(harness.state().actions, vec![Action::MeshUv(td_editor::texture_ops::MeshUvKind::Cylinder(1))]);
}

#[test]
fn reference_panel_shows_code_for_the_selected_entity() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    f.state.doc.edit("add", |m, s| {
        let id = ops::create_point_entity(m, layer, "info_spawner", DVec3::ZERO);
        s.select_node(id);
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 800.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::reference(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Use from GDScript");
    harness.get_by_label("C# class").click();
    harness.run();
    harness.get_by_label("Place").click();
    harness.run();
    assert_eq!(harness.state().actions, vec![Action::CreatePointEntity { classname: "info_spawner".into(), at: None }]);
}

#[test]
fn reference_panel_opens_only_scripts() {
    let dir = std::env::temp_dir().join(format!("td_reference_open_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    std::fs::write(dir.join("project.godot"), "config_version=5\n").unwrap();
    std::fs::write(dir.join("scripts/door.gd"), "extends Node3D\n").unwrap();
    std::fs::write(dir.join("scripts/setup.bat"), "echo hi\n").unwrap();
    let mut f = Fixture::new();
    f.state.game.project_root = Some(dir.clone());
    for (class, script) in [("door_script", "res://scripts/door.gd"), ("door_program", "res://scripts/setup.bat")] {
        let def = serde_json::json!({ "classname": class, "type": "point", "script": script });
        f.state.game.entities.push(serde_json::from_value(def).unwrap());
    }

    f.panels.reference_class = "door_script".into();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 800.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::reference(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    assert_eq!(harness.query_all_by_label("Open").count(), 1, "a GDScript opens in the script editor");

    harness.state_mut().panels.reference_class = "door_program".into();
    harness.run();
    assert_eq!(harness.query_all_by_label("Open").count(), 0, "a project's game config cannot make the button run a program");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reference_list_fits_the_names_and_the_divider_drags() {
    let mut f = Fixture::new();
    f.panels.reference_class = "info_spawner".into();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::reference(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    let detail_x = |h: &Harness<Fixture>| h.get_by_label("Use from GDScript").rect().min.x;
    let auto = detail_x(&harness);
    let list_item = harness.get_all_by_label("info_spawner").map(|n| n.rect()).min_by(|a, b| a.min.x.total_cmp(&b.min.x)).unwrap();
    assert!(auto > list_item.max.x && auto < 450.0, "auto width fits the names without taking half, detail at {auto}");

    let split = egui::pos2(auto - 8.0 - 4.0, 400.0);
    harness.hover_at(split);
    harness.run();
    harness.event(egui::Event::PointerButton { pos: split, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    harness.run();
    for step in 1..=5 {
        harness.event(egui::Event::PointerMoved(split + egui::vec2(30.0 * step as f32, 0.0)));
        harness.run();
    }

    harness.event(egui::Event::PointerButton {
        pos: split + egui::vec2(150.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Default::default(),
    });
    harness.run();
    let dragged = detail_x(&harness);
    assert!((dragged - auto - 150.0).abs() < 12.0, "the divider follows the pointer, {auto} to {dragged}");
}

#[test]
fn scatter_inspector_edits_palette_and_activates() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let (kind, items) = td_doc::scatter::preset("rocks").unwrap();
    let id = f.state.doc.edit("add", |m, s| {
        let id = m.insert(layer, NodeKind::Scatter(td_doc::Scatter::new("rocks", kind, items)));
        s.select_node(id);
        id
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("foliage").click();
    harness.run();
    assert_eq!(harness.state().state.doc.map.scatter(id).unwrap().kind, td_doc::ScatterKind::Foliage);
    harness.get_by_label("Edit in Scatter Panel").click();
    harness.run();
    assert_eq!(harness.state().actions, vec![Action::ActivateScatter(id), Action::ShowScatterPanel]);
}

#[test]
fn scatter_panel_switches_models_picks_targets_and_takes_dropped_models() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let (kind, items) = td_doc::scatter::preset("rocks").unwrap();
    let first = items[0].label().to_string();
    let count = items.len();
    let id = f.state.doc.edit("add", |m, _| m.insert(layer, NodeKind::Scatter(td_doc::Scatter::new("stones", kind, items))));
    f.state.active_scatter = Some(id);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 1400.0))
        .build_ui_state(|ui, f: &mut Fixture| td_editor::scatter_panel::scatter_panel(ui, &mut f.state, &mut f.actions, None), f);
    harness.run();
    assert!(harness.query_by_label("Rename").is_some() && harness.query_by_label("Delete set").is_some(), "the active set can be renamed and deleted");
    assert!(harness.query_by_label(&first).is_some(), "each model has a card");
    assert_eq!(harness.get_all_by_label("paint").count(), count, "and a switch per card");

    harness.get_all_by_label("paint").next().unwrap().click();
    harness.run();
    let set = harness.state().state.doc.map.scatter(id).unwrap().clone();
    assert!(!set.items[0].enabled && set.items[1..].iter().all(|i| i.enabled), "the first card is switched off");

    harness.get_by_label("Pick target").click();
    harness.run();
    assert!(harness.state().state.scatter_eyedropper, "the eyedropper waits for a click in a view");
    assert_eq!(harness.state().actions, vec![Action::SetTool(td_editor::tools::ToolKind::Scatter)]);

    harness.get_by_label("Preset").click();
    harness.run();
    harness.get_by_label("grass").click();
    harness.run();
    assert_eq!(harness.state().actions.last(), Some(&Action::ScatterPreset("grass".into())));

    let f = harness.state_mut();
    td_editor::scatter_panel::drop_payload(&mut f.state, &panels::DndPayload::Model("C:/models/fir.glb".into()));
    let set = f.state.doc.map.scatter(id).unwrap();
    assert_eq!(set.items.len(), count + 1, "a model dropped on the panel joins the active set");
    assert_eq!(set.items.last().unwrap().label(), "fir");
    harness.run();
    assert!(harness.query_by_label("fir").is_some(), "and gets its own card");
}

#[test]
fn selection_summary_offers_door_wizards() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    f.state.doc.edit("add", |m, s| {
        let a = m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::new(48.0, 96.0, 8.0)), "wood").unwrap()));
        let b = m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::new(0.0, 96.0, 0.0), DVec3::new(48.0, 104.0, 8.0)), "wood").unwrap()));
        s.select_node(a);
        s.select_node(b);
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    assert!(harness.query_by_label("Hinged Door, right hinge").is_none(), "the Gameplay section starts collapsed");
    harness.get_by_label("Gameplay").click();
    harness.run();
    harness.get_by_label("Hinged Door, right hinge").click();
    harness.run();
    assert!(matches!(
        harness.state().actions.as_slice(),
        [Action::MakeDoor { kind: td_editor::entity_wizards::DoorKind::Hinged { side: td_editor::entity_wizards::HingeSide::Right, .. }, trigger: true }]
    ));
}

#[test]
fn inspector_rounds_the_position_and_keeps_the_data_when_a_field_is_left() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let min = DVec3::new(123.999878, -0.0004, 7.25);
    let id = f.state.doc.edit("add", |m, s| {
        let id = m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(min, min + DVec3::new(64.0, 32.5, 16.0)), "wood").unwrap()));
        s.select_node(id);
        id
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    let shown: Vec<_> = harness.get_all_by_role(egui::accesskit::Role::SpinButton).take(6).map(|n| n.value().unwrap_or_default()).collect();
    assert_eq!(shown, ["124", "0", "7.25", "64", "32.5", "16"]);

    let before = harness.state().state.doc.map.bounds(id);
    let steps = harness.state().state.doc.history.undo_labels().count();
    for field in [0, 1] {
        harness.get_all_by_role(egui::accesskit::Role::SpinButton).nth(field).unwrap().click();
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
    }

    let doc = &harness.state().state.doc;
    assert_eq!(doc.map.bounds(id), before, "leaving a rounded field keeps the stored position");
    assert_eq!(doc.history.undo_labels().count(), steps);
}

#[test]
fn inspector_types_the_position_and_size_of_the_selection() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let id = f.state.doc.edit("add", |m, s| {
        let id = m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::new(64.0, 32.0, 16.0)), "wood").unwrap()));
        s.select_node(id);
        id
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    // Digit by digit like a person types, nothing may change until Enter.
    let type_digits = |harness: &mut Harness<Fixture>, field: usize, text: &str| {
        harness.get_all_by_role(egui::accesskit::Role::SpinButton).nth(field).unwrap().click();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();
        let before = harness.state().state.doc.map.bounds(id);
        for c in text.chars() {
            harness.get_all_by_role(egui::accesskit::Role::SpinButton).nth(field).unwrap().type_text(&c.to_string());
            harness.run();
            assert_eq!(harness.state().state.doc.map.bounds(id), before, "typing {text} applied early");
        }
    };
    let undo_steps = |harness: &Harness<Fixture>| harness.state().state.doc.history.undo_labels().count();
    let steps = undo_steps(&harness);
    type_digits(&mut harness, 4, "128");
    harness.key_press(egui::Key::Enter);
    harness.run();
    type_digits(&mut harness, 0, "32");
    harness.key_press(egui::Key::Enter);
    harness.run();
    let doc = &harness.state().state.doc;
    assert_eq!(doc.map.bounds(id), Aabb::new(DVec3::new(32.0, 0.0, 0.0), DVec3::new(96.0, 128.0, 16.0)), "the size grows from the lowest corner");
    assert_eq!(doc.history.undo_labels().take(2).collect::<Vec<_>>(), ["Set Position", "Set Size"]);
    assert_eq!(undo_steps(&harness), steps + 2, "one undo step per typed value");

    type_digits(&mut harness, 3, "0");
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().state.doc.map.bounds(id).size(), DVec3::new(64.0, 128.0, 16.0), "Escape keeps the old size");
    assert_eq!(undo_steps(&harness), steps + 2);
}

#[test]
fn outliner_rows_tell_brushes_apart_and_outline_the_hovered_one() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let (left, right) = f.state.doc.edit("add", |m, _| {
        let left = m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::new(16.0, 128.0, 256.0)), "wall").unwrap()));
        (left, m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::new(240.0, 0.0, 0.0), DVec3::new(256.0, 128.0, 256.0)), "wall").unwrap())))
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Expand").click();
    harness.run();
    harness.get_by_label(&format!("brush{}", left.0));
    harness.get_by_label(&format!("brush{}", right.0)).hover();
    harness.run();
    assert_eq!(harness.state().state.outliner_hover, Some(right), "the views outline the hovered row's brush");
    harness.run_steps(60);
    harness.get_by_label("Size 16 x 128 x 256");
    harness.get_by_label("From 240 0 0 to 256 128 256");

    harness.get_by_role(egui::accesskit::Role::TextInput).click();
    harness.run();
    harness.get_by_role(egui::accesskit::Role::TextInput).type_text(&format!("brush{}", right.0));
    harness.run();
    harness.get_by_label(&format!("brush{}", right.0));
    assert!(harness.query_by_label(&format!("brush{}", left.0)).is_none(), "the filter matches what the rows show");
}

#[test]
fn outliner_toggles_visibility_and_adds_layers() {
    let (fixture, id) = Fixture::with_light();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), fixture);
    harness.run();
    harness.get_by_label("Add Layer").click();
    harness.run();
    assert_eq!(harness.state().actions, vec![Action::AddLayer]);

    // Expand the default layer, then hide the light through its eye button.
    harness.get_by_label("Expand").click();
    harness.run();
    harness.get_by_label_contains("light");
    let eyes: Vec<_> = harness.get_all_by_label("Visibility").collect();
    assert_eq!(eyes.len(), 2, "layer and light rows");
    eyes[1].click();
    harness.run();
    assert!(harness.state().state.doc.map.get(id).unwrap().hidden);
}

#[test]
fn outliner_shift_click_selects_a_range_and_ctrl_click_toggles() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let ids: Vec<td_core::NodeId> = f.state.doc.edit("add", |m, _| {
        (0..4)
            .map(|i| {
                let min = DVec3::new(i as f64 * 128.0, 0.0, 0.0);
                m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(min, min + DVec3::splat(64.0)), "dev/grey").unwrap()))
            })
            .collect()
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Expand").click();
    harness.run();
    let selected = |h: &Harness<Fixture>| {
        let sel = &h.state().state.doc.selection.nodes;
        ids.iter().map(|id| sel.contains(id)).collect::<Vec<_>>()
    };
    let click = |h: &mut Harness<Fixture>, i: usize, modifiers: egui::Modifiers| {
        h.get_by_label(&format!("brush{}", ids[i].0)).click_modifiers(modifiers);
        h.run();
    };

    click(&mut harness, 0, egui::Modifiers::NONE);
    click(&mut harness, 2, egui::Modifiers::SHIFT);
    assert_eq!(selected(&harness), [true, true, true, false], "Shift selects the rows from the last clicked one");
    click(&mut harness, 1, egui::Modifiers::COMMAND);
    assert_eq!(selected(&harness), [true, false, true, false], "Ctrl takes one out");
    click(&mut harness, 3, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    assert_eq!(selected(&harness), [true, true, true, true], "Ctrl+Shift adds the range from the row Ctrl clicked");
    click(&mut harness, 3, egui::Modifiers::NONE);
    assert_eq!(selected(&harness), [false, false, false, true]);
}

#[test]
fn outliner_ctrl_shift_range_leaves_out_the_children_of_a_selected_group() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let cube = |m: &mut td_doc::Map, parent, x: f64, size: f64| {
        let min = DVec3::new(x, 0.0, 0.0);
        m.insert(parent, NodeKind::Brush(Brush::from_aabb(&Aabb::new(min, min + DVec3::splat(size)), "dev/grey").unwrap()))
    };
    let (group, first, a, b) = f.state.doc.edit("add", |m, _| {
        let group = m.insert(layer, NodeKind::Group(td_doc::Group::new("crates")));
        let first = cube(m, group, 0.0, 32.0);
        cube(m, group, 64.0, 32.0);
        (group, first, cube(m, layer, 256.0, 64.0), cube(m, layer, 512.0, 64.0))
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Expand").click();
    harness.run();
    harness.get_by_label("Expand").click();
    harness.run();
    harness.get_by_label("crates").click();
    harness.run();
    harness.get_by_label(&format!("brush{}", b.0)).click_modifiers(egui::Modifiers::COMMAND);
    harness.run();
    harness.get_by_label(&format!("brush{}", first.0)).click_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    harness.run();
    let selected: Vec<_> = harness.state().state.doc.selection.nodes.iter().copied().collect();
    assert_eq!(selected, [group, a, b], "the group's children would move twice");
}

#[test]
fn outliner_renames_the_selected_object_in_its_row() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let brush = f.state.doc.edit("add", |m, s| {
        let id = m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "dev/grey").unwrap()));
        s.select_node(id);
        id
    });
    td_editor::commands::execute(&mut f.state, Action::Rename, &egui::Context::default());
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    let steps = harness.state().state.doc.history.undo_labels().count();
    let field = harness.get_all_by_role(egui::accesskit::Role::TextInput).last().unwrap().value();
    assert_eq!(field, Some(format!("brush{}", brush.0)), "F2 opens the row's name field after the filter");
    for c in ["n", "orth wall"] {
        harness.get_all_by_role(egui::accesskit::Role::TextInput).last().unwrap().type_text(c);
        harness.run();
    }

    harness.key_press(egui::Key::Enter);
    harness.run();
    let state = &harness.state().state;
    assert_eq!(state.doc.map.get(brush).unwrap().name(), "north wall", "typing replaces the whole default name");
    assert_eq!(state.doc.history.undo_labels().count(), steps + 1, "one undo step");
    assert_eq!(state.doc.history.undo_labels().next(), Some("Rename"));
    assert_eq!(state.renaming, None);
    harness.get_by_label("north wall");

    // The row menu opens the field too, and Escape leaves the name alone.
    harness.get_by_label("north wall").click_secondary();
    harness.run();
    harness.get_by_label("Rename").click();
    harness.run();
    harness.get_all_by_role(egui::accesskit::Role::TextInput).last().unwrap().type_text("cellar");
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().state.doc.map.get(brush).unwrap().name(), "north wall");
    assert_eq!(harness.state().state.doc.history.undo_labels().count(), steps + 1);
    assert_eq!(harness.state().state.renaming, None);
}

#[test]
fn renaming_a_linked_group_keeps_its_name_whole() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    f.state.doc.edit("add", |m, s| {
        let id = m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "dev/grey").unwrap()));
        s.select_node(id);
    });
    f.state.doc.edit("group", |m, s| ops::group_selection(m, s, "room", layer));
    let copy = f.state.doc.edit("link", |m, s| ops::duplicate_linked(m, s, DVec3::new(128.0, 0.0, 0.0), Default::default()))[0];
    f.state.doc.select(|_, s| {
        s.clear();
        s.select_node(copy);
    });
    td_editor::commands::execute(&mut f.state, Action::Rename, &egui::Context::default());
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    let field = harness.get_all_by_role(egui::accesskit::Role::TextInput).last().unwrap().value();
    assert_eq!(field.as_deref(), Some("room"), "the field holds the group's own name, not the (linked) note");
    harness.get_all_by_role(egui::accesskit::Role::TextInput).last().unwrap().type_text("hall");
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert_eq!(harness.state().state.doc.map.get(copy).unwrap().name(), "hall (linked)");
}

#[test]
fn a_pending_rename_stays_with_its_map() {
    let mut f = Fixture::new();
    let add = |doc: &mut td_doc::Document| {
        let layer = doc.map.default_layer();
        doc.edit("add", |m, s| {
            let id = m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "dev/grey").unwrap()));
            s.select_node(id);
            id
        })
    };
    let brush = add(&mut f.state.doc);
    td_editor::commands::execute(&mut f.state, Action::Rename, &egui::Context::default());
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_all_by_role(egui::accesskit::Role::TextInput).last().unwrap().type_text("cellar");
    harness.run();

    let mut other = td_doc::Document::new();
    assert_eq!(add(&mut other), brush, "both maps number their first brush alike");
    harness.state_mut().state.open_tab(other);
    harness.run();
    assert_eq!(harness.state().state.renaming, None);
    assert_eq!(harness.get_all_by_role(egui::accesskit::Role::TextInput).count(), 1, "only the filter is left");
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert_eq!(harness.state().state.doc.map.get(brush).unwrap().label, None, "the other map's brush kept its name");
    assert_eq!(harness.state().state.tab_doc(0).map.get(brush).unwrap().label, None);
}

#[test]
fn a_rename_field_that_disappears_is_dropped() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let brush = f.state.doc.edit("add", |m, s| {
        let id = m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "dev/grey").unwrap()));
        s.select_node(id);
        id
    });
    td_editor::commands::execute(&mut f.state, Action::Rename, &egui::Context::default());
    let mut harness = Harness::builder().with_size(egui::vec2(360.0, 400.0)).build_ui_state(
        |ui, (f, shown): &mut (Fixture, bool)| {
            if *shown {
                panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions);
            }
        },
        (f, true),
    );
    harness.run();
    harness.get_all_by_role(egui::accesskit::Role::TextInput).last().unwrap().type_text("cellar");
    harness.run();

    // Like switching to the History tab and back.
    harness.state_mut().1 = false;
    harness.run();
    harness.state_mut().1 = true;
    harness.run();
    assert_eq!(harness.state().0.state.renaming, None);
    assert_eq!(harness.get_all_by_role(egui::accesskit::Role::TextInput).count(), 1, "only the filter is left");
    assert_eq!(harness.state().0.state.doc.map.get(brush).unwrap().label, None);
}

#[test]
fn a_click_in_another_field_commits_the_rename() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let brushes: Vec<_> = [0.0, 128.0]
        .into_iter()
        .map(|x| {
            let b = Brush::from_aabb(&Aabb::new(DVec3::new(x, 0.0, 0.0), DVec3::new(x + 64.0, 64.0, 64.0)), "dev/grey").unwrap();
            f.state.doc.edit("add", |m, _| m.insert(layer, NodeKind::Brush(b)))
        })
        .collect();
    // The toolbar and the tool options bar are drawn before the Outliner, like this field.
    let mut harness = Harness::builder().with_size(egui::vec2(360.0, 400.0)).build_ui_state(
        |ui, (f, toolbar): &mut (Fixture, String)| {
            ui.text_edit_singleline(toolbar);
            panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions);
        },
        (f, String::new()),
    );
    // The Outliner's Filter field, then the toolbar field.
    for (brush, name, field) in [(brushes[0], "cellar", 1), (brushes[1], "vault", 0)] {
        let state = &mut harness.state_mut().0.state;
        state.doc.select(|_, s| {
            s.clear();
            s.select_node(brush);
        });
        td_editor::commands::execute(state, Action::Rename, &egui::Context::default());
        harness.run();
        harness.get_all_by_role(egui::accesskit::Role::TextInput).last().unwrap().type_text(name);
        harness.run();
        harness.get_all_by_role(egui::accesskit::Role::TextInput).nth(field).unwrap().click();
        harness.run();
        assert_eq!(harness.state().0.state.doc.map.get(brush).unwrap().label.as_deref(), Some(name), "the typed name is kept");
        assert_eq!(harness.state().0.state.renaming, None);
    }
}

#[test]
fn the_layer_menu_renames_in_the_row_and_keeps_a_name() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.add_layer("Upper");
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    // A blank name leaves the layer's name alone.
    for (typed, name) in [("   ", "Upper"), ("Upper floor", "Upper floor")] {
        harness.get_by_label("Upper").click_secondary();
        harness.run();
        harness.get_by_label("Rename").click();
        harness.run();
        let field = harness.get_all_by_role(egui::accesskit::Role::TextInput).last().unwrap();
        assert_eq!(field.value().as_deref(), Some("Upper"), "the row's own name field opens");
        field.type_text(typed);
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(harness.state().state.doc.map.get(layer).unwrap().name(), name);
    }

    harness.get_by_label("Upper floor");
}

#[test]
fn outliner_context_menu_selects_and_acts_on_objects() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let brush =
        f.state.doc.edit("add", |m, _| m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "dev/grey").unwrap())));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Expand").click();
    harness.run();
    harness.get_by_label(&format!("brush{}", brush.0)).click_secondary();
    harness.run();
    assert!(harness.state().state.doc.selection.nodes.contains(&brush), "right click selects the row");
    for entry in ["Focus", "Hide", "Duplicate"] {
        harness.get_by_label(entry);
    }

    harness.get_by_label_contains("Move to Layer");
    assert_eq!(harness.get_all_by_label("Lock").count(), 3, "the two row lock icons and the menu entry");
    harness.get_by_label("Delete").click();
    harness.run();
    assert_eq!(harness.state().actions, vec![Action::Delete]);
}

#[test]
fn dragged_entities_and_materials_show_a_preview_at_the_pointer() {
    let mut harness = Harness::builder().with_size(egui::vec2(600.0, 400.0)).build_ui_state(
        |ui, f: &mut Fixture| {
            let ctx = ui.ctx().clone();
            panels::dnd_preview(&ctx, &mut f.state);
        },
        Fixture::new(),
    );
    harness.run();
    assert!(harness.query_by_label("info_player_start").is_none(), "nothing without a drag");

    egui::DragAndDrop::set_payload(&harness.ctx, panels::DndPayload::Entities(vec!["info_player_start".into()]));
    harness.hover_at(egui::pos2(200.0, 150.0));
    harness.run();
    let card = harness.get_by_label("info_player_start").rect();
    assert!(card.min.x > 200.0 && card.min.y > 150.0, "the card sits next to the pointer, got {card:?}");
    harness.get_by_label("Drop into a view to place it");

    egui::DragAndDrop::set_payload(&harness.ctx, panels::DndPayload::Entities(vec!["info_player_start".into(), "light".into()]));
    harness.run();
    harness.get_by_label("2 entities");

    egui::DragAndDrop::set_payload(&harness.ctx, panels::DndPayload::Material("dev/grey".into()));
    harness.run();
    harness.get_by_label("dev/grey");
}

#[test]
fn material_menu_opens_the_hotspot_editor_on_the_clicked_material() {
    let mut f = Fixture::new();
    f.state.prefs.recent_materials = vec!["bricks/red".into()];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::material_browser(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    // Missing thumbnails keep requesting repaints, so step a fixed number of frames.
    harness.run_steps(2);
    let label = harness.get_by_label("recent").rect();
    let cell = egui::pos2(label.max.x + 22.0, label.center().y);
    harness.hover_at(cell);
    harness.run_steps(1);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton { pos: cell, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
        harness.run_steps(1);
    }

    harness.run_steps(2);
    harness.get_by_label("Hotspot Editor").click();
    harness.run_steps(2);
    assert_eq!(harness.state().actions, vec![Action::EditHotspots("bricks/red".into())]);
    assert_eq!(harness.state().state.current_material, "dev/grey", "opening the editor does not change the current material");
}

#[test]
fn material_menu_replaces_the_current_material_in_the_map() {
    let mut f = Fixture::new();
    f.state.prefs.recent_materials = vec!["bricks/red".into()];
    let layer = f.state.doc.map.default_layer();
    let (wall, floor) = f.state.doc.edit("add", |m, _| {
        let mut wall = Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "dev/grey").unwrap();
        wall.faces[0].data.uv.offset = td_core::DVec2::new(12.0, -3.0);
        wall.faces[0].data.uv.rotation = 30.0;
        let mut floor = Brush::from_aabb(&Aabb::new(DVec3::new(128.0, 0.0, 0.0), DVec3::splat(192.0)), "dirt").unwrap();
        floor.faces[0].data.props.insert(td_doc::blend::BLEND_MATERIAL.into(), "dev/grey".into());
        (m.insert(layer, NodeKind::Brush(wall)), m.insert(layer, NodeKind::Brush(floor)))
    });
    let uv = f.state.doc.map.brush(wall).unwrap().faces[0].data.uv.clone();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::material_browser(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    let open_menu = |harness: &mut Harness<'_, Fixture>| {
        harness.run_steps(2);
        let label = harness.get_by_label("recent").rect();
        let cell = egui::pos2(label.max.x + 22.0, label.center().y);
        harness.hover_at(cell);
        harness.run_steps(1);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton { pos: cell, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
            harness.run_steps(1);
        }

        harness.run_steps(2);
    };
    open_menu(&mut harness);
    let steps = harness.state().state.doc.history.undo_labels().count();
    harness.get_by_label("Replace dev/grey with it in the map").click();
    harness.run_steps(2);
    let state = &harness.state().state;
    assert_eq!(state.status, "Replaced dev/grey on 7 faces", "six wall faces and the floor's blend material");
    assert!(state.doc.map.brush(wall).unwrap().faces.iter().all(|f| f.data.material == "bricks/red"));
    assert_eq!(state.doc.map.brush(wall).unwrap().faces[0].data.uv, uv, "the alignment stays");
    assert_eq!(state.doc.map.brush(floor).unwrap().faces[0].data.props[td_doc::blend::BLEND_MATERIAL], "bricks/red");
    assert_eq!(state.doc.history.undo_labels().count(), steps + 1);

    open_menu(&mut harness);
    harness.get_by_label("Replace dev/grey with it in the map").click();
    harness.run_steps(2);
    assert_eq!(harness.state().state.status, "Replaced dev/grey on 0 faces");
    assert_eq!(harness.state().state.doc.history.undo_labels().count(), steps + 1, "nothing to replace adds no undo step");

    harness.state_mut().state.current_material.clear();
    open_menu(&mut harness);
    assert!(harness.query_by_label_contains("with it in the map").is_none(), "no current material offers no replacement");
}

#[test]
fn the_material_grid_stays_put_when_the_first_material_is_applied() {
    let mut f = Fixture::new();
    f.state.materials.entries = vec![td_editor::materials::MaterialEntry {
        name: "bricks/red".into(),
        folder: "bricks".into(),
        path: None,
        material_file: None,
        has_normal: false,
        missing_albedo: false,
        is_pbr: false,
        is_emissive: false,
    }];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::material_browser(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    // The grid's cells, 8 wider and 22 taller than the thumbnail size.
    let cell = |h: &Harness<'_, Fixture>| {
        let size = egui::vec2(72.0 + 8.0, 72.0 + 22.0);
        let is_cell =
            move |n: &egui_kittest::kittest::AccessKitNode<'_>| n.bounding_box().is_some_and(|b| (b.width() as f32, b.height() as f32) == (size.x, size.y));
        h.query_all(egui_kittest::kittest::By::new().predicate(is_cell)).map(|n| n.rect()).next().expect("a grid cell")
    };
    harness.run_steps(2);
    let before = cell(&harness);
    harness.get_by_label("the materials you apply show up here");
    harness.state_mut().state.prefs.recent_materials = vec!["bricks/red".into()];
    harness.run_steps(2);
    assert_eq!(cell(&harness), before, "the recent row was there already");
}

#[test]
fn history_panel_undoes_to_clicked_step() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    for i in 0..3 {
        f.state.doc.edit(&format!("step {i}"), |m, _| ops::create_point_entity(m, layer, "light", DVec3::ZERO));
    }

    let mut harness = Harness::new_ui_state(|ui, f: &mut Fixture| panels::history(ui, &mut f.state), f);
    harness.run();
    harness.get_by_label("step 1").click();
    harness.run();
    assert_eq!(harness.state().state.doc.map.entity_count(), 1);
    assert_eq!(harness.state().state.doc.history.redo_labels().count(), 2);
}

fn logic_graph(f: Fixture) -> Harness<'static, Fixture> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 640.0))
        .build_ui_state(|ui, f: &mut Fixture| td_editor::logic_graph::show(ui, &mut f.state, &mut f.panels.logic, &mut f.actions), f);
    harness.run();
    harness
}

fn named(f: &mut Fixture, classname: &str, name: &str, at: DVec3) -> td_core::NodeId {
    let layer = f.state.doc.map.default_layer();
    f.state.doc.edit("add", |m, _| {
        let id = ops::create_point_entity(m, layer, classname, at);
        if !name.is_empty() {
            m.entity_mut(id).unwrap().properties.insert("targetname".into(), name.into());
        }

        id
    })
}

/// Adds `output -> target.input` to an entity.
fn wire(f: &mut Fixture, from: td_core::NodeId, output: &str, target: &str, input: &str) {
    f.state.doc.edit("wire", |m, _| {
        m.entity_mut(from).unwrap().outputs.push(td_doc::IoConnection {
            output: output.into(),
            target: target.into(),
            input: input.into(),
            parameter: String::new(),
            delay: 0.0,
            times: -1,
        });
    });
}

/// A right click with the pointer at `pos`.
fn right_click_at(harness: &mut Harness<'_, Fixture>, pos: egui::Pos2) {
    harness.hover_at(pos);
    harness.run();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
    }

    harness.run();
}

/// Drags with the primary button through the given points, a frame for each.
fn drag_through(harness: &mut Harness<'_, Fixture>, points: &[egui::Pos2]) {
    harness.hover_at(points[0]);
    harness.run();
    harness.drag_at(points[0]);
    harness.run();
    for p in &points[1..] {
        harness.hover_at(*p);
        harness.run();
    }

    harness.drop_at(*points.last().unwrap());
    harness.run();
}

#[test]
fn logic_graph_simulates_and_flags_broken_links() {
    let mut f = Fixture::new();
    let relay = named(&mut f, "logic_relay", "aaa", DVec3::ZERO);
    named(&mut f, "light", "light1", DVec3::new(64.0, 0.0, 0.0));
    f.state.doc.edit("wire", |m, s| {
        m.entity_mut(relay).unwrap().outputs = vec![
            td_doc::IoConnection {
                output: "triggered".into(),
                target: "light1".into(),
                input: "turn_on".into(),
                parameter: String::new(),
                delay: 0.0,
                times: -1,
            },
            td_doc::IoConnection { output: "triggered".into(), target: "ghost".into(), input: "kill".into(), parameter: String::new(), delay: 0.0, times: -1 },
        ];
        s.select_node(relay);
    });

    let mut harness = logic_graph(f);
    let model = &harness.state().panels.logic.model;
    assert_eq!(model.nodes.len(), 3, "the relay, the light and a marker for the missing target");
    harness.get_by_label("Simulate").click();
    harness.run();
    harness.get_by_label("triggered").click();
    harness.run();
    assert!(harness.query_by_label("2 steps").is_some(), "both wired outputs are listed");
    assert!(harness.query_by_label("1 broken").is_some(), "the missing target is flagged");
}

#[test]
fn logic_graph_simulate_marks_the_steps_that_only_might_happen() {
    let mut f = Fixture::new();
    let button = named(&mut f, "func_button", "btn", DVec3::ZERO);
    let counter = named(&mut f, "logic_counter", "count", DVec3::new(64.0, 0.0, 0.0));
    named(&mut f, "light", "lamp", DVec3::new(128.0, 0.0, 0.0));
    wire(&mut f, button, "pressed", "count", "add");
    wire(&mut f, counter, "hit_max", "lamp", "turn_on");
    f.state.doc.select(|_, s| s.select_node(button));

    let mut harness = logic_graph(f);
    harness.get_by_label("Simulate").click();
    harness.run();
    harness.get_by_label("pressed").click();
    harness.run();
    harness.get_by_label("1. btn.pressed -> count.add");
    harness.get_by_label("2. count.hit_max -> lamp.turn_on  (maybe)");
    assert!(harness.query_by_label_contains("1. btn.pressed -> count.add  (maybe)").is_none(), "the press itself always happens");
}

/// A Logic graph that gets its keys first, the way the app hands them out.
fn logic_graph_with_keys(f: Fixture) -> Harness<'static, Fixture> {
    let mut harness = Harness::builder().with_size(egui::vec2(1000.0, 640.0)).build_ui_state(
        |ui, f: &mut Fixture| {
            f.panels.logic.take_keys(ui.ctx(), &mut f.state);
            td_editor::logic_graph::show(ui, &mut f.state, &mut f.panels.logic, &mut f.actions);
        },
        f,
    );
    harness.run();
    harness
}

#[test]
fn logic_graph_f_frames_the_selection_and_home_shows_everything() {
    use td_editor::logic_graph::model::NodeKey;

    let mut f = Fixture::new();
    let near = named(&mut f, "logic_relay", "near", DVec3::ZERO);
    let far = named(&mut f, "logic_relay", "far", DVec3::new(64.0, 0.0, 0.0));
    f.state.doc.edit("place", |m, s| {
        m.get_mut(near).unwrap().set_graph(Some([0.0, 0.0]));
        m.get_mut(far).unwrap().set_graph(Some([4000.0, 2000.0]));
        s.select_node(far);
    });
    let mut harness = logic_graph_with_keys(f);
    let rect = |h: &Harness<'_, Fixture>, id| h.state().panels.logic.node_screen_rect(&NodeKey::Entity(id)).unwrap();
    let canvas = harness.state().panels.logic.canvas_rect();
    harness.hover_at(canvas.center());
    harness.run();

    harness.key_press(egui::Key::F);
    harness.run();
    assert!(canvas.contains_rect(rect(&harness, far)), "the selected node is in view: {:?} in {canvas:?}", rect(&harness, far));
    assert!((rect(&harness, far).center() - canvas.center()).length() < 40.0, "and in the middle");
    assert!(!canvas.contains_rect(rect(&harness, near)), "the other one is out of view");

    harness.key_press(egui::Key::Home);
    harness.run();
    assert!(canvas.contains_rect(rect(&harness, near)) && canvas.contains_rect(rect(&harness, far)), "Home shows every node");
    assert!(harness.state().state.doc.selection.nodes.contains(&far), "the selection is not touched");
}

#[test]
fn logic_graph_hovering_a_wire_tells_its_ends_and_delay() {
    use td_editor::logic_graph::model::NodeKey;

    let mut f = Fixture::new();
    let relay = named(&mut f, "logic_relay", "r", DVec3::ZERO);
    named(&mut f, "func_door", "gate", DVec3::new(64.0, 0.0, 0.0));
    wire(&mut f, relay, "triggered", "gate", "open");
    f.state.doc.edit("delay", |m, _| m.entity_mut(relay).unwrap().outputs[0].delay = 2.0);
    let mut harness = logic_graph(f);
    let id = (relay, 0);
    let at = harness.state().panels.logic.wire_pos(id, 0.3).unwrap();
    assert!(harness.state().panels.logic.model.node(&NodeKey::Entity(relay)).is_some());
    harness.hover_at(at);
    for _ in 0..8 {
        harness.step();
    }

    for line in ["output: triggered", "target: gate", "input: open", "delay: 2 s"] {
        assert!(harness.query_by_label_contains(line).is_some(), "the tooltip says {line}");
    }
}

#[test]
fn logic_graph_right_click_on_the_wire_line_opens_the_wire_menu() {
    let mut f = Fixture::new();
    let relay = named(&mut f, "logic_relay", "r", DVec3::ZERO);
    named(&mut f, "func_door", "gate", DVec3::new(64.0, 0.0, 0.0));
    wire(&mut f, relay, "triggered", "gate", "open");
    let mut harness = logic_graph(f);
    for t in [0.25, 0.5, 0.75] {
        let at = harness.state().panels.logic.wire_pos((relay, 0), t).unwrap();
        right_click_at(&mut harness, at);
        harness.get_by_label("Edit Connection");
        harness.get_by_label("Delete Connection");
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(harness.query_by_label("Edit Connection").is_none(), "the menu closes");
    }
}

#[test]
fn logic_graph_node_menu_renames_duplicates_selects_disconnects_and_deletes() {
    use td_editor::logic_graph::model::NodeKey;

    let mut f = Fixture::new();
    let button = named(&mut f, "func_button", "btn", DVec3::ZERO);
    let counter = named(&mut f, "logic_counter", "count", DVec3::new(64.0, 0.0, 0.0));
    let lamp = named(&mut f, "light", "lamp", DVec3::new(128.0, 0.0, 0.0));
    let other = named(&mut f, "light", "other", DVec3::new(192.0, 0.0, 0.0));
    wire(&mut f, button, "pressed", "count", "add");
    wire(&mut f, counter, "hit_max", "lamp", "turn_on");
    wire(&mut f, other, "switched", "count", "reset");
    let mut harness = logic_graph(f);
    let node = |h: &Harness<'_, Fixture>| {
        let r = h.state().panels.logic.node_screen_rect(&NodeKey::Entity(counter)).unwrap();
        r.center_top() + egui::vec2(0.0, 10.0)
    };
    let menu = |harness: &mut Harness<'_, Fixture>| {
        let at = node(harness);
        right_click_at(harness, at);
    };

    menu(&mut harness);
    for label in ["Frame in Views", "Rename", "Duplicate", "Select Connected", "Disconnect All", "Delete Entity"] {
        harness.get_by_label(label);
    }

    harness.get_by_label("Select Connected").click();
    harness.run();
    let selected: Vec<_> = harness.state().state.doc.selection.nodes.iter().copied().collect();
    assert_eq!(selected.len(), 4, "the counter and the three nodes wired to it: {selected:?}");
    assert!([button, counter, lamp, other].iter().all(|id| selected.contains(id)));

    menu(&mut harness);
    harness.get_by_label("Delete 4 Entities");
    harness.key_press(egui::Key::Escape);
    harness.run();
    harness.state_mut().state.doc.select(|_, s| s.clear());
    harness.run();

    menu(&mut harness);
    harness.get_by_label("Rename").click();
    harness.run();
    assert!(harness.state().actions.contains(&Action::Rename));
    assert_eq!(harness.state().state.doc.selection.nodes.iter().copied().collect::<Vec<_>>(), [counter]);

    harness.state_mut().actions.clear();
    menu(&mut harness);
    harness.get_by_label("Delete Entity").click();
    harness.run();
    assert!(harness.state().actions.contains(&Action::Delete), "the menu queues the editor's own Delete, which removes the entity");

    harness.state_mut().actions.clear();
    menu(&mut harness);
    harness.get_by_label("Duplicate").click();
    harness.run();
    assert!(harness.state().actions.contains(&Action::Duplicate));

    let steps = harness.state().state.doc.history.undo_labels().count();
    menu(&mut harness);
    harness.get_by_label("Disconnect All").click();
    harness.run();
    let map = &harness.state().state.doc.map;
    assert!(map.entity(button).unwrap().outputs.is_empty() && map.entity(counter).unwrap().outputs.is_empty() && map.entity(other).unwrap().outputs.is_empty());
    assert_eq!(harness.state().state.doc.history.undo_labels().count(), steps + 1, "one undo step for every wire");
    assert_eq!(map.entity_count(), 4, "the entities stay");
}

#[test]
fn logic_graph_drag_from_an_output_pin_to_an_input_pin_connects() {
    use td_editor::logic_graph::model::NodeKey;

    let mut f = Fixture::new();
    let relay = named(&mut f, "logic_relay", "r", DVec3::ZERO);
    let door = named(&mut f, "func_door", "", DVec3::new(128.0, 0.0, 0.0));
    named(&mut f, "func_door", "door_1", DVec3::new(256.0, 0.0, 0.0));
    f.state.doc.select(|_, s| s.select_node(door));
    let mut harness = logic_graph(f);

    let logic = &harness.state().panels.logic;
    let from = logic.pin_pos(&NodeKey::Entity(relay), true, "triggered").expect("the relay shows, it is a logic entity");
    let to = logic.pin_pos(&NodeKey::Entity(door), false, "open").expect("the selected door shows");
    let rects = |h: &Harness<'_, Fixture>| [relay, door].map(|id| h.state().panels.logic.node_screen_rect(&NodeKey::Entity(id)).unwrap());
    let before = rects(&harness);
    let steps = harness.state().state.doc.history.undo_labels().count();
    drag_through(&mut harness, &[from, from + egui::vec2(30.0, 10.0), (from + to.to_vec2()) / 2.0, to]);

    let state = &harness.state().state;
    let e = state.doc.map.entity(relay).unwrap();
    assert_eq!(e.outputs.len(), 1, "one connection");
    assert_eq!((e.outputs[0].output.as_str(), e.outputs[0].target.as_str(), e.outputs[0].input.as_str()), ("triggered", "door_2", "open"));
    assert_eq!(state.doc.map.entity(door).unwrap().targetname(), Some("door_2"), "the unnamed door got a free name");
    assert_eq!(state.doc.history.undo_labels().count(), steps + 1);
    assert_eq!(harness.state().panels.logic.model.edges.len(), 1, "the graph follows the edit");
    assert_eq!(rects(&harness), before, "the nodes stay where they were instead of being laid out again");

    // A click on the wire opens its editor, whose Delete removes it again.
    let logic = &harness.state().panels.logic;
    let a = logic.pin_pos(&NodeKey::Entity(relay), true, "triggered").unwrap();
    let b = logic.pin_pos(&NodeKey::Entity(door), false, "open").unwrap();
    harness.hover_at((a + b.to_vec2()) / 2.0);
    harness.run();
    harness.drag_at((a + b.to_vec2()) / 2.0);
    harness.run();
    harness.drop_at((a + b.to_vec2()) / 2.0);
    harness.run();
    assert_eq!(harness.state().panels.logic.selected_edge, Some((relay, 0)));
    harness.get_by_label("Delete").click();
    harness.run();
    assert!(harness.state().state.doc.map.entity(relay).unwrap().outputs.is_empty());
}

#[test]
fn logic_graph_nodes_with_settings_keep_their_pins_under_the_pointer() {
    use td_editor::logic_graph::model::NodeKey;

    let mut f = Fixture::new();
    let counter = named(&mut f, "logic_counter", "count", DVec3::ZERO);
    f.state.doc.edit("set", |m, _| {
        let props = &mut m.entity_mut(counter).unwrap().properties;
        props.insert("max".into(), "5".into());
        props.insert("min".into(), "-2".into());
    });
    let lamp = named(&mut f, "light", "lamp", DVec3::new(128.0, 0.0, 0.0));
    wire(&mut f, counter, "changed", "lamp", "toggle");
    let mut harness = logic_graph(f);

    let logic = &harness.state().panels.logic;
    let node = logic.model.node(&NodeKey::Entity(counter)).unwrap();
    assert_eq!(node.settings, ["min -2 \u{b7} max 5"]);
    let from = logic.pin_pos(&NodeKey::Entity(counter), true, "hit_max").unwrap();
    let to = logic.pin_pos(&NodeKey::Entity(lamp), false, "turn_on").unwrap();
    let top = logic.node_screen_rect(&NodeKey::Entity(counter)).unwrap().min.y;
    assert!(from.y - top > td_editor::logic_graph::model::HEADER * 0.5, "the pins sit below the title and the settings");
    drag_through(&mut harness, &[from, from + egui::vec2(30.0, 10.0), (from + to.to_vec2()) / 2.0, to]);
    let outputs = &harness.state().state.doc.map.entity(counter).unwrap().outputs;
    assert!(outputs.iter().any(|o| (o.output.as_str(), o.input.as_str()) == ("hit_max", "turn_on")), "the wire starts at the pin that was drawn: {outputs:?}");
}

/// The classes the add search created, besides the ones the test started with.
fn added_classes(harness: &Harness<'_, Fixture>, before: usize) -> Vec<String> {
    let mut all: Vec<(u64, String)> = harness.state().state.doc.map.entities().map(|(id, e)| (id.0, e.classname.clone())).collect();
    all.sort();
    all.into_iter().skip(before).map(|(_, c)| c).collect()
}

#[test]
fn logic_graph_search_ranks_names_first_and_arrows_move_the_choice() {
    let open = || {
        let mut f = Fixture::new();
        named(&mut f, "logic_relay", "r", DVec3::ZERO);
        let mut harness = logic_graph(f);
        right_click_at(&mut harness, egui::pos2(600.0, 420.0));
        harness.get_by_role(egui::accesskit::Role::TextInput).type_text("tim");
        harness.run();
        harness
    };

    let mut harness = open();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert_eq!(added_classes(&harness, 1), ["logic_timer"], "the class named like the text comes before those that only describe it");

    let mut harness = open();
    harness.key_press(egui::Key::ArrowDown);
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    let added = added_classes(&harness, 1);
    assert_eq!(added.len(), 1);
    assert_ne!(added[0], "logic_timer", "one arrow down moves to the next row, whose description mentions time");

    let mut harness = open();
    harness.key_press(egui::Key::ArrowDown);
    harness.key_press(egui::Key::ArrowUp);
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert_eq!(added_classes(&harness, 1), ["logic_timer"], "and back up");
}

#[test]
fn logic_graph_right_click_list_is_as_tall_as_the_add_menu_allows() {
    let mut f = Fixture::new();
    named(&mut f, "logic_relay", "r", DVec3::ZERO);
    let mut harness = logic_graph(f);
    let menu_height = |h: &Harness<'_, Fixture>| {
        h.ctx.memory(|m| {
            let rects = m.areas().visible_layer_ids().into_iter().filter(|l| l.order == egui::Order::Foreground).filter_map(|l| m.area_rect(l.id));
            rects.map(|r| r.height()).fold(0.0, f32::max)
        })
    };
    right_click_at(&mut harness, egui::pos2(300.0, 600.0));
    let first = menu_height(&harness);
    assert!(first > 250.0, "many rows show, not four: {first}");

    // A short list, such as after a search, must not size the next one.
    harness.get_by_role(egui::accesskit::Role::TextInput).type_text("relay");
    harness.run();
    assert!(menu_height(&harness) < first / 2.0, "the search narrows the list: {}", menu_height(&harness));
    harness.key_press(egui::Key::Escape);
    harness.run();
    right_click_at(&mut harness, egui::pos2(300.0, 200.0));
    assert!((menu_height(&harness) - first).abs() < 2.0, "the next menu shows the whole list again: {} against {first}", menu_height(&harness));
}

#[test]
fn logic_graph_knows_when_the_pointer_is_over_it() {
    let mut f = Fixture::new();
    named(&mut f, "logic_relay", "r", DVec3::ZERO);
    let mut harness = logic_graph(f);
    harness.hover_at(egui::pos2(600.0, 400.0));
    harness.run();
    assert!(harness.state().panels.logic.hovered(), "Ctrl+V there pastes beside the copy, no view is under the pointer");
    harness.hover_at(egui::pos2(900.0, 5.0));
    harness.run();
    assert!(!harness.state().panels.logic.hovered(), "over the toolbar the keys belong to the editor");
}

#[test]
fn logic_graph_add_puts_a_new_node_in_free_space() {
    use td_editor::logic_graph::model::NodeKey;

    let mut f = Fixture::new();
    let relay = named(&mut f, "logic_relay", "r", DVec3::ZERO);
    let mut harness = logic_graph(f);
    harness.get_by_label("Add").click();
    harness.run();
    harness.get_by_label("logic_counter").click();
    harness.run();
    let map = &harness.state().state.doc.map;
    let (counter, _) = map.entities().find(|(_, e)| e.classname == "logic_counter").expect("a counter was added");
    let logic = &harness.state().panels.logic;
    let (a, b) = (logic.node_screen_rect(&NodeKey::Entity(relay)).unwrap(), logic.node_screen_rect(&NodeKey::Entity(counter)).unwrap());
    assert!(!a.intersects(b), "{a:?} and {b:?} overlap");
}

#[test]
fn logic_graph_frames_name_and_move_their_nodes() {
    use td_editor::logic_graph::model::NodeKey;

    let mut f = Fixture::new();
    let relay = named(&mut f, "logic_relay", "r", DVec3::ZERO);
    let outside = named(&mut f, "logic_timer", "t", DVec3::ZERO);
    f.state.doc.select(|_, s| s.select_node(relay));
    let mut harness = logic_graph(f);
    harness.get_by_label("Frame").click();
    harness.run();
    harness.event(egui::Event::Text("Doors".into()));
    harness.key_press(egui::Key::Enter);
    harness.run();
    let frames = &harness.state().state.doc.map.editor.graph_frames;
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].title, "Doors", "the new frame's title field has the keyboard, and typing replaces the default title");

    let node = |h: &Harness<'_, Fixture>, id| h.state().panels.logic.node_screen_rect(&NodeKey::Entity(id)).unwrap();
    let (relay_before, timer_before) = (node(&harness, relay), node(&harness, outside));
    let title = harness.state().panels.logic.frame_screen_rect(0).unwrap().left_top() + egui::vec2(60.0, 8.0);
    drag_through(&mut harness, &[title, title + egui::vec2(20.0, 10.0), title + egui::vec2(80.0, 40.0)]);
    assert_eq!(node(&harness, relay).min, relay_before.min + egui::vec2(80.0, 40.0), "the node inside moves with the frame");
    assert_eq!(node(&harness, outside), timer_before, "a node outside stays");
    assert_eq!(harness.state().state.doc.history.undo_labels().next(), Some("Move Frame"));

    let title = harness.state().panels.logic.frame_screen_rect(0).unwrap().left_top() + egui::vec2(60.0, 8.0);
    harness.hover_at(title);
    harness.run();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton { pos: title, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
    }

    harness.run();
    harness.get_by_label("Delete Frame").click();
    harness.run();
    assert!(harness.state().state.doc.map.editor.graph_frames.is_empty());
    assert!(harness.state().state.doc.map.entity(relay).is_some(), "deleting a frame keeps its nodes");
}

#[test]
fn logic_graph_drop_on_empty_space_adds_a_wired_logic_entity() {
    use td_editor::logic_graph::model::NodeKey;

    let mut f = Fixture::new();
    let relay = named(&mut f, "logic_relay", "r", DVec3::new(32.0, 16.0, 0.0));
    let mut harness = logic_graph(f);
    let from = harness.state().panels.logic.pin_pos(&NodeKey::Entity(relay), true, "triggered").unwrap();
    let empty = from + egui::vec2(260.0, 120.0);
    drag_through(&mut harness, &[from, from + egui::vec2(40.0, 20.0), empty]);
    harness.get_by_label("logic_timer").click();
    harness.run();

    let map = &harness.state().state.doc.map;
    let (timer, e) =
        map.entities().find(|(_, e)| e.classname == "logic_timer").unwrap_or_else(|| panic!("a timer was added: {}", harness.state().state.status));
    assert_eq!(e.targetname(), Some("timer_1"));
    assert_eq!(map.entity(relay).unwrap().outputs[0].target, "timer_1");
    assert_eq!(map.entity(relay).unwrap().outputs[0].input, "start");
    assert!(matches!(&map.get(map.layer_of(timer)).unwrap().kind, NodeKind::Layer(l) if l.name == "Logic"));
    assert!(map.get(timer).unwrap().graph.is_some() && map.get(relay).unwrap().graph.is_some(), "the new node and the laid out one keep their places");
}

#[test]
fn model_browser_groups_by_source_with_a_header_per_pack() {
    use std::sync::Arc;
    use td_editor::models::{ModelEntry, PackInfo};

    let mut f = Fixture::new();
    let pack_a = Arc::new(PackInfo { name: "Pack A".into(), license: Some("CC0".into()), ..Default::default() });
    let pack_b = Arc::new(PackInfo { name: "Pack B".into(), license: Some("CC-BY".into()), ..Default::default() });
    f.state.model_library.entries = vec![
        ModelEntry { name: "one".into(), folder: String::new(), path: "one.glb".into(), ext: "glb".into(), source: pack_a, credit: None, mtime: None },
        ModelEntry { name: "two".into(), folder: String::new(), path: "two.glb".into(), ext: "glb".into(), source: pack_b, credit: None, mtime: None },
    ];

    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 500.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::model_browser(ui, &mut f.state, &mut f.panels, &mut f.actions, None), f);
    harness.run();

    // Sort defaults to Name, no group headers yet.
    assert!(harness.query_by_label("Pack A").is_none(), "grouped headers only show once Source sort is picked");

    harness.get_by_value("Folder").click();
    harness.run();
    harness.get_by_label("Source").click();
    harness.run();

    assert!(harness.query_by_label("Pack A").is_some(), "a header names each pack");
    assert!(harness.query_by_label("Pack B").is_some());
    assert!(harness.query_by_label("CC0").is_some(), "the header shows the pack's license");
    assert_eq!(harness.query_all_by_label("1 model").count(), 2, "each header shows its model count");
}

#[test]
fn model_menu_offers_to_show_the_file() {
    use td_editor::models::{ModelEntry, PackInfo};

    let mut f = Fixture::new();
    let pack = std::sync::Arc::new(PackInfo { name: "Pack".into(), ..Default::default() });
    f.state.model_library.entries = vec![ModelEntry {
        name: "crate".into(),
        folder: String::new(),
        path: "/models/crate.glb".into(),
        ext: "glb".into(),
        source: pack,
        credit: None,
        mtime: None,
    }];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 500.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::model_browser(ui, &mut f.state, &mut f.panels, &mut f.actions, None), f);
    harness.run_steps(2);
    harness.get_by_label("crate").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Show in File Manager");
}

#[test]
fn file_uris_escape_what_a_uri_or_d_bus_would_misread() {
    assert_eq!(panels::file_uri(std::path::Path::new("/home/a b/tex,1'.png")), "file:///home/a%20b/tex%2C1%27.png");
    assert_eq!(panels::file_uri(std::path::Path::new("C:\\maps\\x.png")), "file:///C:/maps/x.png");
}

#[test]
fn a_file_manager_that_starts_slowly_is_not_opened_twice() {
    assert!(panels::file_manager_shown(true, ""));
    assert!(panels::file_manager_shown(false, "Error org.freedesktop.DBus.Error.NoReply: Did not receive a reply."));
    assert!(panels::file_manager_shown(false, "Error: Timeout was reached"));
    assert!(!panels::file_manager_shown(false, "Error org.freedesktop.DBus.Error.ServiceUnknown: The name is not activatable"));
    assert!(!panels::file_manager_shown(false, "Failed to open connection to \"session\" message bus"));
}

#[test]
fn entity_browser_offers_the_gameplay_pack_while_only_the_core_is_known() {
    let mut core = Fixture::new();
    core.state.game = td_formats::GameConfig::builtin();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::entity_browser(ui, &mut f.state, &mut f.panels, &mut f.actions), core);
    harness.run();
    assert!(harness.query_by_label("func_door").is_none() && harness.query_by_label("info_player_start").is_some());
    harness.get_by_label("Install Gameplay Entities").click();
    harness.run();
    assert_eq!(harness.state().actions, [Action::InstallGameplayEntities]);

    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::entity_browser(ui, &mut f.state, &mut f.panels, &mut f.actions), Fixture::new());
    harness.run();
    assert!(harness.query_by_label("Install Gameplay Entities").is_none(), "a project with the pack is not asked");
}

#[test]
fn entity_browser_headings_say_what_their_entities_are_for() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 1400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::entity_browser(ui, &mut f.state, &mut f.panels, &mut f.actions), Fixture::new());
    harness.run();
    harness.get_by_label("trigger").hover();
    harness.run_steps(60);
    harness.get_by_label("Invisible volumes that fire outputs when a body enters or leaves them");
}

#[test]
fn mesh_inspector_names_the_materials_a_placed_model_draws_with() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let mut mesh = td_geom::mesh_shapes::cuboid(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "models/nature/pine/tex0");
    mesh.faces[0].data.material = "models/nature/pine/tex1".into();
    let id = f.state.doc.edit("add", |m, s| {
        let id = m.insert(layer, NodeKind::Mesh(mesh));
        s.select_node(id);
        id
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Materials: models/nature/pine/tex0, models/nature/pine/tex1");
    // A material clicked in the Materials panel while the model is still selected replaces its own, and says so.
    let state = &mut harness.state_mut().state;
    state.doc.edit("Apply Material", |m, s| ops::apply_material(m, s, "dev/grey"));
    harness.run();
    harness.get_by_label("Materials: dev/grey");

    harness.state_mut().state.doc.edit("Delete Faces", |m, _| m.mesh_mut(id).unwrap().faces.clear());
    harness.run();
    assert!(harness.query_by_label_contains("Materials:").is_none(), "a mesh without faces lists none");
}

#[test]
fn prefabs_panel_shows_the_library_and_pastes_a_clicked_card() {
    let f = Fixture::new();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| td_editor::prefab_panel::show(ui, &mut f.state, &mut f.panels.prefabs, &mut f.actions), f);
    harness.run();
    for name in ["Straight stair 8", "Archway", "Round pillar", "Crate stack"] {
        assert!(harness.query_by_label(name).is_some(), "a card for {name}");
    }

    harness.get_by_label("Archway").click();
    harness.run();
    match harness.state().actions.as_slice() {
        [Action::Paste(text)] => assert!(text.contains("trenchdot-clipboard"), "the click pastes the entry's objects"),
        other => panic!("expected one paste, got {other:?}"),
    }

    // The search field is the first text input, the Add the selection fields stay folded away.
    harness.get_all_by_role(egui::accesskit::Role::TextInput).next().unwrap().click();
    harness.run();
    harness.get_all_by_role(egui::accesskit::Role::TextInput).next().unwrap().type_text("pillar");
    harness.run();
    assert!(harness.query_by_label("Archway").is_none() && harness.query_by_label("Square pillar").is_some(), "the search filters the cards");
}

fn brushes_selected(n: usize) -> Fixture {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    f.state.doc.edit("add", |m, s| {
        for i in 0..n {
            let at = DVec3::new(i as f64 * 80.0 + 8.0, 4.0, 12.0);
            s.select_node(m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(at, at + DVec3::new(64.0, 32.0, 16.0)), "dev/grey").unwrap())));
        }
    });
    f
}

#[test]
fn the_outliner_selects_renames_and_deletes_in_german() {
    let _german = td_editor::i18n::scope(td_editor::i18n::Lang::De);
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let brush =
        f.state.doc.edit("add", |m, _| m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "dev/grey").unwrap())));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Ebene hinzufügen");
    assert!(harness.query_by_label("Add Layer").is_none());
    harness.get_by_label("Aufklappen").click();
    harness.run();
    let name = format!("brush{}", brush.0);
    harness.get_by_label(&name).click();
    harness.run();
    assert!(harness.state().state.doc.selection.nodes.contains(&brush), "a click selects the row");

    harness.get_by_label(&name).click_secondary();
    harness.run();
    assert!(harness.query_by_label("Rename").is_none() && harness.query_by_label("Delete").is_none(), "the menu is German");
    harness.get_by_label("Umbenennen").click();
    harness.run();
    harness.get_all_by_role(egui::accesskit::Role::TextInput).last().unwrap().type_text("Nordwand");
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert_eq!(harness.state().state.doc.map.get(brush).unwrap().name(), "Nordwand");
    assert_eq!(harness.state().state.doc.history.undo_labels().next(), Some("Rename"), "the undo label is stored in English");

    harness.get_by_label("Nordwand").click_secondary();
    harness.run();
    harness.get_by_label("Löschen").click();
    harness.run();
    assert_eq!(harness.state().actions, vec![Action::Delete]);
}

#[test]
fn the_inspector_headers_are_german_and_keep_their_open_state() {
    let _german = td_editor::i18n::scope(td_editor::i18n::Lang::De);
    let mut harness = Harness::new_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), Fixture::new());
    harness.run();
    harness.get_by_label("Karte (worldspawn)");
    assert!(harness.query_by_label("Map (worldspawn)").is_none());

    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), brushes_selected(2));
    harness.run();
    harness.get_by_label("Auswahl");
    assert!(harness.query_by_label("Selection").is_none());
    harness.get_by_label("Transformation").click();
    harness.run();
    harness.get_by_label("Y spiegeln").click();
    harness.run();
    assert!(matches!(harness.state().actions.as_slice(), [Action::Flip { axis: 1 }]));
}

#[test]
fn the_inspector_mirror_row_runs_each_axis_and_keeps_the_plane_choice() {
    use td_doc::symmetry::PlaneAt;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), brushes_selected(1));
    harness.run();
    harness.get_by_label("Transform").click();
    harness.run();
    for axis in 0..3 {
        harness.get_by_label(&format!("Mirror Linked {}", ["X", "Y", "Z"][axis])).click();
        harness.run();
        assert_eq!(harness.state().actions, [Action::MirrorLinked { axis, gap: 0.0 }]);
        harness.state_mut().actions.clear();
    }

    assert_eq!(harness.state().state.mirror_plane.at, PlaneAt::Max, "the default puts the halves side by side");
    let fields = number_fields(&harness);
    pick_menu(&mut harness, "max side", "selection center");
    assert_eq!(harness.state().state.mirror_plane.at, PlaneAt::Center);
    pick_menu(&mut harness, "selection center", "min side");
    pick_menu(&mut harness, "min side", "world origin");
    assert_eq!(harness.state().state.mirror_plane.at, PlaneAt::World);
    assert_eq!(number_fields(&harness), fields, "no typed position for a plane that is not custom");

    pick_menu(&mut harness, "world origin", "custom");
    assert_eq!(harness.state().state.mirror_plane.at, PlaneAt::Custom);
    assert_eq!(number_fields(&harness), fields + 1, "a typed position shows for custom");
    type_number(&mut harness, fields, "-37.5");
    assert_eq!(harness.state().state.mirror_plane.custom, -37.5);
    harness.get_by_label("Mirror Linked Y").click();
    harness.run();
    assert_eq!(harness.state().actions, [Action::MirrorLinked { axis: 1, gap: 0.0 }]);
    assert_eq!(harness.state().state.mirror_plane.custom, -37.5, "using the button keeps the typed plane");
}

#[test]
fn the_inspector_names_the_mirror_plane_of_a_selected_half() {
    use td_doc::symmetry::{PlaneAt, PlaneChoice};
    let mut f = brushes_selected(1);
    let (group, copy) = f.state.doc.edit("mirror", |m, s| {
        let layer = m.default_layer();
        let group = td_doc::ops::group_selection(m, s, "half", layer).unwrap();
        let (copies, _) = td_doc::mirror::mirror_linked(m, s, 2, &PlaneChoice { at: PlaneAt::Custom, custom: 100.5 }, 0.0).unwrap();
        (group, copies[0])
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Transform").click();
    harness.run();
    harness.get_by_label("Mirror plane Z = 100.5");
    assert!(harness.query_by_label_contains("Mirror plane X").is_none());

    let select = |harness: &mut Harness<'_, Fixture>, ids: &[NodeId]| {
        harness.state_mut().state.doc.select(|_, s| {
            s.clear();
            s.nodes.extend(ids);
        });
        harness.run();
    };
    select(&mut harness, &[group]);
    harness.get_by_label("Mirror plane Z = 100.5");
    select(&mut harness, &[copy, group]);
    assert_eq!(harness.query_all_by_label("Mirror plane Z = 100.5").count(), 1, "a pair names its plane once");

    let quarters = harness
        .state_mut()
        .state
        .doc
        .edit("mirror again", |m, s| td_doc::mirror::mirror_linked(m, s, 0, &PlaneChoice { at: PlaneAt::Custom, custom: 300.0 }, 0.0).unwrap().0);
    select(&mut harness, &quarters);
    harness.get_by_label("Mirror plane X = 300");
    assert_eq!(harness.query_all_by_label("Mirror plane Z = 100.5").count(), 1, "both pairs across Z share one row");
}

fn gap_harness(mut f: Fixture, selected: NodeId) -> Harness<'static, Fixture> {
    f.state.doc.select(|_, s| s.select_node(selected));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness
}

fn first_plane(harness: &Harness<'_, Fixture>) -> td_doc::mirror::MirrorPlane {
    let s = &harness.state().state.doc;
    td_doc::mirror::selection_planes(&s.map, &s.selection).remove(0)
}

#[test]
fn the_inspector_gap_moves_both_halves_and_keeps_the_plane() {
    let (f, rows) = linked_rows_fixture();
    let mut harness = gap_harness(f, rows.left);
    harness.get_by_label("Mirror plane X = -40");
    harness.get_by_label("Gap");
    harness.get_by_label("units");
    let gap_field = number_fields(&harness) - 1;
    assert_eq!(harness.get_all_by_role(egui::accesskit::Role::SpinButton).nth(gap_field).unwrap().value().as_deref(), Some("144"));

    let steps = undo_steps(&harness);
    type_number(&mut harness, gap_field, "24");
    let plane = first_plane(&harness);
    assert_eq!(td_doc::mirror::gap(&harness.state().state.doc.map, &plane), 24.0);
    assert_eq!(plane.plane.at, -40.0, "the plane stays where it was");
    let map = &harness.state().state.doc.map;
    assert_eq!((map.solid_bounds(rows.left).min.x, map.solid_bounds(rows.right).max.x), (-28.0, -52.0), "each half moved half of the change");
    assert_eq!(undo_steps(&harness), steps + 1);

    type_number(&mut harness, gap_field, "30");
    assert_eq!(td_doc::mirror::gap(&harness.state().state.doc.map, &first_plane(&harness)), 30.0);
    assert_eq!(undo_steps(&harness), steps + 1, "two typed values in a row are one undo step");
    assert_eq!(harness.state().state.doc.history.undo_labels().next(), Some("Set Mirror Gap"));

    type_number(&mut harness, gap_field, "-1000");
    let map = &harness.state().state.doc.map;
    let narrower =
        (map.solid_bounds(rows.left).max.x - map.solid_bounds(rows.left).min.x).min(map.solid_bounds(rows.right).max.x - map.solid_bounds(rows.right).min.x);
    assert_eq!(td_doc::mirror::gap(map, &first_plane(&harness)), -narrower, "below minus the narrower width it clamps");
    assert_eq!(first_plane(&harness).plane.at, -40.0);

    harness.state_mut().state.doc.edit("Something else", |_, _| ());
    let steps = undo_steps(&harness);
    type_number(&mut harness, gap_field, "-2000");
    assert_eq!(undo_steps(&harness), steps, "a gap that clamps to the one already set adds no undo step");
}

#[test]
fn a_typed_gap_that_clamps_says_so_in_the_status_line() {
    let (f, rows) = linked_rows_fixture();
    let mut harness = gap_harness(f, rows.left);
    let gap_field = number_fields(&harness) - 1;
    let status = |harness: &Harness<'_, Fixture>| harness.state().state.status.clone();

    harness.state_mut().state.set_status("untouched");
    type_number(&mut harness, gap_field, "24");
    assert_eq!(status(&harness), "untouched", "a gap inside the limits needs no notice");

    type_number(&mut harness, gap_field, "-1000");
    let limit = td_doc::mirror::gap(&harness.state().state.doc.map, &first_plane(&harness));
    assert!(limit < 0.0 && limit > -1000.0);
    assert_eq!(status(&harness), format!("Gap limited to {limit}"));

    harness.state_mut().state.set_status("untouched");
    type_number(&mut harness, gap_field, "-2000");
    assert_eq!(status(&harness), format!("Gap limited to {limit}"), "a typed gap that clamps to the one already set still says so");

    harness.state_mut().state.set_status("untouched");
    type_number(&mut harness, gap_field, &format!("{limit}"));
    assert_eq!(status(&harness), "untouched", "the exact limit is not clamped");

    type_number(&mut harness, gap_field, "100000");
    assert_eq!(status(&harness), format!("Gap limited to {}", td_doc::mirror::MAX_GAP));
}

#[test]
fn apply_mirror_greys_out_while_the_halves_are_apart() {
    let (f, rows) = linked_rows_fixture();
    let mut harness = gap_harness(f, rows.left);
    assert!(is_disabled(&harness, "Apply Mirror"), "a gap of 144 keeps it off");
    for (gap, disabled) in [(0.6, true), (0.5, false), (0.0, false), (-8.0, false), (0.75, true)] {
        let plane = first_plane(&harness);
        harness.state_mut().state.doc.edit("gap", |m, _| td_doc::mirror::set_gap(m, &plane, gap).unwrap());
        harness.run();
        assert_eq!(is_disabled(&harness, "Apply Mirror"), disabled, "gap {gap}");
        let (mut map, mut sel) = (harness.state().state.doc.map.clone(), harness.state().state.doc.selection.clone());
        let applies = td_doc::mirror::apply_mirror(&mut map, &mut sel, td_doc::symmetry::MIRROR_TOLERANCE).is_ok();
        assert_eq!(applies, !disabled, "gap {gap}: the MCP action agrees with the button");
    }

    let plane = first_plane(&harness);
    harness.state_mut().state.doc.edit("gap", |m, _| td_doc::mirror::set_gap(m, &plane, 0.0).unwrap());
    harness.run();
    harness.get_by_label("Apply Mirror").click();
    harness.run();
    assert_eq!(harness.state().actions, [Action::ApplyMirror { distance: td_doc::symmetry::MIRROR_TOLERANCE }]);
}

#[test]
fn mirror_again_shows_only_for_a_slid_half() {
    let (f, rows) = linked_rows_fixture();
    let mut harness = gap_harness(f, rows.left);
    let labels = |harness: &Harness<'_, Fixture>| -> Vec<String> {
        harness.get_all_by_role(egui::accesskit::Role::Label).filter_map(|n| n.value()).map(|v| v.to_string()).collect()
    };
    let drift_line = |harness: &Harness<'_, Fixture>| labels(harness).into_iter().find(|v| v.contains("along the mirror plane"));
    harness.get_by_label("Mirror plane X = -40");
    assert!(harness.query_by_label("Mirror Again").is_none(), "a pair on its plane has nothing to put back");
    assert_eq!(drift_line(&harness), None);

    let slide = |harness: &mut Harness<'_, Fixture>, by: DVec3| {
        harness.state_mut().state.doc.edit("slide", |m, s| ops::translate_selection(m, s, by, ops::EditOptions::default()));
        harness.run();
    };
    slide(&mut harness, DVec3::new(0.0, 9.0, 12.0));
    let line = drift_line(&harness).expect("a drift line");
    assert!(line.starts_with("half") && line.contains(" is slid 15 units ") && line.ends_with("X = -40"), "{line}");
    assert!(labels(&harness).iter().all(|v| !v.contains("off the mirror plane")), "a slide is not leaving the plane");
    assert!(harness.query_by_label_contains("Mirror plane X").is_none(), "the readout goes with the plane");
    harness.get_by_label("Mirror Again").click();
    harness.run();
    assert_eq!(harness.state().actions, [Action::MirrorAgain]);

    slide(&mut harness, DVec3::new(0.0, -9.0, -12.0));
    harness.get_by_label("Mirror plane X = -40");
    assert!(harness.query_by_label("Mirror Again").is_none(), "back on the plane");
    assert_eq!(drift_line(&harness), None);

    slide(&mut harness, DVec3::new(-7.0, 0.0, 0.0));
    harness.get_by_label("Mirror plane X = -43.5");
    assert!(harness.query_by_label("Mirror Again").is_none(), "a move across the plane only moves the plane");
    assert_eq!(drift_line(&harness), None);
}

#[test]
fn a_turned_half_says_why_its_mirror_plane_is_gone() {
    let (f, rows) = linked_rows_fixture();
    let mut harness = gap_harness(f, rows.right);
    let turn = |harness: &mut Harness<'_, Fixture>, angle: f64| {
        let by = td_core::DMat4::from_rotation_z(angle);
        harness.state_mut().state.doc.edit("turn", |m, s| ops::transform_selection(m, s, &by, ops::EditOptions::default()));
        harness.run();
    };
    let hint = " was rotated and no longer mirrors its partner. Rotate it back to set the gap or apply the mirror";
    assert!(harness.query_by_label_contains(hint).is_none());
    turn(&mut harness, 0.3);
    harness.get_by_label_contains(hint);
    assert!(harness.query_by_label("Gap").is_none() && harness.query_by_label("Mirror Again").is_none());
    turn(&mut harness, -0.3);
    harness.get_by_label("Mirror plane X = -40");
    assert!(harness.query_by_label_contains(hint).is_none());
}

#[test]
fn the_inspector_offers_apply_mirror_only_for_a_mirrored_half() {
    use td_doc::symmetry::PlaneChoice;
    let mut f = brushes_selected(2);
    let ids: Vec<NodeId> = f.state.doc.selection.nodes.iter().copied().collect();
    let (half, loose) = (ids[0], ids[1]);
    let group = f.state.doc.edit("mirror", |m, s| {
        s.clear();
        s.select_node(half);
        let layer = m.default_layer();
        let group = td_doc::ops::group_selection(m, s, "half", layer).unwrap();
        td_doc::mirror::mirror_linked(m, s, 0, &PlaneChoice::default(), 0.0).unwrap();
        group
    });
    f.state.doc.select(|_, s| {
        s.clear();
        s.select_node(loose);
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Transform").click();
    harness.run();
    assert!(harness.query_by_label("Apply Mirror").is_none(), "a brush outside the mirrored pair has no mirror to apply");
    assert!(harness.query_by_label("Mirror").is_none(), "no Mirror section for a brush outside the pair");

    harness.state_mut().state.doc.select(|_, s| {
        s.clear();
        s.select_node(group);
    });
    harness.run();
    harness.get_by_label("Apply Mirror").click();
    harness.run();
    assert_eq!(harness.state().actions, [Action::ApplyMirror { distance: td_doc::symmetry::MIRROR_TOLERANCE }]);
}

#[test]
fn the_selection_summary_counts_with_russian_plurals() {
    let _russian = td_editor::i18n::scope(td_editor::i18n::Lang::Ru);
    for (n, objects, brushes) in [
        (2, "2 объекта", "2 браша, 0 мешей"),
        (5, "5 объектов", "5 брашей, 0 мешей"),
        (11, "11 объектов", "11 брашей, 0 мешей"),
        (21, "21 объект", "21 браш, 0 мешей"),
        (22, "22 объекта", "22 браша, 0 мешей"),
    ] {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(520.0, 700.0))
            .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), brushes_selected(n));
        harness.run();
        harness.get_by_label(objects);
        harness.get_by_label(brushes);
    }
}

#[test]
fn the_selection_summary_counts_in_english() {
    for (n, objects, brushes) in [(2, "2 objects", "2 brushes, 0 meshes"), (3, "3 objects", "3 brushes, 0 meshes")] {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(520.0, 700.0))
            .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), brushes_selected(n));
        harness.run();
        harness.get_by_label(objects);
        harness.get_by_label(brushes);
    }
}

#[test]
fn a_section_opened_in_english_stays_open_after_switching_to_german() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), brushes_selected(2));
    harness.run();
    harness.get_by_label("Transform").click();
    harness.run();
    harness.get_by_label("Flip X");
    assert!(harness.query_by_label("Gameplay").is_some() && harness.query_by_label("Snap Vertices").is_some());

    let _german = td_editor::i18n::scope(td_editor::i18n::Lang::De);
    harness.run();
    harness.get_by_label("Transformation");
    harness.get_by_label("X spiegeln");
    harness.get_by_label("Gameplay");
    assert!(harness.query_by_label("Flip X").is_none());
}

#[test]
fn the_scatter_and_entity_inspectors_are_german() {
    let _german = td_editor::i18n::scope(td_editor::i18n::Lang::De);
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let (kind, items) = td_doc::scatter::preset("rocks").unwrap();
    f.state.doc.edit("add", |m, s| {
        s.select_node(m.insert(layer, NodeKind::Scatter(td_doc::Scatter::new("rocks", kind, items))));
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Scatter-Set 'rocks'");
    harness.get_by_label("Im Scatter-Panel bearbeiten").click();
    harness.run();
    assert!(matches!(harness.state().actions.as_slice(), [Action::ActivateScatter(_), Action::ShowScatterPanel]));

    let (fixture, _) = Fixture::with_light();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), fixture);
    harness.run();
    harness.get_by_label("Eigenschaften");
    harness.get_by_label("Ausgänge (I/O, 0)");
    harness.get_by_label("Code-Referenz");
    assert!(harness.query_by_label("Properties").is_none());
}

#[test]
fn the_terrain_inspector_fits_a_narrow_panel_in_every_language() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::NodeT;
    use td_editor::i18n::{Lang, scope};
    let width = 340.0;
    for lang in [Lang::En, Lang::De, Lang::Ru, Lang::Ja] {
        let _lang = scope(lang);
        let mut f = Fixture::new();
        let layer = f.state.doc.map.default_layer();
        let mut terrain = td_geom::Terrain::new(DVec3::new(-704.0, 48.0, 1312.0), [33, 17], 48.0, "dev/grey");
        terrain.layers.push(td_geom::TerrainLayer::new("nature/grass_meadow_long_name", 512.0));
        terrain.layers.push(td_geom::TerrainLayer { detile: 0.4, ..td_geom::TerrainLayer::new("rock/cliff", 1024.0) });
        let id = f.state.doc.edit("terrain", |m, _| {
            let id = m.insert(layer, NodeKind::Terrain(terrain));
            let mut set = td_doc::Scatter::new("rocks", td_doc::ScatterKind::Props, vec![td_doc::ScatterItem::new("res://rock.glb")]);
            set.targets = vec![id];
            set.instances.push(td_doc::scatter::ScatterInstance { item: 0, position: DVec3::new(-600.0, 48.0, 1330.0), angles: DVec3::ZERO, scale: 1.0 });
            m.insert(layer, NodeKind::Scatter(set));
            id
        });
        f.state.doc.selection.select_node(id);
        // Every row, the scatter checkbox, the preview and the warning draw.
        let sides = td_geom::terrain_resize::Sides { north: -2, east: 16, ..Default::default() };
        let resize = td_doc::terrain_resize::TerrainResize { sides, cell_size: Some(96.0), fill: td_geom::terrain_resize::EdgeFill::Zero, drop_scatter: true };
        f.state.terrain_resize = Some(td_editor::terrain_size::TerrainResizeDraft { id, resize });
        let mut harness = Harness::builder()
            .with_size(egui::vec2(width, 700.0))
            .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
        harness.run();

        let scatter = td_editor::i18n::tr("Scatter");
        assert!(harness.query_by_label(scatter).is_some(), "{lang:?} shows {scatter}");
        for what in ["Apply", "Reset"] {
            assert!(harness.query_by_label(td_editor::i18n::tr(what)).is_some(), "{lang:?} shows {what}");
        }

        assert!(harness.query_by_label_contains("24 x 7").is_some(), "{lang:?} shows the size after the change");

        let past: Vec<String> = harness
            .query_all(egui_kittest::kittest::By::new())
            .filter(|n| matches!(n.accesskit_node().role(), Role::Button | Role::Label | Role::SpinButton | Role::TextInput))
            .filter(|n| n.rect().max.x > width + 0.5)
            .map(|n| format!("{:?} {:?} ends at {}", n.accesskit_node().role(), n.accesskit_node().label(), n.rect().max.x))
            .collect();
        assert!(past.is_empty(), "{lang:?} draws past the {width} wide panel: {past:#?}");
    }
}

#[test]
fn the_history_draws_labels_in_german_and_keeps_them_in_english() {
    let _german = td_editor::i18n::scope(td_editor::i18n::Lang::De);
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    for label in ["Paste", "Set origin", "Connect a to b", "Add light_omni"] {
        f.state.doc.edit(label, |m, _| {
            m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::new(3.0, 5.0, 9.0), DVec3::new(70.0, 40.0, 33.0)), "dev/grey").unwrap()));
        });
    }

    let mut harness = Harness::builder().with_size(egui::vec2(360.0, 400.0)).build_ui_state(|ui, f: &mut Fixture| panels::history(ui, &mut f.state), f);
    harness.run();
    harness.get_by_label("Einfügen");
    assert!(harness.query_by_label("Paste").is_none());
    for built in ["Set origin", "Connect a to b", "Add light_omni"] {
        harness.get_by_label(built);
    }

    harness.get_by_label("▶ aktuell");
    assert_eq!(harness.state().state.doc.history.undo_labels().collect::<Vec<_>>(), ["Add light_omni", "Connect a to b", "Set origin", "Paste"]);

    harness.get_by_label("Einfügen").click();
    harness.run();
    assert_eq!(harness.state().state.doc.history.undo_labels().count(), 0, "a click undoes back to that row");
    assert_eq!(harness.state().state.doc.history.redo_labels().next(), Some("Paste"), "the redo label is still English");
    harness.get_by_label("Einfügen");
}

#[test]
fn the_browsers_say_nothing_matches_in_german() {
    let _german = td_editor::i18n::scope(td_editor::i18n::Lang::De);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::entity_browser(ui, &mut f.state, &mut f.panels, &mut f.actions), Fixture::new());
    harness.run();
    let search = harness.get_all_by_role(egui::accesskit::Role::TextInput).next().unwrap();
    search.click();
    search.type_text("zzzz");
    harness.run();
    harness.get_by_label("Keine Entitäten passen zur Suche");
    assert!(harness.query_by_label("No entities match the search").is_none());

    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::model_browser(ui, &mut f.state, &mut f.panels, &mut f.actions, None), Fixture::new());
    harness.run();
    harness.get_by_label("Keine Modelle gefunden. Lege Modelldateien unter res://models ab oder nutze Importieren…");
    assert!(harness.query_by_label("No models found. Put model files under res://models, or use Import…").is_none());
}

#[test]
fn the_face_inspector_leaves_the_material_blank_for_mixed_faces() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let mut brush = Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "dev/grey").unwrap();
    brush.faces[2].data.material = "dev/red".into();
    let id = f.state.doc.edit("add", |m, s| {
        let id = m.insert(layer, NodeKind::Brush(brush));
        s.select_face(id, 0);
        s.select_face(id, 2);
        id
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    let material_field = |h: &Harness<'_, Fixture>| h.get_all_by_role(egui::accesskit::Role::TextInput).any(|n| n.value().as_deref() == Some("dev/grey"));
    assert!(!material_field(&harness), "two materials show as mixed");

    harness.state_mut().state.doc.select(|_, s| {
        s.clear();
        s.select_face(id, 0);
        s.select_face(id, 1);
    });
    harness.run();
    assert!(material_field(&harness), "faces sharing a material name it");
}

#[test]
fn the_face_inspector_counts_faces_in_german() {
    let _german = td_editor::i18n::scope(td_editor::i18n::Lang::De);
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    f.state.doc.edit("add", |m, s| {
        let id = m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::new(5.0, 3.0, 7.0), DVec3::new(69.0, 35.0, 23.0)), "dev/grey").unwrap()));
        s.select_face(id, 0);
        s.select_face(id, 2);
    });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("2 Flächen");
    assert!(harness.query_by_label("2 faces").is_none());
}

#[test]
fn the_issues_panel_words_each_issue_in_the_current_language() {
    let german = td_editor::i18n::scope(td_editor::i18n::Lang::De);
    let f = Fixture::new();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 500.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::issues(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Keine Probleme gefunden");

    let layer = harness.state().state.doc.map.default_layer();
    harness.state_mut().state.doc.edit("add", |m, _| {
        m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::new(3.0, 5.0, 9.0), DVec3::new(70.0, 40.0, 33.0)), "").unwrap()));
        let mut lamp = td_doc::Entity::new("light");
        lamp.properties.insert("target".into(), "nobody".into());
        m.insert(layer, NodeKind::Entity(lamp));
    });
    harness.run();
    for face in 0..6 {
        harness.get_by_label_contains(&format!("Fläche {face} hat kein Material"));
    }

    harness.get_by_label_contains("Ziel 'nobody' existiert nicht");
    assert!(harness.query_by_label_contains("has no material").is_none());
    assert!(harness.query_by_label_contains("does not exist").is_none());

    let found = td_editor::validate::open_map_issues(&mut harness.state_mut().state);
    let english: Vec<&str> = found.iter().map(|i| i.message.as_str()).collect();
    assert_eq!(found.len(), 7, "{english:?}");
    assert!(english.contains(&"Face 4 has no material") && english.contains(&"target 'nobody' does not exist"), "{english:?}");
    let target = found.iter().find(|i| i.code == "missing_target").unwrap();
    assert_eq!(td_editor::validate::shown(target), "Ziel 'nobody' existiert nicht");

    drop(german);
    harness.run();
    harness.get_by_label_contains("Face 4 has no material");
    harness.get_by_label_contains("target 'nobody' does not exist");
    assert!(harness.query_by_label_contains("Fläche").is_none());
}

#[test]
fn an_issue_without_a_template_shows_its_message_in_every_language() {
    let plain = td_doc::issues::Issue::plain(None, td_doc::issues::Severity::Warning, "entity_clash", "func_door is defined more than once".into());
    let built = td_doc::issues::Issue::new(None, td_doc::issues::Severity::Info, "empty_group", "Group is empty", &[]);
    for lang in [td_editor::i18n::Lang::En, td_editor::i18n::Lang::De, td_editor::i18n::Lang::Ja] {
        let _scope = td_editor::i18n::scope(lang);
        assert_eq!(td_editor::validate::shown(&plain), "func_door is defined more than once");
    }

    let _scope = td_editor::i18n::scope(td_editor::i18n::Lang::De);
    assert_eq!(td_editor::validate::shown(&built), "Gruppe ist leer");
    assert_eq!(built.message, "Group is empty");
}

const SIZE_ORIGIN: DVec3 = DVec3::new(-96.5, 12.0, 40.25);
// The Origin row takes the first three number fields, then Cells (x, z), North, South, West, East and Cell size.
const CELLS_X: usize = 3;
const CELLS_Z: usize = 4;
const NORTH: usize = 5;
const WEST: usize = 7;
const EAST: usize = 8;
const CELL_SIZE: usize = 9;

/// A 16 x 8 cell terrain off the origin with a slope, and a scatter set on it with instances at the given x and z.
fn sized_terrain(scatter_at: &[(f64, f64)]) -> (Fixture, td_core::NodeId) {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let mut terrain = td_geom::Terrain::new(SIZE_ORIGIN, [17, 9], 32.0, "dev/grey");
    for j in 0..9 {
        for i in 0..17 {
            terrain.heights[j * 17 + i] = (4 * i + 2 * j) as f32;
        }
    }

    let id = f.state.doc.edit("terrain", |m, s| {
        let id = m.insert(layer, NodeKind::Terrain(terrain.clone()));
        let mut set = td_doc::Scatter::new("rocks", td_doc::ScatterKind::Props, vec![td_doc::ScatterItem::new("res://rock.glb")]);
        set.targets = vec![id];
        for (x, z) in scatter_at {
            let y = terrain.height_at(*x, *z).unwrap();
            set.instances.push(td_doc::scatter::ScatterInstance { item: 0, position: DVec3::new(*x, y, *z), angles: DVec3::ZERO, scale: 1.0 });
        }

        m.insert(layer, NodeKind::Scatter(set));
        s.select_node(id);
        id
    });
    (f, id)
}

fn size_harness(f: Fixture) -> Harness<'static, Fixture> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness
}

fn type_number(harness: &mut Harness<'_, Fixture>, field: usize, text: &str) {
    harness.get_all_by_role(egui::accesskit::Role::SpinButton).nth(field).unwrap().click();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run();
    harness.get_all_by_role(egui::accesskit::Role::SpinButton).nth(field).unwrap().type_text(text);
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
}

fn undo_steps(harness: &Harness<'_, Fixture>) -> usize {
    harness.state().state.doc.history.undo_labels().count()
}

fn terrain_of(harness: &Harness<'_, Fixture>, id: td_core::NodeId) -> td_geom::Terrain {
    harness.state().state.doc.map.terrain(id).unwrap().clone()
}

fn is_disabled(harness: &Harness<'_, Fixture>, label: &str) -> bool {
    use egui_kittest::kittest::NodeT;
    harness.get_by_label(label).accesskit_node().is_disabled()
}

fn instances_on(harness: &Harness<'_, Fixture>) -> usize {
    harness.state().state.doc.map.scatters().map(|(_, s)| s.instances.len()).sum()
}

#[test]
fn typing_cells_into_a_side_resizes_the_terrain_on_apply_in_one_undo_step() {
    let (f, id) = sized_terrain(&[]);
    let mut harness = size_harness(f);
    let old = terrain_of(&harness, id);
    let steps = undo_steps(&harness);
    assert!(harness.query_by_label_contains("After:").is_none(), "an untouched Size block has no preview");
    assert!(harness.query_by_label("Apply").is_none());

    type_number(&mut harness, EAST, "2");
    assert_eq!(terrain_of(&harness, id), old, "nothing changes before Apply");
    assert_eq!(undo_steps(&harness), steps);
    harness.get_by_label_contains("After: 18 x 8 cells, 576 x 256 units");
    harness.get_by_label("Apply").click();
    harness.run();

    let grown = terrain_of(&harness, id);
    assert_eq!(grown.resolution, [19, 9]);
    assert_eq!(grown.origin, old.origin, "growing east leaves the origin");
    assert_eq!(grown.heights[..17], old.heights[..17], "the first row keeps its heights");
    assert_eq!(undo_steps(&harness), steps + 1);
    assert_eq!(harness.state().state.doc.history.undo_labels().next(), Some("Resize Terrain"));
    assert!(harness.state().state.status.contains("18 x 8 cells"), "{}", harness.state().state.status);
    assert_eq!(harness.state().state.terrain_resize, None);
    assert!(harness.query_by_label_contains("After:").is_none());

    harness.state_mut().state.doc.undo();
    harness.run();
    assert_eq!(terrain_of(&harness, id), old, "undo restores the terrain");
    harness.state_mut().state.doc.redo();
    assert_eq!(terrain_of(&harness, id), grown, "redo repeats the resize");
}

#[test]
fn west_and_north_move_the_origin_by_whole_cells() {
    let (f, id) = sized_terrain(&[]);
    let mut harness = size_harness(f);
    type_number(&mut harness, WEST, "3");
    type_number(&mut harness, NORTH, "-1");
    harness.get_by_label("Apply").click();
    harness.run();
    let t = terrain_of(&harness, id);
    assert_eq!(t.resolution, [20, 8]);
    assert_eq!(t.origin, SIZE_ORIGIN + DVec3::new(-96.0, 0.0, 32.0));
    // The first kept row is the old second row, its three new columns repeat the old first column.
    assert_eq!(t.heights[..5], [2.0, 2.0, 2.0, 2.0, 6.0]);
}

#[test]
fn reset_puts_the_draft_back_to_no_change() {
    let (f, id) = sized_terrain(&[]);
    let mut harness = size_harness(f);
    let old = terrain_of(&harness, id);
    let steps = undo_steps(&harness);
    type_number(&mut harness, EAST, "2");
    type_number(&mut harness, CELL_SIZE, "64");
    assert!(harness.state().state.terrain_resize.is_some());
    harness.get_by_label("Reset").click();
    harness.run();
    assert_eq!(harness.state().state.terrain_resize, None);
    assert!(harness.query_by_label_contains("After:").is_none());
    assert!(harness.query_by_label("Apply").is_none());
    assert_eq!(terrain_of(&harness, id), old);
    assert_eq!(undo_steps(&harness), steps);
}

#[test]
fn typing_a_cell_total_splits_the_difference_and_the_odd_cell_goes_east_or_south() {
    use td_geom::terrain_resize::Sides;
    let (f, _) = sized_terrain(&[]);
    let mut harness = size_harness(f);
    let sides = |harness: &Harness<'_, Fixture>| harness.state().state.terrain_resize.map(|d| d.resize.sides);
    type_number(&mut harness, CELLS_X, "21");
    assert_eq!(sides(&harness), Some(Sides { west: 2, east: 3, ..Sides::default() }));
    type_number(&mut harness, CELLS_Z, "5");
    assert_eq!(sides(&harness), Some(Sides { west: 2, east: 3, north: -1, south: -2 }));
    type_number(&mut harness, CELLS_X, "16");
    assert_eq!(sides(&harness), Some(Sides { north: -1, south: -2, ..Sides::default() }), "typing the old total clears that axis");
    type_number(&mut harness, WEST, "4");
    assert_eq!(sides(&harness).map(|s| (s.west, s.east)), Some((4, 0)));
    harness.get_by_label("Reset").click();
    harness.run();
    type_number(&mut harness, CELLS_Z, "8");
    assert_eq!(sides(&harness), None, "the old total is no change");
}

#[test]
fn a_draft_the_terrain_cannot_take_says_why_and_disables_apply() {
    let (f, id) = sized_terrain(&[]);
    let mut harness = size_harness(f);
    let old = terrain_of(&harness, id);
    type_number(&mut harness, CELLS_Z, "0");
    harness.get_by_label_contains("at least 1 cell along each axis");
    assert!(is_disabled(&harness, "Apply"));
    type_number(&mut harness, CELLS_Z, "1");
    assert!(harness.query_by_label_contains("at least 1 cell along each axis").is_none(), "1 cell is allowed");
    harness.get_by_label_contains("After: 16 x 1 cells");
    assert!(!is_disabled(&harness, "Apply"));

    harness.get_by_label("Reset").click();
    harness.run();
    type_number(&mut harness, EAST, "2033");
    harness.get_by_label_contains("at most 2048 cells");
    assert!(is_disabled(&harness, "Apply"));
    type_number(&mut harness, EAST, "2032");
    harness.get_by_label_contains("After: 2048 x 8 cells");
    assert!(!is_disabled(&harness, "Apply"), "exactly 2048 cells is allowed");

    // Four cells are left by the count, but none of the old ones.
    type_number(&mut harness, EAST, "4");
    type_number(&mut harness, WEST, "-16");
    harness.get_by_label_contains("keep at least 1 cell");
    assert!(is_disabled(&harness, "Apply"));
    type_number(&mut harness, WEST, "-15");
    harness.get_by_label_contains("After: 5 x 8 cells");
    assert!(!is_disabled(&harness, "Apply"));
    assert_eq!(terrain_of(&harness, id), old);
}

#[test]
fn removing_ground_names_the_scatter_it_takes_and_the_checkbox_keeps_it() {
    // The terrain spans x from -96.5 to 415.5, so 4 cells off the east side remove everything past x 287.5.
    let spots = [(300.0, 100.0), (400.0, 200.0), (0.0, 100.0)];
    let (f, _) = sized_terrain(&spots);
    let mut harness = size_harness(f);
    type_number(&mut harness, EAST, "2");
    assert!(harness.query_by_label_contains("scatter instance").is_none(), "growing removes nothing");
    type_number(&mut harness, EAST, "-4");
    harness.get_by_label_contains("Remove 2 scatter instances");
    harness.get_by_label("Apply").click();
    harness.run();
    assert_eq!(instances_on(&harness), 1, "the two on the removed strip are gone");

    let (f, _) = sized_terrain(&spots);
    let mut harness = size_harness(f);
    type_number(&mut harness, EAST, "-4");
    harness.get_by_label_contains("Remove 2 scatter instances").click();
    harness.run();
    harness.get_by_label_contains("Remove 2 scatter instances");
    harness.get_by_label("Apply").click();
    harness.run();
    assert_eq!(instances_on(&harness), 3, "unchecked keeps them");

    let (f, _) = sized_terrain(&[(300.0, 100.0)]);
    let mut harness = size_harness(f);
    type_number(&mut harness, EAST, "-4");
    harness.get_by_label_contains("Remove 1 scatter instance on");
}

#[test]
fn apply_stays_put_while_the_rows_below_it_come_and_go() {
    let (f, _) = sized_terrain(&[(300.0, 100.0)]);
    let mut harness = size_harness(f);
    let apply_y = |harness: &Harness<'_, Fixture>| harness.get_by_label("Apply").rect().top();
    type_number(&mut harness, EAST, "-1");
    assert!(harness.query_by_label_contains("scatter instance").is_none());
    let y = apply_y(&harness);
    type_number(&mut harness, EAST, "-4");
    harness.get_by_label_contains("Remove 1 scatter instance on");
    assert_eq!(apply_y(&harness), y);
    type_number(&mut harness, CELL_SIZE, "36");
    harness.get_by_label_contains("Fine detail is lost");
    harness.get_by_label_contains("Whole cells");
    assert_eq!(apply_y(&harness), y);
}

#[test]
fn the_detail_warning_shows_only_when_the_cells_grow() {
    let (f, id) = sized_terrain(&[]);
    let mut harness = size_harness(f);
    type_number(&mut harness, CELL_SIZE, "64");
    harness.get_by_label_contains("Fine detail is lost, cells grow from 32 to 64 units");
    harness.get_by_label_contains("After: 8 x 4 cells, 512 x 256 units");
    assert!(harness.query_by_label_contains("Whole cells").is_none(), "64 fits the extent");
    type_number(&mut harness, CELL_SIZE, "16");
    assert!(harness.query_by_label_contains("Fine detail").is_none());
    harness.get_by_label_contains("After: 32 x 16 cells, 512 x 256 units");
    type_number(&mut harness, CELL_SIZE, "32");
    assert_eq!(harness.state().state.terrain_resize, None, "the old cell size is no change");
    type_number(&mut harness, CELL_SIZE, "33");
    harness.get_by_label_contains("Fine detail is lost, cells grow from 32 to 33 units");
    harness.get_by_label_contains("Whole cells change the size by +16 x +8 units");
    type_number(&mut harness, CELL_SIZE, "36");
    harness.get_by_label_contains("Whole cells change the size by -8 x -4 units");
    type_number(&mut harness, CELL_SIZE, "33");
    harness.get_by_label("Apply").click();
    harness.run();
    assert_eq!(terrain_of(&harness, id).cell_size, 33.0);
}

#[test]
fn selecting_something_else_drops_the_draft() {
    let pick = |harness: &mut Harness<'_, Fixture>, id: td_core::NodeId| {
        let selection = &mut harness.state_mut().state.doc.selection;
        selection.clear();
        selection.select_node(id);
        harness.run();
    };
    let (f, first) = sized_terrain(&[]);
    let mut harness = size_harness(f);
    let layer = harness.state().state.doc.map.default_layer();
    let second =
        harness.state_mut().state.doc.edit("terrain", |m, _| m.insert(layer, NodeKind::Terrain(td_geom::Terrain::new(DVec3::ZERO, [9, 9], 64.0, "dev/grey"))));
    let brush = harness
        .state_mut()
        .state
        .doc
        .edit("brush", |m, _| m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::ZERO, DVec3::splat(32.0)), "wood").unwrap())));
    type_number(&mut harness, EAST, "2");
    assert_eq!(harness.state().state.terrain_resize.map(|d| d.id), Some(first));

    pick(&mut harness, second);
    assert_eq!(harness.state().state.terrain_resize, None, "another terrain starts clean");
    assert!(harness.query_by_label_contains("After:").is_none());

    pick(&mut harness, first);
    type_number(&mut harness, EAST, "2");
    pick(&mut harness, brush);
    pick(&mut harness, first);
    assert_eq!(harness.state().state.terrain_resize, None, "going back does not bring the draft back");
    assert!(harness.query_by_label_contains("After:").is_none());
}

#[test]
fn a_locked_terrain_cannot_be_resized() {
    let (f, id) = sized_terrain(&[]);
    let mut harness = size_harness(f);
    harness.state_mut().state.doc.edit("lock", |m, _| m.get_mut(id).unwrap().locked = true);
    type_number(&mut harness, EAST, "2");
    harness.get_by_label_contains("hidden or locked");
    assert!(is_disabled(&harness, "Apply"));
    let old = terrain_of(&harness, id);
    harness.get_by_label("Apply").click();
    harness.run();
    assert_eq!(terrain_of(&harness, id), old);

    harness.state_mut().state.doc.edit("unlock", |m, _| m.get_mut(id).unwrap().locked = false);
    harness.run();
    assert!(!is_disabled(&harness, "Apply"));
}

fn symmetry_harness(f: Fixture) -> Harness<'static, Fixture> {
    symmetry_bar(f, false)
}

fn symmetry_bar(f: Fixture, blend: bool) -> Harness<'static, Fixture> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 120.0))
        .build_ui_state(move |ui, f: &mut Fixture| drop(ui.horizontal(|ui| td_editor::symmetry::options(ui, &mut f.state, blend))), f);
    harness.run();
    harness
}

fn pick_menu(harness: &mut Harness<'_, Fixture>, menu: &str, item: &str) {
    harness.get_by_value(menu).click();
    harness.run();
    harness.get_by_label(item).click();
    harness.run();
}

fn number_fields(harness: &Harness<'_, Fixture>) -> usize {
    harness.query_all_by_role(egui::accesskit::Role::SpinButton).count()
}

/// A terrain at the middle (175.5, 184.25) and a second one at (880.0, 590.0), the first selected.
fn symmetry_fixture() -> (Fixture, td_core::NodeId, td_core::NodeId) {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let (a, b) = f.state.doc.edit("terrains", |m, s| {
        let a = m.insert(layer, NodeKind::Terrain(td_geom::Terrain::new(DVec3::new(-96.5, 12.0, 40.25), [18, 10], 32.0, "dev/grey")));
        let b = m.insert(layer, NodeKind::Terrain(td_geom::Terrain::new(DVec3::new(800.0, 0.0, 500.0), [6, 4], 32.0, "dev/grey")));
        s.select_node(a);
        (a, b)
    });
    (f, a, b)
}

#[test]
fn the_symmetry_menus_show_only_what_the_setting_needs() {
    use td_doc::symmetry::{Symmetry, SymmetryAxes, SymmetryCenter};
    let (f, _, _) = symmetry_fixture();
    let mut harness = symmetry_harness(f);
    assert_eq!(harness.state().state.symmetry, Symmetry::OFF);
    harness.get_by_value("symmetry off");
    assert!(harness.query_by_value("terrain center").is_none(), "no center menu while symmetry is off");
    assert_eq!(number_fields(&harness), 0);

    pick_menu(&mut harness, "symmetry off", "X and Z");
    assert_eq!(harness.state().state.symmetry.axes, SymmetryAxes::Xz);
    harness.get_by_value("symmetry X and Z");
    harness.get_by_value("terrain center");
    assert_eq!(number_fields(&harness), 0, "no fields before a custom center");

    pick_menu(&mut harness, "terrain center", "world origin");
    assert_eq!(harness.state().state.symmetry.center, SymmetryCenter::World);
    assert_eq!(number_fields(&harness), 0);

    pick_menu(&mut harness, "symmetry X and Z", "X");
    assert_eq!(harness.state().state.symmetry.axes, SymmetryAxes::X);
    harness.get_by_value("symmetry X");

    pick_menu(&mut harness, "symmetry X", "Z");
    assert_eq!(harness.state().state.symmetry.axes, SymmetryAxes::Z);
    harness.get_by_value("symmetry Z");

    pick_menu(&mut harness, "symmetry Z", "off");
    assert_eq!(harness.state().state.symmetry.axes, SymmetryAxes::Off);
    harness.get_by_value("symmetry off");
    assert!(harness.query_by_value("world origin").is_none(), "turning it off hides the center menu");
}

#[test]
fn the_custom_center_starts_where_the_planes_were_and_takes_typed_positions() {
    use td_doc::symmetry::SymmetryCenter;
    let (f, _, _) = symmetry_fixture();
    let mut harness = symmetry_harness(f);
    pick_menu(&mut harness, "symmetry off", "X and Z");
    pick_menu(&mut harness, "terrain center", "custom");
    let s = harness.state().state.symmetry;
    assert_eq!(s.center, SymmetryCenter::Custom);
    assert_eq!((s.x, s.z), (175.5, 184.25), "the first terrain's middle, so the plane does not jump");
    assert_eq!(number_fields(&harness), 2);

    type_number(&mut harness, 1, "-96.5");
    type_number(&mut harness, 0, "300");
    let s = harness.state().state.symmetry;
    assert_eq!((s.x, s.z), (300.0, -96.5));

    pick_menu(&mut harness, "custom", "world origin");
    assert_eq!(number_fields(&harness), 0);
    pick_menu(&mut harness, "world origin", "custom");
    let s = harness.state().state.symmetry;
    assert_eq!((s.x, s.z), (0.0, 0.0), "from the world origin the planes were at zero");

    pick_menu(&mut harness, "custom", "terrain center");
    assert_eq!(harness.state().state.symmetry.center, SymmetryCenter::Terrain);
    assert_eq!(number_fields(&harness), 0);
}

#[test]
fn one_axis_shows_one_field_and_the_selection_picks_the_terrain() {
    let (mut f, _, b) = symmetry_fixture();
    f.state.doc.select(|_, s| {
        s.clear();
        s.select_node(b);
    });
    let mut harness = symmetry_harness(f);
    pick_menu(&mut harness, "symmetry off", "X");
    pick_menu(&mut harness, "terrain center", "custom");
    assert_eq!(number_fields(&harness), 1, "X alone has an x field only");
    assert_eq!(harness.state().state.symmetry.x, 880.0, "the selected terrain, not the first in the map");

    pick_menu(&mut harness, "symmetry X", "Z");
    assert_eq!(number_fields(&harness), 1, "Z alone has a z field only");
    type_number(&mut harness, 0, "42.5");
    assert_eq!(harness.state().state.symmetry.z, 42.5);
    assert_eq!(harness.state().state.symmetry.x, 880.0, "the hidden x stays");
}

#[test]
fn the_custom_center_without_a_terrain_starts_at_the_displacements_middle() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let mut brush = Brush::from_aabb(&Aabb::new(DVec3::new(-90.5, 0.0, 25.25), DVec3::new(69.5, 16.0, 185.25)), "dev/grey").unwrap();
    let top = brush.faces.iter().position(|face| face.plane.normal.y > 0.9).unwrap();
    brush.faces[top].data.disp = Some(td_geom::displacement::Displacement::new(2));
    f.state.doc.edit("brush", |m, _| m.insert(layer, NodeKind::Brush(brush)));
    let mut harness = symmetry_harness(f);
    pick_menu(&mut harness, "symmetry off", "Z");
    pick_menu(&mut harness, "terrain center", "custom");
    let s = harness.state().state.symmetry;
    assert_eq!((s.x, s.z), (-10.5, 105.25), "the displacement's middle, both fields so a later axis change has a sensible value");

    let mut empty = symmetry_harness(Fixture::new());
    pick_menu(&mut empty, "symmetry off", "X and Z");
    pick_menu(&mut empty, "terrain center", "custom");
    let s = empty.state().state.symmetry;
    assert_eq!((s.x, s.z), (0.0, 0.0), "nothing to mirror, nothing to prefill from");
}

#[test]
fn the_custom_center_in_the_blend_bar_starts_at_the_blend_faces_middle() {
    let fixture = || {
        let mut f = Fixture::new();
        let layer = f.state.doc.map.default_layer();
        let mut floor = Brush::from_aabb(&Aabb::new(DVec3::new(-90.5, 0.0, 25.25), DVec3::new(69.5, 16.0, 185.25)), "dev/grey").unwrap();
        let top = floor.faces.iter().position(|face| face.plane.normal.y > 0.9).unwrap();
        floor.faces[top].data.props.insert(td_doc::blend::BLEND_MATERIAL.into(), "dev/red".into());
        f.state.doc.edit("floor", |m, _| m.insert(layer, NodeKind::Brush(floor)));
        f
    };

    let mut blend = symmetry_bar(fixture(), true);
    pick_menu(&mut blend, "symmetry off", "X and Z");
    pick_menu(&mut blend, "terrain center", "custom");
    let s = blend.state().state.symmetry;
    assert_eq!((s.x, s.z), (-10.5, 105.25), "the blend face's middle, where the Blend planes were drawn");

    let mut sculpt = symmetry_bar(fixture(), false);
    pick_menu(&mut sculpt, "symmetry off", "X and Z");
    pick_menu(&mut sculpt, "terrain center", "custom");
    let s = sculpt.state().state.symmetry;
    assert_eq!((s.x, s.z), (0.0, 0.0), "Sculpt does not edit blend faces");
}

fn edit_symmetry_bar(tool: ToolKind) -> Harness<'static, Fixture> {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let brush = Brush::from_aabb(&Aabb::new(DVec3::new(40.25, -8.0, 12.5), DVec3::new(104.25, 24.0, 76.5)), "dev/grey").unwrap();
    let mesh = td_geom::mesh_shapes::cuboid(&Aabb::new(DVec3::new(-300.5, 4.0, 90.0), DVec3::new(-220.5, 36.0, 118.0)), "dev/grey");
    f.state.doc.edit("add", |m, s| {
        let b = m.insert(layer, NodeKind::Brush(brush));
        let id = m.insert(layer, NodeKind::Mesh(mesh));
        s.select_node(if tool == ToolKind::Mesh { id } else { b });
    });
    f.state.tool = tool;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 120.0))
        .build_ui_state(|ui, f: &mut Fixture| drop(ui.horizontal(|ui| td_editor::symmetry::edit_options(ui, &mut f.state))), f);
    harness.run();
    harness
}

#[test]
fn the_vertex_and_mesh_bars_show_only_what_the_edit_symmetry_needs() {
    use td_doc::symmetry::{EditSymmetry, PlaneAt};
    for tool in [ToolKind::Vertex, ToolKind::Mesh] {
        let mut harness = edit_symmetry_bar(tool);
        assert_eq!(harness.state().state.edit_symmetry, EditSymmetry::OFF);
        harness.get_by_value("symmetry off");
        assert!(harness.query_by_value("selection center").is_none(), "no plane menu while symmetry is off");
        assert!(harness.query_by_label("Symmetry Plane").is_none());
        assert_eq!(number_fields(&harness), 0);

        for (item, axis) in [("X", 0), ("Y", 1), ("Z", 2)] {
            let shown = harness.state().state.edit_symmetry.axis.map_or("symmetry off".to_string(), |a| format!("symmetry {}", ["X", "Y", "Z"][a]));
            pick_menu(&mut harness, &shown, item);
            assert_eq!(harness.state().state.edit_symmetry.axis, Some(axis));
            harness.get_by_value(&format!("symmetry {item}"));
            harness.get_by_value("selection center");
            harness.get_by_label("Symmetry Plane");
            assert_eq!(number_fields(&harness), 0, "the field is only for custom");
        }

        pick_menu(&mut harness, "selection center", "world origin");
        assert_eq!(harness.state().state.edit_symmetry.plane.at, PlaneAt::World);
        assert_eq!(number_fields(&harness), 0);
        pick_menu(&mut harness, "world origin", "custom");
        assert_eq!(harness.state().state.edit_symmetry.plane.at, PlaneAt::Custom);
        assert_eq!(number_fields(&harness), 1);
        assert_eq!(harness.state().state.edit_symmetry.plane.custom, 0.0, "from the world origin the plane was at zero");

        type_number(&mut harness, 0, "-37.5");
        assert_eq!(harness.state().state.edit_symmetry.plane.custom, -37.5);
        assert_eq!(harness.state().state.edit_symmetry.axis, Some(2), "typing keeps the axis");

        pick_menu(&mut harness, "symmetry Z", "off");
        assert_eq!(harness.state().state.edit_symmetry.axis, None);
        assert!(harness.query_by_value("custom").is_none(), "the plane menu hides again");
        assert!(harness.query_by_label("Symmetry Plane").is_none(), "and its label");
        assert_eq!(number_fields(&harness), 0);
        assert_eq!(harness.state().state.edit_symmetry.plane.custom, -37.5, "the typed spot is kept for next time");
    }
}

#[test]
fn the_custom_edit_plane_starts_where_the_middle_plane_was() {
    let cases = [(ToolKind::Vertex, 72.25, 8.0, 44.5), (ToolKind::Mesh, -260.5, 20.0, 104.0)];
    for (tool, x, y, z) in cases {
        for (item, want) in [("X", x), ("Y", y), ("Z", z)] {
            let mut harness = edit_symmetry_bar(tool);
            pick_menu(&mut harness, "symmetry off", item);
            pick_menu(&mut harness, "selection center", "custom");
            assert_eq!(harness.state().state.edit_symmetry.plane.custom, want, "{tool:?} {item}: the middle of what is edited, so the plane does not jump");
        }
    }
}

/// A mirrored pair of groups, each holding two differently sized brushes off the origin, and a plain group beside them.
struct LinkedRows {
    left: NodeId,
    right: NodeId,
    left_brushes: Vec<NodeId>,
    right_brushes: Vec<NodeId>,
    plain: NodeId,
    plain_child: NodeId,
    plain_lid: NodeId,
}

fn linked_rows_fixture() -> (Fixture, LinkedRows) {
    use td_doc::symmetry::{PlaneAt, PlaneChoice};
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let rows = f.state.doc.edit("add", |m, s| {
        let cube =
            |m: &mut td_doc::Map, min: DVec3, size: DVec3| m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(min, min + size), "dev/grey").unwrap()));
        let a = cube(m, DVec3::new(32.0, 96.0, 16.0), DVec3::new(64.0, 32.0, 48.0));
        let b = cube(m, DVec3::new(160.0, 64.0, 0.0), DVec3::new(32.0, 96.0, 24.0));
        s.clear();
        s.nodes.extend([a, b]);
        let left = ops::group_selection(m, s, "half", layer).unwrap();
        let (copies, _) = td_doc::mirror::mirror_linked(m, s, 0, &PlaneChoice { at: PlaneAt::Custom, custom: -40.0 }, 0.0).unwrap();
        let right = copies[0];
        let kids = |m: &td_doc::Map, g: NodeId| m.get(g).unwrap().children.clone();
        let plain_child = cube(m, DVec3::new(512.0, 320.0, 64.0), DVec3::splat(48.0));
        let plain_lid = cube(m, DVec3::new(500.0, 368.0, 70.0), DVec3::new(72.0, 8.0, 40.0));
        s.clear();
        s.nodes.extend([plain_child, plain_lid]);
        let plain = ops::group_selection(m, s, "crate", layer).unwrap();
        s.clear();
        LinkedRows { left, right, left_brushes: kids(m, left), right_brushes: kids(m, right), plain, plain_child, plain_lid }
    });
    (f, rows)
}

fn outliner_harness(f: Fixture) -> Harness<'static, Fixture> {
    // Frames this close together keep two clicks inside egui's double click delay.
    Harness::builder()
        .with_size(egui::vec2(360.0, 500.0))
        .with_step_dt(0.02)
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), f)
}

fn reveal_rows(harness: &mut Harness<'_, Fixture>, ids: &[NodeId]) {
    for id in ids {
        harness.state_mut().state.outliner_reveal = Some(*id);
        harness.run();
    }
}

fn selection(harness: &Harness<'_, Fixture>) -> Vec<NodeId> {
    harness.state().state.doc.selection.nodes.iter().copied().collect()
}

fn row_label(harness: &Harness<'_, Fixture>, id: NodeId) -> String {
    harness.state().state.doc.map.get(id).unwrap().name()
}

#[test]
fn outliner_drag_of_a_closed_groups_child_row_moves_the_row_alone() {
    let (f, r) = linked_rows_fixture();
    let layer = f.state.doc.map.default_layer();
    let mut harness = outliner_harness(f);
    harness.run();
    reveal_rows(&mut harness, &[r.plain_child]);
    let from = harness.get_by_label(&row_label(&harness, r.plain_child)).rect().center();
    let to = harness.get_by_label_contains(&row_label(&harness, layer)).rect().center();
    drag_through(&mut harness, &[from, from + egui::vec2(0.0, 12.0), to]);
    let map = &harness.state().state.doc.map;
    assert_eq!(map.get(r.plain_child).unwrap().parent, Some(layer), "the row leaves its group");
    assert_eq!(map.get(r.plain_lid).unwrap().parent, Some(r.plain), "the rest of the group stays");
    assert_eq!(map.get(r.plain).unwrap().parent, Some(layer));
}

#[test]
fn outliner_drag_of_a_closed_linked_halfs_row_moves_the_half_whole() {
    let (f, r) = linked_rows_fixture();
    let mut harness = outliner_harness(f);
    harness.run();
    reveal_rows(&mut harness, &[r.left_brushes[0], r.plain_child]);
    let from = harness.get_all_by_label(&row_label(&harness, r.left_brushes[0])).next().unwrap().rect().center();
    let to = harness.get_by_label(&row_label(&harness, r.plain_child)).rect().center();
    drag_through(&mut harness, &[from, from + egui::vec2(0.0, 12.0), to]);
    let map = &harness.state().state.doc.map;
    assert_eq!(map.get(r.left).unwrap().parent, Some(r.plain), "the whole half moves into the crate");
    assert_eq!(map.get(r.left_brushes[0]).unwrap().parent, Some(r.left));
}

#[test]
fn outliner_click_inside_a_closed_linked_half_selects_the_half() {
    let (f, r) = linked_rows_fixture();
    let mut harness = outliner_harness(f);
    harness.run();
    let all: Vec<NodeId> = [r.left_brushes.clone(), r.right_brushes.clone(), vec![r.plain_child, r.plain_lid]].concat();
    reveal_rows(&mut harness, &all);
    let brush = row_label;

    let label = brush(&harness, r.left_brushes[1]);
    harness.get_all_by_label(&label).next().unwrap().click();
    harness.run();
    assert_eq!(selection(&harness), [r.left], "a row inside a closed linked half selects exactly the half");

    let label = brush(&harness, r.right_brushes[0]);
    harness.get_all_by_label(&label).next().unwrap().click_modifiers(egui::Modifiers::COMMAND);
    harness.run();
    let mut both = selection(&harness);
    both.sort();
    assert_eq!(both, [r.left, r.right], "Ctrl click adds the other half");

    harness.get_all_by_label(&brush(&harness, r.right_brushes[1])).next().unwrap().click_modifiers(egui::Modifiers::COMMAND);
    harness.run();
    assert_eq!(selection(&harness), [r.left], "Ctrl click on another row of a selected half toggles the whole half off");

    let label = brush(&harness, r.plain_child);
    harness.get_by_label(&label).click();
    harness.run();
    assert_eq!(selection(&harness), [r.plain], "a plain group's child row selects the closed group");

    harness.get_all_by_label(&brush(&harness, r.left_brushes[0])).next().unwrap().click_modifiers(egui::Modifiers::COMMAND);
    harness.run();
    let mut both = selection(&harness);
    both.sort();
    assert_eq!(both, [r.left, r.plain], "Ctrl click adds a linked half next to the plain group");
    harness.get_by_label(&brush(&harness, r.plain_lid)).click_modifiers(egui::Modifiers::COMMAND);
    harness.run();
    assert_eq!(selection(&harness), [r.left], "Ctrl click on the other child row toggles the whole plain group off");
    // Waits out the double click delay, so the second click on this row is no double click.
    harness.run_steps(20);
    harness.get_by_label(&brush(&harness, r.plain_lid)).click_modifiers(egui::Modifiers::COMMAND);
    harness.run();
    let mut both = selection(&harness);
    both.sort();
    assert_eq!(both, [r.left, r.plain], "and back on");

    harness.get_by_label(&brush(&harness, r.plain_child)).click();
    harness.run();
    harness.get_by_label(&brush(&harness, r.plain_lid)).click_modifiers(egui::Modifiers::SHIFT);
    harness.run();
    assert_eq!(selection(&harness), [r.plain], "a Shift range over the plain group's child rows holds the group once");

    harness.get_all_by_label(&brush(&harness, r.left_brushes[0])).next().unwrap().click();
    harness.run();
    harness.get_all_by_label(&brush(&harness, r.right_brushes[1])).next().unwrap().click_modifiers(egui::Modifiers::SHIFT);
    harness.run();
    let mut range = selection(&harness);
    range.sort();
    assert_eq!(range, [r.left, r.right], "a Shift range over rows of both halves holds each half once");

    harness.get_all_by_label(&brush(&harness, r.right_brushes[0])).next().unwrap().click_secondary();
    harness.run();
    assert_eq!(selection(&harness), [r.right], "a right click on an unselected row inside a half selects the half");
}

#[test]
fn outliner_click_selects_the_row_itself_once_the_half_is_open() {
    let (f, r) = linked_rows_fixture();
    let mut harness = outliner_harness(f);
    harness.run();
    reveal_rows(&mut harness, &[r.left_brushes[0], r.right_brushes[0]]);
    harness.state_mut().state.open_groups.push(r.left);
    harness.run();
    let label = row_label(&harness, r.left_brushes[1]);
    harness.get_all_by_label(&label).next().unwrap().click();
    harness.run();
    assert_eq!(selection(&harness), [r.left_brushes[1]], "inside an opened half the row is the target");
    let label = row_label(&harness, r.right_brushes[1]);
    harness.get_all_by_label(&label).next().unwrap().click();
    harness.run();
    assert_eq!(selection(&harness), [r.right], "the other half is still closed");
    assert!(harness.state().state.open_groups.is_empty(), "a row outside the open half closes it");

    harness.get_all_by_label(&row_label(&harness, r.left_brushes[1])).next().unwrap().click();
    harness.run();
    assert_eq!(selection(&harness), [r.left], "which makes the half whole again");
}

#[test]
fn outliner_click_inside_an_open_group_keeps_it_open() {
    let (f, r) = linked_rows_fixture();
    let mut harness = outliner_harness(f);
    harness.run();
    reveal_rows(&mut harness, &[r.left_brushes[0], r.plain_child]);
    harness.state_mut().state.open_groups.push(r.left);
    harness.run();
    harness.get_all_by_label(&row_label(&harness, r.left_brushes[0])).next().unwrap().click();
    harness.run();
    assert_eq!(harness.state().state.open_groups, [r.left]);
    assert_eq!(selection(&harness), [r.left_brushes[0]]);

    harness.get_all_by_label(&row_label(&harness, r.plain_child)).next().unwrap().click();
    harness.run();
    assert!(harness.state().state.open_groups.is_empty(), "a plain group's row is outside the open half");
    assert_eq!(selection(&harness), [r.plain]);
}

#[test]
fn outliner_double_click_opens_the_group_and_reaches_the_row() {
    let (f, r) = linked_rows_fixture();
    let mut harness = outliner_harness(f);
    harness.run();
    reveal_rows(&mut harness, &[r.left_brushes[0], r.right_brushes[0], r.plain_child]);
    let double = |h: &mut Harness<'_, Fixture>, id: NodeId| {
        let label = row_label(h, id);
        // Two pairs of clicks closer than twice the delay would make the second pair a triple click.
        h.run_steps(40);
        // Both halves are named alike, the second one is the later row.
        h.get_all_by_label(&label).last().unwrap().click();
        h.step();
        h.get_all_by_label(&label).last().unwrap().click();
        h.run();
    };

    harness.state_mut().state.status = "Closed group Crate".into();
    double(&mut harness, r.left_brushes[1]);
    assert_eq!(harness.state().state.open_groups, [r.left]);
    assert_eq!(selection(&harness), [r.left_brushes[1]], "the brush itself is selected, not the half");
    assert!(harness.state().state.status.starts_with("Opened group"), "{}", harness.state().state.status);

    double(&mut harness, r.right);
    assert_eq!(harness.state().state.open_groups, [r.right], "opening another half closes the first one");
    assert!(selection(&harness).is_empty(), "a group row opens the group and clears the selection");
    let status = harness.state().state.status.clone();
    assert!(status.starts_with("Opened group") && status.ends_with("click a part to select it"), "{status}");

    let rows = |h: &Harness<'_, Fixture>| h.query_all_by_label(&row_label(h, r.right_brushes[0])).count();
    let shown = rows(&harness);
    assert!(shown > 0);
    double(&mut harness, r.right);
    assert_eq!(harness.state().state.open_groups, [r.right], "a second double click does not push it again");
    assert!(rows(&harness) < shown, "it folds the open group's row instead");
    double(&mut harness, r.right);
    assert_eq!(rows(&harness), shown, "and the next one unfolds it");

    double(&mut harness, r.plain);
    assert_eq!(harness.state().state.open_groups, [r.plain], "a plain group opens too and closes the half");
}

#[test]
fn outliner_double_click_outside_an_open_half_leaves_only_its_own_group_open() {
    let (f, r) = linked_rows_fixture();
    let mut harness = outliner_harness(f);
    harness.run();
    reveal_rows(&mut harness, &[r.left_brushes[0], r.plain_child]);
    harness.state_mut().state.open_groups.push(r.left);
    harness.run();
    let label = row_label(&harness, r.plain_child);
    harness.run_steps(40);
    harness.get_by_label(&label).click();
    harness.step();
    harness.get_by_label(&label).click();
    harness.run();
    assert_eq!(harness.state().state.open_groups, [r.plain]);
    assert_eq!(selection(&harness), [r.plain_child]);
}

#[test]
fn outliner_double_click_that_only_closes_another_group_keeps_the_fold() {
    let (f, r) = linked_rows_fixture();
    let mut harness = outliner_harness(f);
    harness.run();
    reveal_rows(&mut harness, &[r.left_brushes[0]]);
    harness.state_mut().state.open_groups.push(r.left);
    harness.run();
    let label = row_label(&harness, r.left);
    let shown = |h: &Harness<'_, Fixture>| h.query_all_by_label(&row_label(h, r.left_brushes[0])).count();
    let before = shown(&harness);
    harness.run_steps(40);
    harness.get_all_by_label(&label).next().unwrap().click();
    harness.step();
    harness.state_mut().state.open_groups.push(r.plain);
    harness.get_all_by_label(&label).next().unwrap().click();
    harness.run();
    assert_eq!(harness.state().state.open_groups, [r.left]);
    assert!(harness.state().state.status.starts_with("Closed group"), "{}", harness.state().state.status);
    assert_eq!(selection(&harness), [r.left]);
    assert_eq!(shown(&harness), before, "closing the crate does not also fold the half");
}

#[test]
fn outliner_menu_of_a_linked_group_row_selects_its_linked_groups() {
    let (f, r) = linked_rows_fixture();
    let mut harness = outliner_harness(f);
    harness.run();
    reveal_rows(&mut harness, &[r.left_brushes[0], r.plain_child]);

    harness.get_all_by_label(&row_label(&harness, r.plain)).next().unwrap().click_secondary();
    harness.run();
    harness.get_by_label("Open Group");
    assert!(harness.query_by_label("Select Linked Groups").is_none(), "a plain group has no linked copies");
    assert!(harness.query_by_label("Separate Linked Groups").is_none());
    harness.key_press(egui::Key::Escape);
    harness.run();

    harness.get_all_by_label(&row_label(&harness, r.left)).next().unwrap().click_secondary();
    harness.run();
    assert_eq!(selection(&harness), [r.left]);
    harness.get_by_label("Separate Linked Groups");
    harness.get_by_label("Select Linked Groups").click();
    harness.run();
    assert_eq!(harness.state().actions, [Action::SelectLinkedGroups]);
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A fixture whose project has the addon definitions and the Gameplay pack, like one that installed both.
fn with_project() -> (Fixture, tempfile::TempDir) {
    let addon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../godot/addons/trenchdot");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    copy_dir(&addon.join("fgd"), &root.join("addons/trenchdot/fgd"));
    copy_dir(&addon.join("gameplay_pack/definitions"), &root.join("trenchdot/entities/definitions"));
    copy_dir(&addon.join("gameplay_pack/scripts"), &root.join("trenchdot/entities/scripts"));
    copy_dir(&addon.join("src/trenchdot/entities"), &root.join("addons/trenchdot/src/trenchdot/entities"));
    std::fs::write(root.join("project.godot"), "config_version=5\n").unwrap();
    let mut f = Fixture::new();
    f.state.game.project_root = Some(root.to_path_buf());
    (f, dir)
}

fn entity_cards(f: Fixture) -> Harness<'static, Fixture> {
    Harness::builder()
        .with_size(egui::vec2(700.0, 900.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::entity_browser(ui, &mut f.state, &mut f.panels, &mut f.actions), f)
}

fn reference_of(f: Fixture) -> Harness<'static, Fixture> {
    Harness::builder()
        .with_size(egui::vec2(900.0, 800.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::reference(ui, &mut f.state, &mut f.panels, &mut f.actions), f)
}

#[test]
fn the_card_menu_overrides_the_clicked_entity_in_the_project() {
    let (f, dir) = with_project();
    let root = dir.path();
    let mut harness = entity_cards(f);
    harness.run();
    harness.get_by_label("func_door").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Show in Reference");
    harness.get_by_label("Override in project").click();
    harness.run();
    for file in [
        "entities/func_door.tres",
        "entities/func_door.gd",
        "entities/project_fgd.tres",
        "entities/project_map_settings.tres",
        "entities/project_game_config.tres",
    ] {
        assert!(root.join(file).is_file(), "{file}");
    }

    assert!(!root.join("entities/light.tres").exists(), "only the clicked card is overridden");
    let script = std::fs::read_to_string(root.join("entities/func_door.gd")).unwrap();
    assert!(script.contains("extends \"res://trenchdot/entities/scripts/td_door.gd\""), "{script}");
    let settings = std::fs::read_to_string(root.join("project.godot")).unwrap();
    assert!(settings.contains("default_map_settings=\"res://entities/project_map_settings.tres\""), "{settings}");
    let status = &harness.state().state.status;
    assert!(status.starts_with("Overrode func_door with res://entities/func_door.tres. Change it in res://entities/func_door.gd."), "{status}");
    assert_eq!(harness.state().state.game.entity("func_door").unwrap().script, "res://entities/func_door.gd");
    assert!(harness.query_by_label("Override in project").is_none(), "the menu closes after the click");
}

#[test]
fn the_card_menu_has_no_override_without_a_project() {
    let mut harness = entity_cards(Fixture::new());
    harness.run();
    harness.get_by_label("func_door").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Show in Reference");
    assert!(harness.query_by_label("Override in project").is_none());
}

#[test]
fn the_card_menu_sits_below_show_in_reference_and_explains_itself() {
    let (f, _dir) = with_project();
    let mut harness = entity_cards(f);
    harness.run();
    harness.get_by_label("func_door").click_secondary();
    harness.run_steps(2);
    let shown = harness.get_by_label("Show in Reference").rect();
    let item = harness.get_by_label("Override in project");
    assert!(item.rect().min.y >= shown.max.y, "below Show in Reference");
    item.hover();
    harness.run_steps(3);
    harness.get_by_label_contains("Copies this definition into res://entities");
}

#[test]
fn the_card_menu_refuses_a_second_override_and_names_the_file() {
    let (f, dir) = with_project();
    let root = dir.path();
    let mut harness = entity_cards(f);
    harness.run();
    for _ in 0..2 {
        harness.get_by_label("func_button").click_secondary();
        harness.run_steps(2);
        harness.get_by_label("Override in project").click();
        harness.run();
    }

    let status = &harness.state().state.status;
    assert!(status.contains("func_button is overridden already. Change it in res://entities/func_button.tres"), "{status}");
    let fgd = std::fs::read_to_string(root.join("entities/project_fgd.tres")).unwrap();
    assert_eq!(fgd.matches("func_button.tres").count(), 1, "{fgd}");
}

#[test]
fn the_reference_button_overrides_the_selected_class_on_every_tab() {
    let (mut f, dir) = with_project();
    let root = dir.path();
    f.panels.reference_class = "light".into();
    let mut harness = reference_of(f);
    harness.run();
    harness.get_by_label("Override in project");
    harness.get_by_label("C# class").click();
    harness.run();
    harness.get_by_label("Override in project");
    harness.get_by_label("FGD .tres").click();
    harness.run();
    harness.get_by_label("Create in project");
    harness.get_by_label("Override in project").click();
    harness.run();
    assert!(root.join("entities/light.tres").is_file() && root.join("entities/light.gd").is_file());
    assert!(!root.join("entities/my_light.tres").exists());
    let status = &harness.state().state.status;
    assert!(status.starts_with("Overrode light with res://entities/light.tres."), "{status}");
}

#[test]
fn the_reference_button_refuses_the_second_click() {
    let (mut f, dir) = with_project();
    f.panels.reference_class = "func_button".into();
    let mut harness = reference_of(f);
    harness.run();
    harness.get_by_label("Override in project").click();
    harness.run();
    let before = std::fs::read_to_string(dir.path().join("entities/project_fgd.tres")).unwrap();
    harness.get_by_label("Override in project").click();
    harness.run();
    let status = &harness.state().state.status;
    assert!(status.contains("func_button is overridden already. Change it in res://entities/func_button.tres"), "{status}");
    assert_eq!(std::fs::read_to_string(dir.path().join("entities/project_fgd.tres")).unwrap(), before);
}

#[test]
fn the_reference_has_no_override_button_without_a_project() {
    let mut f = Fixture::new();
    f.panels.reference_class = "light".into();
    let mut harness = reference_of(f);
    harness.run();
    harness.get_by_label("Place");
    assert!(harness.query_by_label("Override in project").is_none());
}

#[test]
fn create_in_project_still_writes_the_my_copy_beside_an_override() {
    let (mut f, dir) = with_project();
    let root = dir.path();
    f.panels.reference_class = "light".into();
    let mut harness = reference_of(f);
    harness.run();
    harness.get_by_label("FGD .tres").click();
    harness.run();
    harness.get_by_label("Create in project").click();
    harness.run();
    assert!(root.join("entities/my_light.tres").is_file() && root.join("entities/my_light.gd").is_file());
    assert!(!root.join("entities/light.tres").exists() && !root.join("entities/project_fgd.tres").exists());
    assert!(harness.state().state.status.starts_with("Wrote "), "{}", harness.state().state.status);
    harness.get_by_label("Override in project").click();
    harness.run();
    assert!(root.join("entities/light.tres").is_file() && root.join("entities/my_light.tres").is_file());
}

#[test]
fn the_override_item_is_german() {
    let _german = td_editor::i18n::scope(td_editor::i18n::Lang::De);
    let (f, dir) = with_project();
    let mut harness = entity_cards(f);
    harness.run();
    harness.get_by_label("func_button").click_secondary();
    harness.run_steps(2);
    assert!(harness.query_by_label("Override in project").is_none(), "the menu is German");
    harness.get_by_label("Im Projekt überschreiben").click();
    harness.run();
    assert!(dir.path().join("entities/func_button.tres").is_file());
    assert!(harness.state().state.status.starts_with("Overrode func_button"), "the English status stays English");
    let shown = harness.state().state.status_shown().to_string();
    assert!(shown.contains("func_button") && shown.contains("überschrieben"), "{shown}");
}

/// A primary click with the pointer at `pos`, which `Node::click` cannot do for a point off the label.
fn left_click_at(harness: &mut Harness<'_, Fixture>, pos: egui::Pos2, modifiers: egui::Modifiers) {
    harness.hover_at(pos);
    harness.run();
    for pressed in [true, false] {
        harness.event_modifiers(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers }, modifiers);
    }

    harness.step();
}

/// The point at the far right of a row's label, inside the panel but well past the text.
fn row_far_right(harness: &Harness<'_, Fixture>, id: NodeId) -> egui::Pos2 {
    let rect = harness.get_all_by_label(&row_label(harness, id)).last().unwrap().rect();
    egui::pos2(harness.ctx.content_rect().right() - 30.0, rect.center().y)
}

#[test]
fn outliner_click_far_right_of_a_row_selects_it_and_ctrl_click_toggles() {
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    let ids: Vec<NodeId> = f.state.doc.edit("add", |m, _| {
        (0..3)
            .map(|i| {
                let min = DVec3::new(i as f64 * 128.0 + 16.0, 8.0, -24.0);
                m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(min, min + DVec3::new(64.0, 48.0, 32.0)), "dev/grey").unwrap()))
            })
            .collect()
    });
    let mut harness = outliner_harness(f);
    harness.run();
    reveal_rows(&mut harness, &ids);
    let selected = |h: &Harness<Fixture>| ids.iter().map(|id| h.state().state.doc.selection.nodes.contains(id)).collect::<Vec<_>>();

    let at = row_far_right(&harness, ids[1]);
    assert!(at.x > 250.0, "the point is far right of the short brush names");
    left_click_at(&mut harness, at, egui::Modifiers::NONE);
    assert_eq!(selected(&harness), [false, true, false], "a click right of the label selects the row");

    let at = row_far_right(&harness, ids[2]);
    left_click_at(&mut harness, at, egui::Modifiers::COMMAND);
    assert_eq!(selected(&harness), [false, true, true], "Ctrl+click adds the row");
    let at = row_far_right(&harness, ids[1]);
    left_click_at(&mut harness, at, egui::Modifiers::COMMAND);
    assert_eq!(selected(&harness), [false, false, true], "and takes one out");
}

#[test]
fn outliner_double_click_far_right_of_a_group_row_opens_it() {
    let (f, r) = linked_rows_fixture();
    let mut harness = outliner_harness(f);
    harness.run();
    reveal_rows(&mut harness, &[r.left_brushes[0], r.right_brushes[0]]);
    harness.run_steps(40);
    let at = row_far_right(&harness, r.right);
    left_click_at(&mut harness, at, egui::Modifiers::NONE);
    left_click_at(&mut harness, at, egui::Modifiers::NONE);
    harness.run();
    assert_eq!(harness.state().state.open_groups, [r.right], "a double click right of the label opens the group");
}

#[test]
fn outliner_hover_says_which_linked_copy_is_the_open_group() {
    const OPEN: &str = "Open group, Esc closes it";
    let mut f = Fixture::new();
    let layer = f.state.doc.map.default_layer();
    f.state.doc.edit("add", |m, s| {
        let id = m.insert(layer, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::new(8.0, 40.0, 3.0), DVec3::new(72.0, 90.0, 61.0)), "dev/grey").unwrap()));
        s.select_node(id);
    });
    let original = f.state.doc.edit("group", |m, s| ops::group_selection(m, s, "room", layer)).unwrap();
    let copy = f.state.doc.edit("link", |m, s| ops::duplicate_linked(m, s, DVec3::new(128.0, 0.0, 0.0), Default::default()))[0];
    f.state.doc.select(|_, s| s.clear());
    f.state.open_groups = vec![copy];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::outliner(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Expand").click();
    harness.run();
    assert_eq!(harness.get_all_by_label("room (linked)").count(), 2, "both copies read the same");

    let tip = |harness: &mut Harness<'_, Fixture>, row: usize| {
        harness.get_all_by_label("room (linked)").nth(row).unwrap().hover();
        harness.run_steps(60);
        harness.query_by_label(OPEN).is_some()
    };
    assert!(!tip(&mut harness, 0), "the closed copy {original:?} says nothing about being open");
    assert!(tip(&mut harness, 1), "the open copy {copy:?} says Esc closes it");

    // Open groups inside each other are each marked.
    let inner = harness.state_mut().state.doc.edit("add", |m, s| {
        let id = m.insert(copy, NodeKind::Brush(Brush::from_aabb(&Aabb::new(DVec3::new(300.0, 5.0, 7.0), DVec3::new(340.0, 45.0, 37.0)), "dev/grey").unwrap()));
        s.clear();
        s.select_node(id);
        ops::group_selection(m, s, "shelf", copy).unwrap()
    });
    {
        let st = &mut harness.state_mut().state;
        st.doc.select(|_, s| s.clear());
        st.open_groups = vec![copy, inner];
        st.outliner_reveal = Some(inner);
    }

    harness.run();
    harness.get_by_label("shelf").hover();
    harness.run_steps(60);
    harness.get_by_label(OPEN);
}

/// A project folder with a Terrain3D cache of one region and two textures, and a map that links it.
fn terrain3d_fixture(name: &str) -> (Fixture, td_core::NodeId) {
    use td_doc::terrain3d::Terrain3DLink;
    use td_formats::terrain3d_cache::{self, CachedRegion, Manifest, ManifestRegion, ManifestTexture, RegionHash};
    use td_geom::terrain3d::Region3D;

    let dir = std::env::temp_dir().join(format!("td_t3d_inspector_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.join("terrain").join(terrain3d_cache::DIR_NAME);
    let hash = RegionHash([7; 32]);
    terrain3d_cache::write_region(&cache, &CachedRegion { region: Region3D::blank([0, 0], 64), vertex_spacing: 0.25, hash }).unwrap();
    let manifest = Manifest {
        format: terrain3d_cache::FORMAT.into(),
        version: terrain3d_cache::VERSION,
        terrain3d: "1.1.0".into(),
        godot: "4.7.2".into(),
        data_version: 1.1,
        region_size: 64,
        vertex_spacing: 0.25,
        material: Default::default(),
        map_transform_identity: true,
        editor_open: false,
        regions: vec![ManifestRegion { loc: [0, 0], hash, height_range: [0.0, 0.0] }],
        dirty: Vec::new(),
        textures: vec![
            ManifestTexture { id: 1, name: "rock".into(), albedo_color: [0.5; 4], ..Default::default() },
            ManifestTexture { id: 4, albedo_color: [0.1, 0.2, 0.9, 1.0], ..Default::default() },
        ],
        applied: Vec::new(),
        ocean: None,
        resources: None,
    };
    terrain3d_cache::write_manifest(&cache, &manifest).unwrap();

    let mut f = Fixture::new();
    f.state.game.project_root = Some(dir);
    let layer = f.state.doc.map.default_layer();
    let id = f.state.doc.edit("link", |m, _| m.insert(layer, NodeKind::Terrain3D(Terrain3DLink::new("res://terrain"))));
    f.state.doc.selection.select_node(id);
    (f, id)
}

fn edit_at(loc: [i32; 2], base: Option<[u8; 32]>) -> td_doc::terrain3d::RegionEdit {
    let mut region = td_geom::terrain3d::Region3D::blank(loc, 64);
    region.heights[5] = 2.5;
    td_doc::terrain3d::RegionEdit::new(std::sync::Arc::new(region), base)
}

#[test]
fn the_terrain3d_inspector_lists_textures_and_settles_a_conflict_in_one_undo_step() {
    let (mut f, id) = terrain3d_fixture("conflict");
    f.state.doc.edit("edits", |m, _| {
        let link = m.terrain3d_mut(id).unwrap();
        link.edits.insert([0, 0], edit_at([0, 0], Some([8; 32])));
        link.edits.insert([-2, 3], edit_at([-2, 3], None));
    });
    let steps = f.state.doc.history.undo_labels().count();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Terrain3D");
    harness.get_by_label("res://terrain");
    harness.get_by_label("1 rock");
    harness.get_by_label("Texture 4");
    harness.get_by_label("2 regions changed here, not in Godot yet");
    harness.get_by_label("Region 0, 0 changed in Godot too");
    assert!(harness.query_by_label("Region -2, 3 changed in Godot too").is_none(), "an added region has nothing to conflict with");

    harness.get_by_label("Send to Godot").click();
    harness.run();
    assert!(matches!(harness.state().actions.as_slice(), [Action::SendTerrain3D]));

    harness.get_by_label("Use Godot's").click();
    harness.run();
    let state = &harness.state().state;
    let link = state.doc.map.terrain3d(id).unwrap();
    assert_eq!(link.edits.keys().copied().collect::<Vec<_>>(), [[-2, 3]]);
    assert_eq!(state.doc.history.undo_labels().count(), steps + 1);
    assert_eq!(state.doc.history.undo_labels().next(), Some("Use Godot's Terrain3D region"));
    harness.get_by_label("1 region changed here, not in Godot yet");
    assert!(harness.query_by_label("Use Godot's").is_none());
}

#[test]
fn the_paint_channel_picker_shows_only_the_controls_its_channel_needs() {
    use td_editor::terrain3d::brush::{self, Channel};
    let (mut f, id) = terrain3d_fixture("channels");
    let cache = f.state.game.project_root.clone().unwrap().join("terrain").join(td_formats::terrain3d_cache::DIR_NAME);
    f.state.terrain3d.refresh(&cache);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 120.0))
        .build_ui_state(move |ui, f: &mut Fixture| drop(ui.horizontal(|ui| brush::channel_picker(ui, &mut f.state, &[id]))), f);
    harness.run();
    let count = |h: &Harness<'_, Fixture>, role| h.query_all_by_role(role).count();
    let combos = |h: &Harness<'_, Fixture>| count(h, egui::accesskit::Role::ComboBox);
    let colors = |h: &Harness<'_, Fixture>| count(h, egui::accesskit::Role::ColorWell);
    let fields = |h: &Harness<'_, Fixture>| count(h, egui::accesskit::Role::SpinButton);

    assert_eq!(harness.state().state.terrain3d_paint.channel, Channel::Texture, "the texture channel is the default");
    assert_eq!((combos(&harness), colors(&harness), fields(&harness)), (2, 0, 0), "channel and texture combos");
    harness.get_by_label("Spray");

    let expect = [(Channel::Color, (1, 1, 0)), (Channel::Wetness, (1, 0, 1)), (Channel::Navigation, (1, 0, 0)), (Channel::Autoshader, (1, 0, 0))];
    for (channel, want) in expect {
        harness.state_mut().state.terrain3d_paint.channel = channel;
        harness.run();
        assert_eq!((combos(&harness), colors(&harness), fields(&harness)), want, "{channel:?}");
        assert!(harness.query_by_label("Spray").is_none(), "{channel:?} has no texture switch");
    }

    harness.state_mut().state.terrain3d_paint.channel = Channel::Texture;
    harness.run();
    harness.get_by_label("Spray");
    harness.get_all_by_role(egui::accesskit::Role::ComboBox).next().unwrap().click();
    harness.run();
    harness.get_by_label("Navigable Area").click();
    harness.run();
    assert_eq!(harness.state().state.terrain3d_paint.channel, Channel::Navigation);
}

#[test]
fn the_terrain3d_inspector_says_why_godot_is_out_of_reach() {
    let (f, _) = terrain3d_fixture("status");
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 500.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Terrain3D is not installed in this project");
    harness.get_by_label("Edit Regions");

    let root = harness.state().state.game.project_root.clone().unwrap();
    std::fs::create_dir_all(root.join("addons").join("terrain_3d")).unwrap();
    harness.state_mut().state.godot.exe = None;
    harness.run();
    harness.get_by_label("Godot: not reached, the project is in Restricted Mode. Click Restricted Mode in the status bar to trust it");
    harness.state_mut().state.trust_project(&root, false);
    harness.run();
    harness.get_by_label("No Godot found, edits wait in the data folder");
    harness.state_mut().state.godot.exe = Some(root.join("godot.exe"));
    harness.run();
    harness.get_by_label("Godot: not running, a save applies edits with a headless Godot");
    assert!(harness.query_by_label("Export from Godot").is_none());

    std::fs::remove_file(td_formats::terrain3d_cache::manifest_path(&root.join("terrain").join(td_formats::terrain3d_cache::DIR_NAME))).unwrap();
    harness.state_mut().state.terrain3d.recheck();
    harness.run();
    harness.get_by_label("Godot has not exported this folder yet, so TrenchDot shows none of it");
    harness.state_mut().state.prefs.live_link = false;
    harness.get_by_label("Export from Godot").click();
    harness.run();
    assert!(harness.state().state.terrain3d.manifest(&root.join("terrain").join(td_formats::terrain3d_cache::DIR_NAME)).is_none());
}

#[test]
fn the_terrain3d_inspector_shows_a_folder_without_a_cache_read_from_its_region_files() {
    let (f, _) = terrain3d_fixture("region_files");
    let root = f.state.game.project_root.clone().unwrap();
    let cache = root.join("terrain").join(td_formats::terrain3d_cache::DIR_NAME);
    std::fs::remove_file(td_formats::terrain3d_cache::manifest_path(&cache)).unwrap();
    let painted = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../godot/tests/terrain3d/res_fixtures/painted/terrain3d-03_02.res");
    std::fs::copy(painted, root.join("terrain/terrain3d-03_02.res")).unwrap();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 600.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    assert!(harness.query_by_label("Godot has not exported this folder yet, so TrenchDot shows none of it").is_none(), "not while the files are read");

    let start = std::time::Instant::now();
    while !harness.state().state.terrain3d.from_files(&cache) {
        assert!(start.elapsed() < std::time::Duration::from_secs(10), "the region file was not read");
        std::thread::sleep(std::time::Duration::from_millis(5));
        harness.state_mut().state.terrain3d.refresh(&cache);
    }

    harness.run();
    harness.get_by_label("Read from the region files. Textures and the Look show once Godot exports this folder");
    harness.get_by_label("Export from Godot");
    harness.get_by_label("Edit Regions");
    assert!(harness.query_by_label_contains("Reading region files").is_none());
    for hidden in ["Textures", "Look", "1 rock"] {
        assert!(harness.query_by_label(hidden).is_none(), "{hidden}");
    }
}

#[test]
fn the_terrain3d_inspector_fits_a_narrow_panel_in_every_language() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::NodeT;
    use td_editor::i18n::{Lang, scope};
    let width = 340.0;
    for lang in [Lang::En, Lang::De, Lang::Ru, Lang::Ja] {
        let _lang = scope(lang);
        let (mut f, id) = terrain3d_fixture(&format!("narrow_{lang:?}"));
        f.state.doc.edit("edits", |m, _| {
            let link = m.terrain3d_mut(id).unwrap();
            link.edits.insert([0, 0], edit_at([0, 0], Some([8; 32])));
        });
        let mut harness = Harness::builder()
            .with_size(egui::vec2(width, 700.0))
            .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
        harness.run();
        harness.get_by_label(td_editor::i18n::tr("Edit Regions"));
        harness.get_by_label(td_editor::i18n::tr("Use Godot's"));
        let past: Vec<String> = harness
            .query_all(egui_kittest::kittest::By::new())
            .filter(|n| matches!(n.accesskit_node().role(), Role::Button | Role::Label | Role::SpinButton | Role::TextInput))
            .filter(|n| n.rect().max.x > width + 0.5)
            .map(|n| format!("{:?} {:?} ends at {}", n.accesskit_node().role(), n.accesskit_node().label(), n.rect().max.x))
            .collect();
        assert!(past.is_empty(), "{lang:?} draws past the {width} wide panel: {past:#?}");
    }
}

#[test]
fn the_terrain3d_regions_draft_plans_outlines_and_applies_in_one_undo_step() {
    use td_doc::terrain3d::Grow;
    let (mut f, id) = terrain3d_fixture("grow");
    let steps = f.state.doc.history.undo_labels().count();
    f.state.terrain3d_draft = Some((id, Grow { north: 1, south: 0, west: 0, east: 2 }));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("3 x 2 regions, 48 x 32 meters");
    let (node, draft) = harness.state().state.terrain3d_outline.clone().unwrap();
    let mut add = draft.add.clone();
    add.sort();
    assert_eq!((node, add, draft.remove, draft.keep), (id, vec![[0, -1], [1, -1], [1, 0], [2, -1], [2, 0]], vec![], vec![[0, 0]]));
    assert_eq!(harness.state().state.doc.history.undo_labels().count(), steps, "a draft changes nothing yet");

    harness.get_by_label("Apply").click();
    harness.run();
    let state = &harness.state().state;
    assert_eq!(state.doc.map.terrain3d(id).unwrap().edits.keys().copied().collect::<Vec<_>>(), [[0, -1], [1, -1], [1, 0], [2, -1], [2, 0]]);
    assert_eq!(state.doc.history.undo_labels().count(), steps + 1);
    assert_eq!(state.doc.history.undo_labels().next(), Some("Grow Terrain3D"));
    assert!(state.terrain3d_draft.is_none() && state.terrain3d_outline.is_none(), "the draft is spent");
}

#[test]
fn the_terrain3d_regions_draft_refuses_at_the_boundary_and_resets() {
    use egui_kittest::kittest::NodeT;
    use td_doc::terrain3d::Grow;
    let (_, id) = terrain3d_fixture("grow_limits");
    let run = |grow: Grow, mut f: Fixture| {
        f.state.terrain3d_draft = Some((id, grow));
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 700.0))
            .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
        harness.run();
        harness
    };
    let make = |name: &str| terrain3d_fixture(name).0;
    let none = run(Grow::default(), make("grow_none"));
    assert!(none.state().state.terrain3d_outline.is_none());
    assert!(none.query_by_label("Reset").is_some_and(|b| b.accesskit_node().is_disabled()));
    assert!(none.query_by_label("Apply").is_some_and(|b| b.accesskit_node().is_disabled()));

    let last = run(Grow { east: 15, ..Default::default() }, make("grow_last"));
    let (_, draft) = last.state().state.terrain3d_outline.clone().unwrap();
    assert_eq!(draft.add.len(), 15, "region 15 is the last Terrain3D takes");
    assert!(draft.add.iter().all(|l| l[1] == 0 && (1..=15).contains(&l[0])) && draft.keep == [[0, 0]], "{draft:?}");
    last.get_by_label("16 x 1 regions, 256 x 16 meters");

    let past = run(Grow { east: 16, ..Default::default() }, make("grow_past"));
    assert!(past.state().state.terrain3d_outline.is_none());
    past.get_by_label("Terrain3D holds at most 32 regions per side");
    assert!(past.query_by_label("Apply").is_some_and(|b| b.accesskit_node().is_disabled()));

    let everything = run(Grow { north: -1, ..Default::default() }, make("grow_all"));
    everything.get_by_label("Shrinking by that much would remove every Terrain3D region");
    assert!(everything.state().state.terrain3d_outline.is_none());

    let mut reset = run(Grow { west: 2, ..Default::default() }, make("grow_reset"));
    reset.get_by_label("Reset").click();
    reset.run();
    assert!(reset.state().state.terrain3d_draft.is_none() && reset.state().state.terrain3d_outline.is_none());
}

#[test]
fn the_terrain3d_outline_goes_when_something_else_is_selected() {
    let (mut f, id) = terrain3d_fixture("outline_gone");
    f.state.terrain3d_outline = Some((id, Default::default()));
    f.state.doc.selection.clear();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 400.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    assert!(harness.state().state.terrain3d_outline.is_none());
}

fn connect_godot(state: &mut td_editor::state::EditorState) {
    let root = state.game.project_root.clone().unwrap();
    state.link_state.connected = true;
    state.link_state.project = Some(td_editor::live_link::path_key(&td_editor::live_link::godot_path(&root)));
}

/// A script that stands in for the Godot executable: it records its arguments next to itself and prints `reply`.
fn fake_headless_godot(dir: &std::path::Path, reply: &str) -> std::path::PathBuf {
    let args = dir.join("args.txt");
    let (path, script) = if cfg!(windows) {
        (dir.join("godot.cmd"), format!("@echo off\r\necho %* > \"{}\"\r\necho {reply}\r\n", args.display()))
    } else {
        (dir.join("godot.sh"), format!("#!/bin/sh\necho \"$@\" > '{}'\necho '{reply}'\n", args.display()))
    };
    std::fs::write(&path, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    path
}

#[test]
fn the_terrain3d_settings_wait_for_the_open_godot_editor_or_a_headless_godot() {
    use egui_kittest::kittest::NodeT;
    const HEADLESS: &str = "Rewrite the 1 region file with a headless Godot? A backup is kept in the data folder";
    let (mut f, id) = terrain3d_fixture("settings_confirm");
    let root = f.state.game.project_root.clone().unwrap();
    f.state.godot.exe = Some(root.join("godot.exe"));
    f.state.terrain3d_settings = Some((id, 128, 0.25));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    let disabled = |h: &Harness<'_, Fixture>| h.get_by_label("Change Settings").accesskit_node().is_disabled();
    harness.run();
    harness.get_by_label("Region Size");
    harness.get_by_label("Vertex Spacing");
    harness.get_by_label("Rewrite the 1 region file?");
    assert!(disabled(&harness), "the project is in Restricted Mode");
    assert!(!harness.get_by_label("Cancel").accesskit_node().is_disabled());

    harness.state_mut().state.trust_project(&root, false);
    harness.run();
    harness.get_by_label(HEADLESS);
    harness.get_by_label("Close a Godot editor that has this project open first, if its TrenchDot addon is off it would save the old regions back");
    assert!(!disabled(&harness), "a headless Godot rewrites the files");

    harness.state_mut().state.prefs.live_link = false;
    harness.run();
    assert!(disabled(&harness), "without the live link nothing tells whether a Godot editor has the files open");
    harness.state_mut().state.prefs.live_link = true;
    harness.state_mut().state.godot.exe = None;
    harness.run();
    harness.get_by_label("Rewrite the 1 region file?");
    assert!(disabled(&harness), "no Godot to run");

    connect_godot(&mut harness.state_mut().state);
    harness.run();
    harness.get_by_label("Rewrite the 1 region file?");
    assert!(!disabled(&harness), "the open Godot editor rewrites the files");

    let state = &mut harness.state_mut().state;
    state.link_state.connected = false;
    state.godot.exe = Some(root.join("godot.exe"));
    state.doc.edit("edits", |m, _| drop(m.terrain3d_mut(id).unwrap().edits.insert([0, 0], edit_at([0, 0], Some([7; 32])))));
    harness.run();
    harness.get_by_label(HEADLESS);
    assert!(disabled(&harness), "an unsent edit would not fit the new region size");

    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.state().state.terrain3d_settings.is_none());
    assert!(harness.query_by_label(HEADLESS).is_none());
}

#[test]
fn confirming_the_terrain3d_settings_with_godot_closed_runs_a_headless_godot() {
    let (mut f, id) = terrain3d_fixture("settings_headless");
    let root = f.state.game.project_root.clone().unwrap();
    let reply = r#"{"ok":true,"error":"","backup":"backups/1","written":[[0,0]],"removed":[],"problems":["slow"]}"#;
    f.state.godot.exe = Some(fake_headless_godot(&root, reply));
    f.state.trust_project(&root, false);
    f.state.prefs.live_link_port = 1;
    f.state.terrain3d_settings = Some((id, 128, 0.5));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    harness.run();
    harness.get_by_label("Change Settings").click();
    harness.run();
    let state = &mut harness.state_mut().state;
    assert!(state.terrain3d_settings.is_none(), "the confirmation is spent");
    assert_eq!(state.status, "Changing the Terrain3D settings…");

    let start = std::time::Instant::now();
    while state.terrain3d_bridge.busy() && start.elapsed() < std::time::Duration::from_secs(20) {
        state.poll_terrain3d();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    let want =
        "Rewrote 1 region file at region size 128 and vertex spacing 0.5. Godot uses the new spacing the next time it opens the scene. Godot reported: slow";
    assert_eq!(state.status, want);
    let args = std::fs::read_to_string(root.join("args.txt")).unwrap();
    assert!(args.contains(" -- settings ") && args.trim_end().ends_with(" 128 0.5"), "{args}");
}

#[test]
fn the_terrain3d_settings_stay_quiet_until_a_value_differs_from_the_terrain() {
    for (spacing, differs) in [(0.25_f64, false), (0.25 + 1e-7, false), (0.2501, true), (0.5, true)] {
        let (mut f, id) = terrain3d_fixture(&format!("settings_quiet_{differs}_{}", spacing.to_bits()));
        f.state.terrain3d_settings = Some((id, 64, spacing));
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 700.0))
            .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
        harness.run();
        assert_eq!(harness.query_by_label("Rewrite the 1 region file?").is_some(), differs, "spacing {spacing}");
        assert_eq!(harness.state().state.terrain3d_settings.is_some(), differs, "spacing {spacing}");
    }
}

#[test]
fn confirming_the_terrain3d_settings_sends_them_and_reports_godots_answer() {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap()).read_line(&mut line).unwrap();
        writeln!(&stream, r#"{{"ok":true,"region_size":128,"vertex_spacing":0.5}}"#).unwrap();
        line
    });

    let (mut f, id) = terrain3d_fixture("settings_send");
    f.state.prefs.live_link_port = port;
    f.state.terrain3d_settings = Some((id, 128, 0.5));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 700.0))
        .build_ui_state(|ui, f: &mut Fixture| panels::inspector(ui, &mut f.state, &mut f.panels, &mut f.actions), f);
    connect_godot(&mut harness.state_mut().state);
    harness.run();
    harness.get_by_label("Change Settings").click();
    harness.run();
    assert!(harness.state().state.terrain3d_settings.is_none(), "the confirmation is spent");
    let sent: serde_json::Value = serde_json::from_str(&server.join().unwrap()).unwrap();
    assert_eq!((sent["event"].as_str(), sent["region_size"].as_u64(), sent["vertex_spacing"].as_f64()), (Some("terrain3d_settings"), Some(128), Some(0.5)));

    let state = &mut harness.state_mut().state;
    let start = std::time::Instant::now();
    while state.terrain3d_bridge.busy() && start.elapsed() < std::time::Duration::from_secs(5) {
        state.poll_terrain3d();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    assert!(state.status.starts_with("Godot changed the Terrain3D settings"), "{}", state.status);
}

#[test]
fn the_terrain3d_grid_follows_the_units_per_meter_of_the_game() {
    let (mut f, _) = terrain3d_fixture("upm");
    let cache = f.state.game.project_root.clone().unwrap().join("terrain").join(td_formats::terrain3d_cache::DIR_NAME);
    for upm in [16.0, 40.0, 32.0] {
        f.state.game.units_per_meter = upm;
        f.state.poll_terrain3d();
        f.state.terrain3d.refresh(&cache);
        assert_eq!(f.state.terrain3d.grid(&cache).map(|g| (g.region_size, g.spacing, g.upm)), Some((64, 0.25, upm)));
    }
}

#[test]
fn the_sculpt_mode_list_opens_tall_enough_for_every_mode() {
    use td_doc::terrain::SculptMode;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 800.0))
        .build_ui_state(|ui, mode: &mut SculptMode| td_editor::widgets::sculpt_mode_combo(ui, mode), SculptMode::Raise);
    harness.run();
    harness.get_by_role(egui::accesskit::Role::ComboBox).click();
    harness.run();

    harness.get_by_label("Unhole").click();
    harness.run();
    assert_eq!(*harness.state(), SculptMode::Unhole, "the last mode is reachable, not clipped away");
}

#[test]
fn the_terrain3d_link_dialog_warns_about_restricted_mode_until_the_project_is_trusted() {
    use td_editor::terrain3d::dialog::LinkDialog;
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("addons").join("terrain_3d")).unwrap();
    let mut state = EditorState::new(Prefs::default());
    state.game.project_root = Some(root.path().to_path_buf());
    let mut dialog = LinkDialog::default();
    dialog.open(&state);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(800.0, 600.0))
        .build_ui_state(|ui, (dialog, state): &mut (LinkDialog, EditorState)| dialog.show(&ui.ctx().clone(), state), (dialog, state));
    harness.run();
    let warning = |harness: &Harness<(LinkDialog, EditorState)>| harness.query_by_label_contains("Restricted Mode").is_some();
    assert!(warning(&harness), "an untrusted project has the restricted warning");
    assert!(harness.query_by_label_contains("not installed").is_none(), "the plugin is there");

    let root = root.path().to_path_buf();
    harness.state_mut().1.trust_for_session(&root);
    harness.run();
    assert!(!warning(&harness), "a trusted project has none");
}
