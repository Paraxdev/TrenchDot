use base64::Engine;
use serde_json::{Value, json};

use super::{ToolExecutor, ToolResult};

pub const PROTOCOL_VERSION: &str = "2025-06-18";
const SUPPORTED_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn result(id: &Value, value: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": value })
}

/// Handles one JSON-RPC message or batch. Returns None for notifications and responses.
pub fn handle(msg: Value, exec: &dyn ToolExecutor) -> Option<Value> {
    if let Value::Array(items) = msg {
        let out: Vec<Value> = items.into_iter().filter_map(|m| handle(m, exec)).collect();
        return (!out.is_empty()).then_some(Value::Array(out));
    }

    let id = msg.get("id").cloned()?;
    let Some(method) = msg.get("method").and_then(|m| m.as_str()) else {
        // A response from the client, nothing to answer.
        return None;
    };
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => {
            let requested = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or(PROTOCOL_VERSION);
            let version = if SUPPORTED_VERSIONS.contains(&requested) { requested } else { PROTOCOL_VERSION };
            result(
                &id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "trenchdot", "title": "TrenchDot Level Editor", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": INSTRUCTIONS,
                }),
            )
        }
        "ping" => result(&id, json!({})),
        "tools/list" => result(&id, json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(|n| n.as_str()) else {
                return Some(error(&id, -32602, "missing tool name"));
            };
            if !tool_definitions().iter().any(|t| t["name"] == name) {
                return Some(error(&id, -32602, &format!("unknown tool {name}")));
            }

            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let unknown = unknown_args(name, &args);
            result(&id, tool_result_json(with_unknown_args(exec.call(name, args), name, &unknown)))
        }
        "resources/list" => result(&id, json!({ "resources": [] })),
        "prompts/list" => result(&id, json!({ "prompts": [] })),
        _ => error(&id, -32601, &format!("method not found: {method}")),
    })
}

/// Answers every request in one message or batch with the same error, `initialize` included.
pub fn refuse(msg: &Value, message: &str) -> Option<Value> {
    if let Value::Array(items) = msg {
        let out: Vec<Value> = items.iter().filter_map(|m| refuse(m, message)).collect();
        return (!out.is_empty()).then_some(Value::Array(out));
    }

    let id = msg.get("id")?;
    msg.get("method").and_then(|m| m.as_str())?;
    Some(error(id, -32000, message))
}

/// The top level arguments each tool takes, built once since the definitions are large.
fn known_args() -> &'static std::collections::HashMap<String, Vec<String>> {
    static KNOWN: std::sync::OnceLock<std::collections::HashMap<String, Vec<String>>> = std::sync::OnceLock::new();
    KNOWN.get_or_init(|| {
        let definitions = tool_definitions();
        let props = |t: &Value| t["inputSchema"]["properties"].as_object().map(|p| p.keys().cloned().collect()).unwrap_or_default();
        definitions.iter().filter_map(|t| Some((t["name"].as_str()?.to_string(), props(t)))).collect()
    })
}

/// The arguments given to `tool` that it does not take. Tools read their arguments by name, so a misspelt one would
/// otherwise leave its default in place without a word.
pub fn unknown_args(tool: &str, args: &Value) -> Vec<String> {
    let (Some(known), Some(given)) = (known_args().get(tool), args.as_object()) else { return Vec::new() };
    given.keys().filter(|k| !known.contains(k)).cloned().collect()
}

pub fn with_unknown_args(r: ToolResult, tool: &str, unknown: &[String]) -> ToolResult {
    if unknown.is_empty() {
        return r;
    }

    let warning = format!("{tool} does not take {}, so it ignored them", unknown.join(", "));
    match r {
        ToolResult::Json(Value::Object(mut v)) => {
            v.insert("unknown_arguments".into(), json!(unknown));
            ToolResult::Json(Value::Object(v))
        }
        ToolResult::Image { png, note } => ToolResult::Image {
            png,
            note: format!(
                "{note}
{warning}"
            ),
        },
        ToolResult::Error(e) => ToolResult::Error(format!(
            "{e}
{warning}"
        )),
        r => r,
    }
}

pub fn tool_result_json(r: ToolResult) -> Value {
    match r {
        ToolResult::Json(v) => {
            let text = serde_json::to_string_pretty(&v).unwrap_or_default();
            json!({ "content": [{ "type": "text", "text": text }], "structuredContent": if v.is_object() { v } else { json!({ "value": v }) }, "isError": false })
        }
        ToolResult::Image { png, note } => json!({
            "content": [
                { "type": "image", "data": base64::engine::general_purpose::STANDARD.encode(png), "mimeType": "image/png" },
                { "type": "text", "text": note }
            ],
            "isError": false
        }),
        ToolResult::Error(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    }
}

const INSTRUCTIONS: &str = "TrenchDot is a brush based level editor for Godot. Coordinates are map units, Y is up, -Z is forward (Godot convention). \
Default scale is 32 units per meter. Use get_state first, create_brush / create_entity to build, screenshot to look at the result, \
simulate_input to test the UI exactly like a user would, and run_action for any menu command. hierarchy organizes layers and groups, \
terrain_edit and scatter build landscapes, gameplay sets up doors, lifts, triggers, spawners and I/O links, code_reference shows GDScript and C# \
for any entity, and run_script replays a JSON list of these calls (see examples/mcp in the repository). \
Each call, and each run_script as a whole, is one undo step named \"MCP: ...\", so the person can take it back in one go.";

/// Adds the rock shape's options, kept out of the json! literals since they would pass its recursion limit.
fn with_rock_options(mut tool: Value, detail: bool) -> Value {
    let props = &mut tool["inputSchema"]["properties"];
    for (name, kind) in [("seed", "integer"), ("roughness", "number"), ("facets", "integer"), ("flatten", "number")] {
        props[name] = json!({ "type": kind });
    }

    if detail {
        props["detail"] = json!({ "type": "integer" });
    }

    tool
}

/// Split in two because one json! call for all of terrain_edit's arguments runs into the macro recursion limit.
fn terrain_edit_schema() -> Value {
    let mut schema = json!({ "type": "object", "properties": {
                "op": { "type": "string" }, "id": { "type": "integer" }, "center": numbers(), "points": points_schema(), "mode": { "type": "string" },
                "radius": { "type": "number" }, "strength": { "type": "number" }, "height": { "type": "number" }, "step": { "type": "number" }, "layer": { "type": "integer" },
                "spacing": { "type": "number" }, "min": numbers(), "max": numbers(), "margin": { "type": "number" }, "from": vec3_schema("ramp start"),
                "to": vec3_schema("ramp end"), "width": { "type": "number" }, "iterations": { "type": "integer" }, "talus": { "type": "number" },
                "rock_slope": { "type": "number" }, "top_height": { "type": "number" }, "low_height": { "type": "number" },
                "layers": { "type": "array", "items": { "type": "array", "items": { "type": ["string", "number"] }, "description": "[material, tile, detile, sharpen]" } },
                "hole": { "type": "boolean" }, "probe": numbers(), "sea_level": { "type": "number" }, "seed": { "type": "integer" },
                "symmetry": symmetry_schema(),
                "texture": { "type": "integer", "description": "paint_texture on Terrain3D: the texture id, 0 to 31, and one of the node's textures when it lists any" },
                "color": { "type": "string", "description": "paint_color on Terrain3D: #rrggbb" },
                "roughness": { "type": "number", "description": "paint_wetness on Terrain3D: -100 to 100 percent, negative is wetter" },
                "erase": { "type": "boolean", "description": "paint_color and paint_wetness on Terrain3D: take the paint away again" },
                "on": { "type": "boolean", "description": "paint_navigation and paint_autoshader on Terrain3D: false clears the bit" }
    } });
    let resize = json!({
                "north": { "type": "integer" }, "south": { "type": "integer" }, "west": { "type": "integer" }, "east": { "type": "integer" },
                "cells": { "type": "array", "items": { "type": "integer" }, "description": "resize: target cell counts [x, z]" }, "cell_size": { "type": "number", "description": "resize: new cell size" },
                "fill": { "type": "string", "enum": ["edge", "zero"] }, "scatter": { "type": "string", "enum": ["drop", "keep"] }, "dry_run": { "type": "boolean" }
    });
    schema["properties"].as_object_mut().expect("properties is an object").extend(resize.as_object().expect("an object").clone());
    schema
}

fn symmetry_schema() -> Value {
    json!({
        "type": ["string", "object"],
        "description": "Mirrors every dab across axis planes. off, x, z or xz, planes through each terrain's center, or {axes: off|x|z|xz, center: terrain|world|custom, x, z} (x and z are the world positions of the planes with a custom center). A value replaces the whole setting",
        "properties": {
            "axes": { "type": "string", "enum": ["off", "x", "z", "xz"] }, "center": { "type": "string", "enum": ["terrain", "world", "custom"] },
            "x": { "type": "number" }, "z": { "type": "number" }
        },
        "additionalProperties": false
    })
}

fn edit_symmetry_schema() -> Value {
    json!({
        "type": ["string", "object"],
        "description": "Mirrors the Vertex tool's moves, and run_action move_vertices, across an axis plane: a vertex within half a unit of the mirror image of a moved one moves by the mirrored offset in the same undo step, and the whole move is refused when either side would turn a brush concave. off, x, y or z, a plane through the middle of the selected brushes, or {axis: off|x|y|z, plane: center|world|custom, at} (at is the position on the axis of a custom plane and alone it means custom). A value replaces the whole setting. Session only, never saved in a map",
        "properties": {
            "axis": { "type": "string", "enum": ["off", "x", "y", "z"] }, "plane": { "type": "string", "enum": ["center", "world", "custom"] },
            "at": { "type": "number" }
        },
        "additionalProperties": false
    })
}

fn vec3_schema(desc: &str) -> Value {
    json!({ "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3, "description": desc })
}

fn numbers() -> Value {
    json!({ "type": "array", "items": { "type": "number" } })
}

/// [[x, z] or [x, y, z], ...]
fn points_schema() -> Value {
    json!({ "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 3 } })
}

/// A number, or [u, v] for separate axes.
fn scalar_or_pair() -> Value {
    json!({ "type": ["number", "array"], "items": { "type": "number" }, "minItems": 2, "maxItems": 2 })
}

fn outputs_schema() -> Value {
    json!({ "type": "array", "items": { "type": "object", "properties": {
        "output": { "type": "string" }, "target": { "type": "string" }, "input": { "type": "string" },
        "parameter": { "type": "string" }, "delay": { "type": "number" }, "times": { "type": "integer" }
    }, "required": ["output", "target", "input"] } })
}

pub fn tool_definitions() -> Vec<Value> {
    let view_enum = json!(["window", "3d", "top", "front", "side"]);
    let mesh_ops = super::tools::mesh_op_names().join("|");
    let presets = td_doc::scatter::PRESETS.join("|");
    vec![
        json!({
            "name": "get_state",
            "description": "Editor state: open map, modified flag, counts, selection, grid, tool, cameras, held modifier keys, game config. map.void_cull is the void culling of the open map: state (off, nothing, sealed, leak, over_budget or pending), pending (the numbers are from before the latest edit), dropped_faces, candidate_faces, spacing, and for a leak the seed entity, its origin and the path to the border. It is off unless worldspawn sets _cull_void_faces to 1. ui.shape_bounds is the Shape Generator's box (min and max) while it is open with no brush or mesh selected, else null. editor.selection_box is the Hammer preset's selection box while it waits for Enter or a click inside it, as {view, min, max, add}, else null. mirror_planes lists the mirror plane between each selected linked group, or the group around a selected node, and its mirrored partner, as {axis, at, group, partner, gap}, the planes the views draw, gap being the distance in map units between the brushes and meshes of the two halves, mirror_slides lists the pairs where one half was slid along the plane, so there is no plane to draw, as {axis, at, group, partner, slide, distance}, slide being how far the partner sits from the mirror image of group and distance its length, the distance mirror_again moves it back (a move across the plane only moves the plane and is not a slide), and and editor.mirror_plane is the plane choice mirror_linked uses by default.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "list_nodes",
            "description": "Lists map nodes (layers, groups, entities, brushes, a terrain3d node with its region count) with ids, names, parents and bounds. Filters combine: type, classname, layer (id or name), material (a face uses it), property ({key: value} on entities, * matches anything, so {\"model\": \"*crate*\"}; the matched keys are returned), box ({min, max}, nodes whose bounds touch it) and selected_only.",
            "inputSchema": { "type": "object", "properties": {
                "type": { "type": "string", "enum": ["layer", "group", "entity", "brush", "instance", "mesh", "terrain", "terrain3d", "scatter"] },
                "classname": { "type": "string" },
                "layer": { "type": ["integer", "string"] },
                "material": { "type": "string" },
                "property": { "type": "object" },
                "box": { "type": "object", "properties": { "min": vec3_schema("box min"), "max": vec3_schema("box max") } },
                "selected_only": { "type": "boolean" },
                "limit": { "type": "integer", "default": 200 }
            } }
        }),
        json!({
            "name": "get_node",
            "description": "Full data of one node exactly as stored in the .tdm file. compact leaves out vertices, faces and heights and gives bounds, layer, materials and entity keys instead.",
            "inputSchema": { "type": "object", "properties": { "id": { "type": "integer" }, "compact": { "type": "boolean" } }, "required": ["id"] }
        }),
        json!({
            "name": "summarize_map",
            "description": "One call overview of the open map: layers with bounds and contents, entity counts by class, the I/O links as \"source.output -> target.input\" (up to limit), materials in use with face counts, model paths in entity keys, missing materials and entity classes, and the worldspawn keys. Start here on a map you did not build, then use list_nodes filters and get_node compact.",
            "inputSchema": { "type": "object", "properties": { "limit": { "type": "integer", "default": 100 } } }
        }),
        json!({
            "name": "changes_since",
            "description": "What changed in the open map: nodes added and removed (a new group is listed once with nodes_inside), and nodes changed with what changed (moved with offset, rotated, geometry, uv, materials, paint, properties with [old, new], outputs, parent, name, hidden, locked), plus counts by type and by layer. Compares with the last save by default, undo_steps back in the history (1 is before the last call or script, see get_state undo), or a map file (.tdm or .json, such as an older version from git; res:// and relative paths start at the project), not both. Use it to show the person what you changed.",
            "inputSchema": { "type": "object", "properties": {
                "undo_steps": { "type": "integer" }, "file": { "type": "string" }, "limit": { "type": "integer", "default": 100, "description": "most entries per list" }
            } }
        }),
        json!({
            "name": "run_action",
            "description": "Runs an editor command. Actions: new_map, save, undo {steps} and redo {steps} (1 by default, 0 does nothing), delete, duplicate, select_all, select_none (clears the selection, objects and faces, whatever tool is active), select_brush_faces (swaps the selected brushes and meshes for all their faces, refused when none is selected), object_mode and face_mode (the Blender preset's 1 and 3: turn the selected faces into their brushes and meshes, or the selected brushes and meshes into all their faces, and set get_state editor.select_mode), select_all_in_mode (every object, or in face mode every face of the visible, unlocked brushes and meshes), select_inverse, select_touching, select_inside, select_siblings, select_same_material, group, ungroup, hide_selected, isolate_selected, unhide_all, lock_selected, unlock_all, grid_up, grid_down, toggle_snap, toggle_uv_lock, toggle_textured, toggle_box_select (with the Select tool a drag off the selection draws a screen box instead of a brush: objects wholly inside, or in face mode the brush faces whose center is inside, Shift adds and Ctrl removes), toggle_xray (the box also takes faces facing away or hidden, the 2D views always see through), csg_subtract {carve_material: cutter|target} (carved faces take the cutter's material, or with target the material of the target face they are cut from), csg_merge, csg_intersect, csg_hollow, bridge_faces (one brush wrapped around the two selected faces, on one brush or two, like Brush > Bridge Faces, for a ramp between platform tops or a beam between facing walls; selects it), rotate {axis (y by default), degrees (90 by default)} and flip {axis (x by default)} (an unknown axis is an error; they pivot on the selection center, snapped while snapping is on to the grid for rotate and to half the grid for flip, so a flip leaves the bounds in place, and keep textures locked while UV lock is on, like the menu), mirror_linked {axis (x by default), plane: center|max|min|world|custom, at, gap (0 by default)} (copies the selected groups, or the selection wrapped in a group named Mirrored, as linked groups reflected across an axis plane, so an edit in either half shows in the other when the edit finishes; plane is where the plane sits, the middle of the selection, its max or min side, the world origin, or at on the axis, default the Inspector's choice, which starts as max so the halves meet, and at alone means custom; gap is the distance in map units between the two halves, which the copy is moved further out by, at most 65536, and a negative one down to minus the narrower half's width, below that it stops there; selects the copies and replies {copies, plane: {axis, at}, gap}, gap being what was applied after that limit, one undo step; get_state mirror_planes lists the planes of the selected halves), set_mirror_gap {gap, axis (every plane of the selection by default)} (moves the two selected mirrored halves, the original and its copy, evenly apart or together until their brushes and meshes are gap map units apart, so the plane stays where it is; the gap stops at 65536, and a negative one at minus the narrower half's width; one undo step; replies {plane: {axis, at}, gap}, gap being what was applied after that limit, and fails when no mirrored half is selected or none has a plane on axis, or when a linked member that has to move is locked, the error names it; hidden members move with their half), mirror_again (when a mirrored half was slid along its plane, so the two no longer mirror each other, moves its partner back across from the selected half, with every linked copy that was slid the same way while copies placed elsewhere stay; with both halves selected the original stays; one undo step; replies {moved, distance, plane: {axis, at}}, moved being how many groups moved and distance how far, and fails when nothing selected was slid along its mirror plane, or when a member that has to move is locked, the error names it; hidden members move back too), apply_mirror {distance (0.5 by default, 0 to 16 units)} (bakes the selected mirrored halves into plain geometry in one undo step: halves at most distance apart across a mirror plane, the gap get_state mirror_planes shows, move into the lowest id half, which is unlinked and selected, brushes that make a convex union join, meshes join and weld along the plane; replies {groups, joined, welded, replaced}, and fails when nothing mirrored is selected or the halves do not meet), align {axis, to: min|center|max} (moves each selected object, a group or brush entity as one, so its min, center or max on that axis matches the selection's combined bounds, y is up) and distribute {axis} (three or more selected objects, evenly spaced gaps along the axis, the ones with the lowest and highest center stay put; both are an undo step and never snap to the grid, overlapping objects get equal negative gaps), drop_to_floor (moves each selected object, a group or brush entity as one, straight down onto the nearest visible brush, terrain or object below it, lowest first so stacked objects land on each other, trigger and func_cutter brushes ignored; one undo step, fails when nothing moves), snap_to_wall (moves each selected object, a group or brush entity as one, along +x, -x, +z or -z, whichever reaches a visible brush soonest, until it touches it, sliding along floors and ceilings it rests against; trigger and func_cutter brushes ignored, objects already touching a wall stay; one undo step, fails when nothing moves), focus_selection, create_brush_entity {classname}, place_entities {classnames, at, normal, row}, move_to_world, add_layer, snap_vertices, apply_material {material}, create_decal {material, at, normal, size: [width, height]} (a decal sheet on the surface at `at` facing along normal, one metre square by default, blended over the surface and never z-fighting in Godot: use it for grime, stains, cracks, posters and signs instead of thin brushes or illusionary boxes, and move, rotate or scale it like a mesh), copy and cut (return the clipboard text), paste {text, offset, origin, parent} (text from copy or cut, moved by offset or centered on origin), nudge {offset}, set_tool {tool}, move_vertices {vertices, offset} (vertex tool on the selected brushes: moves the listed corner, edge midpoint or face center positions, refused when a brush would turn concave; with set_editor edit_symmetry on, the counterparts across its plane move too or the whole move is refused, and the reply's mirrored says how many followed), clip_apply {point, normal or points: three points, keep: front|back|both} (splits the selected brushes by that plane, front is where the normal points; without a plane it applies the clip tool's points), insert_prefab {path, origin, angles, fixup}, explode_instances, create_displacement {power}, remove_displacement, sew_displacements, sculpt {center, mode: raise|lower|smooth|flatten|noise|terrace|paint_alpha|erase_alpha|paint_layer|hole|unhole|add_tile|remove_tile, radius, strength, height, layer, step, seed, texture, spray, channel, color, roughness, erase} (displacements of selected brushes, terrains and the Terrain3D node, one dab like the Sculpt tool; add_tile and remove_tile act on the one terrain under or nearest to center, see the terrain tool: radius, strength, step, layer and symmetry default to the tool's current settings, height to the center's y, seed to 7; symmetry mirrors the dab across planes through each terrain's center, the middle of the displacements together, the world origin or a custom position; on a Terrain3D node paint_layer sets the texture id, spray blends it into the overlay instead of replacing the base, channel (texture, color, wetness, navigation or autoshader, the Sculpt tool's Terrain3D channel by default) paints Terrain3D's color map, roughness or navigation and autoshader bits instead, with color #rrggbb and roughness -100 to 100 percent (negative is wetter) taken from set_editor terrain3d_paint when left out, erase takes the channel away again, and the reply counts the regions changed), sprinkle {center, items, radius (the scatter brush radius), density (1), min_spacing (64), seed (1)} (point entities, see the scatter tool for trees and foliage), set_shade {shade: textured|flat|lit|baked|wireframe}, edit_mesh, convert_to_mesh, convert_to_brushes, join_meshes, mesh_op {op: {mesh_ops}}, duplicate_linked, select_linked (selects every linked copy of the selected groups, or of the linked group around a selected object, leaving hidden and locked copies out; select one half and run it to move both together), separate_linked_groups (turns the selected linked groups into plain groups, and frees a copy left alone in its set; unlink_groups is the old name), set_cordon, toggle_cordon, clear_cordon, store_camera {slot}, recall_camera {slot}, new_tab, next_tab, close_tab {discard, close_others} (refused with unsaved changes unless discard is true; close_others closes every tab but the active one instead of the active tab), hotspot_texture, terrain_auto_paint {sea_level} (selected terrains, bands measured from sea_level, else from the lowest point; the value stays set for the menu), reload_models, reload_materials (rescans the project's texture folder now, the editor also picks up new or changed material files on its own within about two seconds), reload_game_config (reads trenchdot_game.json again now, every MCP call also picks up a changed file on its own), open_godot_editor, run_godot_project (the connected Godot editor saves its open scenes and plays the main scene, without one the editor starts the game itself), focus_godot, build_in_godot (full build in the connected Godot editor of the map as shown, saved or not), toggle_live_mode, toggle_walkable (the walkable area overlay, see the walkability tool), send_terrain3d (writes the Terrain3D regions edited here as pending files and has Godot apply them, like a save does), toggle_void_preview (hides the faces void culling would drop, and draws the leak path, while the map has _cull_void_faces set to 1 on worldspawn), toggle_terrain_lod (flips View > Terrain Level of Detail, see set_editor terrain_lod). In Restricted Mode (get_state game.restricted) the Godot actions that start Godot or have it build the map, turning live mode on and Godot screenshots and walkability fail until the person trusts the project in the editor. save needs a map that already has a file (use map_file save with a path otherwise), and actions that open file dialogs are refused. CSG actions and clip_apply replace the brushes they touch and return replaced {\"old id\": [new ids]} (removed brushes such as cutters map to []); run_script rewrites saved ids from it. Failed actions return an error, status is only the message this action set.".replace("{mesh_ops}", &mesh_ops),
            "inputSchema": { "type": "object", "properties": {
                "action": { "type": "string" },
                "args": { "type": "object" }
            }, "required": ["action"] }
        }),
        with_rock_options(
            json!({
                "name": "create_brush",
                "description": "Creates brushes inside the given bounds and selects them. shape defaults to box. openings are boxes [[min], [max]] carved out with CSG (doors, windows), or {min, max, count, step, rows, row_step} to repeat one box along step and row_step, a row of windows over several floors in one entry. hollow turns the box into walls of that thickness. uv_scale sets world units per texel. entity {classname, properties, outputs} wraps the brushes in a brush entity. shape text builds block letters of text (A-Z, 0-9, . , ! ? ' - + : /, \n for a new line) as large as fit the bounds: lying on the floor with their tops towards -Z by default, standing with their tops up when standing is true; spacing is the gap between letters in font cells (default 1) and letters lists each character's brush ids. shape arch spans the bounds width, depth along Z, and angle (degrees, 10 to 180, 180 by default) sets how much of a circle it sweeps: 180 is a half ellipse as tall as the bounds, less is a flatter circular arch of radius width / 2 / sin(angle / 2) with its ends on the floor, and the bounds height only caps its rise. shape tunnel runs its length along axis (z by default for a tunnel, y makes a vertical shaft) and cuts its cross section by profile: square (default, two walls and a ceiling), arched (walls under an arch, using sides, at least 2, and angle like an arch) or round (a full round tube of sides segments). walkway adds two raised walkways along the walls (walkway_width 32, walkway_height 16), rise lifts the far end that many units with both ends plumb, and bend_angle (0 to 180) turns the tunnel past its far end in an exact arc toward bend_toward (+x by default, +z on an x tunnel, it must cross the tunnel) with bend_radius (64) from the pivot to the inside wall in bend_segments (8, at least one per quarter turn) pieces; the box is the straight run and the bend sticks out of it, a 90 or 180 degree bend ends square on the grid. floor (square and arched, off by default) adds a slab as thick as the walls along the bottom, ceiling false (square, on by default) leaves an open trench, and the older profiles open_bottom (square without a floor) and closed (square with a floor) still work, an explicit floor overriding them; thickness is clamped to 40% of the width or height so a hollow remains. Defaults: sides 12 (cylinder, cone, sphere, arch, tunnel, pipe), thickness 16 (arch, tunnel, pipe and the spiral_stairs steps), steps 8 for stairs and 16 for spiral_stairs, turns 1. shape rock is a low poly stone, the convex hull of a noisy rock filling the bounds, taking the top-level arguments seed (1), roughness 0-1 (0.5), facets (5, flat chipped faces) and flatten 0-1 (0.3, share of the lower half cut flat). shape pillar fills the bounds with a square plinth, a round base, a shaft narrowing upwards, an echinus and a square abacus, or with lathe [[radius, height], ...] turns those points from the bottom up around the bounds' vertical axis instead, heights from the bounds' bottom, one convex slice per pair of points one above the other. A gable's ridge runs along Z by default, ridge_x: true (or ridge_z: false, the name create_mesh uses) runs it along X.",
                "inputSchema": { "type": "object", "properties": {
                    "min": vec3_schema("minimum corner"),
                    "max": vec3_schema("maximum corner"),
                    "openings": { "type": "array", "items": { "anyOf": [
                        { "type": "array", "items": vec3_schema("corner"), "minItems": 2, "maxItems": 2 },
                        { "type": "object", "properties": { "min": vec3_schema("corner"), "max": vec3_schema("corner"), "count": { "type": "integer" }, "step": vec3_schema("offset per copy"),
                            "rows": { "type": "integer" }, "row_step": vec3_schema("offset per row") }, "required": ["min", "max"] }
                    ] } },
                    "hollow": { "type": "number" },
                    "uv_scale": { "type": "number" },
                    "entity": { "type": "object", "properties": { "classname": { "type": "string" }, "properties": { "type": "object" }, "outputs": outputs_schema() } },
                    "shape": { "type": "string", "enum": ["box", "cylinder", "cone", "sphere", "wedge", "spike", "arch", "tunnel", "pipe", "stairs", "spiral_stairs", "gable", "pillar", "text", "rock"] },
                    "profile": { "type": "string", "enum": ["square", "arched", "round", "open_bottom", "closed"], "description": "tunnel: the cross section, square (default, two walls and a ceiling), arched (walls under a half round arch) or round (a closed tube). open_bottom is square without a floor and closed square with one" },
                    "lathe": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "description": "pillar: [radius, height] points from the bottom up to turn instead of the classical profile" },
                    "floor": { "type": "boolean", "description": "tunnel: a slab as thick as the walls along the bottom of a square or arched tunnel, off by default (on for closed)" },
                    "ceiling": { "type": "boolean", "description": "tunnel: the slab over a square tunnel, on by default, false leaves an open trench" },
                    "angle": { "type": "number", "description": "arch and arched tunnel: degrees of a circle the arch sweeps, 10 to 180 (default 180, a half ellipse as tall as the bounds), cut back until it fits the bounds height (a tunnel's arch rises at most half the smaller of its width and height and keeps its crown at least 1 thick). The reply carries angle and a note when the sweep differs" },
                    "walkway": { "type": "boolean", "description": "tunnel: two raised walkways along the walls with a sunken channel between them, off by default" },
                    "walkway_width": { "type": "number", "description": "tunnel: how far each walkway reaches in from its wall, 32 by default, at most 40 percent of the opening at the walkway top, which a round tunnel narrows" },
                    "walkway_height": { "type": "number", "description": "tunnel: how high the walkways stand, 16 by default, at most half the clear height" },
                    "rise": { "type": "number", "description": "tunnel: how far the far end climbs toward the ceiling side, 0 by default, negative runs downhill, at most twice the length either way" },
                    "bend_angle": { "type": "number", "description": "tunnel: degrees the tunnel turns past its far end, 0 (straight) to 180" },
                    "bend_toward": { "type": "string", "enum": ["+x", "-x", "+y", "-y", "+z", "-z"], "description": "tunnel: the world direction the bend turns toward, one of the four that cross the tunnel, +x by default (+z on an x tunnel)" },
                    "bend_radius": { "type": "number", "description": "tunnel: distance from the bend's pivot to the inside wall, 64 by default" },
                    "bend_segments": { "type": "integer", "description": "tunnel: pieces in the bend, 8 by default, at least one per quarter turn and at most 64" },
                    "ridge_x": { "type": "boolean", "description": "gable: ridge along X instead of Z" },
                    "ridge_z": { "type": "boolean", "description": "gable: ridge along Z (the default), the create_mesh name for the opposite of ridge_x" },
                    "axis": { "type": "string", "enum": ["x", "y", "z"], "description": "cylinder, cone and tunnel: the axis they run along inside the bounds, y (upright) by default for a cylinder or cone, the cone's tip at the max end, and z for a tunnel" },
                    "text": { "type": "string" }, "standing": { "type": "boolean" }, "spacing": { "type": "number" },
                    "material": { "type": "string" },
                    "sides": { "type": "integer", "description": "segments around a round shape, 12 by default, at least 2 for an arch" },
                    "thickness": { "type": "number", "description": "arch, tunnel and pipe wall width, spiral_stairs inner radius, 16 by default. A tunnel keeps it between 1 and 40 percent of the smaller of its width and height, an arch under 180 degrees between 1 and 90 percent of its rise while a 180 degree arch takes any thickness above 0, and the reply carries thickness and a note when it differs" },
                    "steps": { "type": "integer" },
                    "turns": { "type": "number", "description": "spiral_stairs: how many times the stairs wind around, 1 by default" },
                    "parent": { "type": "integer", "description": "layer, group or brush entity id, unlocked" }
                }, "required": ["min", "max"] }
            }),
            false,
        ),
        with_rock_options(
            json!({
                "name": "create_mesh",
                "description": "Creates an editable polygon mesh and selects it. Shapes: cuboid, cylinder, cone, sphere, torus, grid, arch_wall (opening_width, opening_height and angle, the degrees the opening top sweeps, 10 to 180, 180 by default), gable_roof, spire, rock (a noisy stone filling the bounds, taking the top-level arguments seed (1), roughness 0-1 (0.5), facets (5, flat chipped faces), flatten 0-1 (0.3, share of the lower half cut flat) and detail 1-4 (3, subdivision)), lathe (profile of [radius, height] around center), prism (footprint of [x, z] between bottom and top). smooth_angle enables smooth shading. uv_scale projects face aligned textures, rotate [x, y, z] degrees turns it around its center like Godot's rotation_degrees (YXZ order, so [0, 0, 90] lays a cylinder along X and [90, 0, 0] along Z), rotate_y is the older form that turns it around Y only, translate moves it, roughen {amount (16), seed (1)} displaces the vertices of any shape. Defaults: sides 16, thickness 8 (torus tube radius) or 4 (gable_roof), divisions 4, overhang 8. A gable_roof's ridge runs along X by default, ridge_z: true (or ridge_x: false, the name create_brush uses) runs it along Z.",
                "inputSchema": { "type": "object", "properties": {
                    "shape": { "type": "string", "default": "cuboid" },
                    "min": vec3_schema("minimum corner, with max; both default to a 64 unit box around the origin"), "max": vec3_schema("maximum corner"),
                    "axis": { "type": "string", "enum": ["x", "y", "z"], "description": "cylinder and cone: the axis they run along, y by default" },
                    "material": { "type": "string" }, "sides": { "type": "integer" }, "thickness": { "type": "number" },
                    "divisions": { "type": "integer" }, "opening_width": { "type": "number" }, "opening_height": { "type": "number" }, "angle": { "type": "number", "description": "arch_wall: degrees of a circle the opening sweeps, 10 to 180 (default 180), cut back until it fits the opening height. The reply carries angle and a note when the sweep differs" },
                    "ridge_z": { "type": "boolean", "description": "gable_roof: ridge along Z instead of X" },
                    "ridge_x": { "type": "boolean", "description": "gable_roof: ridge along X (the default), the create_brush name for the opposite of ridge_z" }, "overhang": { "type": "number" },
                    "profile": { "type": "array", "items": { "type": "array", "items": { "type": "number" } } },
                    "center": vec3_schema("lathe axis point"), "caps": { "type": "boolean" },
                    "footprint": { "type": "array", "items": { "type": "array", "items": { "type": "number" } } },
                    "bottom": { "type": "number" }, "top": { "type": "number" },
                    "smooth_angle": { "type": "number" }, "parent": { "type": "integer", "description": "layer, group or brush entity id, unlocked" },
                    "uv_scale": { "type": "number" }, "translate": vec3_schema("moves the mesh after building"), "rotate": vec3_schema("degrees about X, Y and Z, Godot rotation_degrees"), "rotate_y": { "type": "number", "description": "older form of rotate [0, degrees, 0]" },
                    "roughen": { "type": "object", "properties": { "amount": { "type": "number" }, "seed": { "type": "integer" } } }
                } }
            }),
            true,
        ),
        json!({
            "name": "mesh_edit",
            "description": "Topology operation on a mesh by vertex, edge and face indices (see get_node). ops: extrude_faces {faces, offset|distance}, extrude_edges {edges, offset}, inset {faces, thickness}, loop_cut {edges:[[a,b]], cuts}, bisect {point, normal, faces?, delete: front|back, fill}, subdivide {faces}, merge {verts, at?}, weld {distance}, fill {verts}, delete_faces {faces}, delete_faces_in_box {min, max} (faces whose center lies inside, e.g. door and window holes), set_material_in_box {min, max, material}, delete_vertices {verts}, bevel_edges {edges, width}, bevel_vertices {verts, width}, translate {verts, offset, symmetry} (symmetry: true also moves each unselected vertex within 0.5 units of the mirror image of a moved one across the plane of set_editor edit_symmetry, which must be on, centered on the mesh unless world or custom, by the mirrored offset in the same undo step; the reply's mirrored says how many followed), smooth {verts, factor, iterations}, solidify {thickness}, flip {faces}, triangulate {faces}, smooth_angle {angle}, set_material {faces, material}, separate {faces}. Indices outside the mesh are an error.",
            "inputSchema": { "type": "object", "properties": {
                "id": { "type": "integer" }, "op": { "type": "string" },
                "faces": { "type": "array", "items": { "type": "integer" } },
                "verts": { "type": "array", "items": { "type": "integer" } },
                "edges": { "type": "array", "items": { "type": "array", "items": { "type": "integer" } } },
                "offset": vec3_schema("offset"), "point": vec3_schema("plane point"), "normal": vec3_schema("plane normal"),
                "distance": { "type": "number" }, "thickness": { "type": "number" }, "width": { "type": "number" }, "cuts": { "type": "integer" },
                "at": vec3_schema("merge target, default the vertices' center"), "min": vec3_schema("box min"), "max": vec3_schema("box max"),
                "material": { "type": "string" }, "factor": { "type": "number" }, "iterations": { "type": "integer" }, "angle": { "type": "number" },
                "delete": { "type": "string", "enum": ["front", "back"] }, "fill": { "type": "boolean" }, "symmetry": { "type": "boolean", "description": "translate only: also move the mirrored counterparts, see the op" }
            }, "required": ["id", "op"] }
        }),
        json!({
            "name": "texture",
            "description": "Texture alignment on brush and mesh faces. faces are [[node, face], ...], the selection when omitted. ops: apply {material, reset}, justify {mode: left|right|top|bottom|center|fit|fit_width|fit_height, treat_as_one}, align_view, reset {scale}, wrap {source: [node, face], material} (continues the source alignment across edges), shift {texels: [u, v]}, scale {factor}, rotate {degrees (90 by default)}, density {units_per_texel}, pick (eyedropper into the clipboard and current material), paste {with_material}, mesh_uv {kind: planar|planar_x|planar_y|planar_z|box|cylinder_x|cylinder_y|cylinder_z|sphere|view|unfold|world|bake|clear|normalize|pack} (explicit UVs on mesh faces at the texel density of each face's texture and scale: planar projects all faces along the main axis of their average normal as one piece, cylinder alone means cylinder_y, world gives each face the projection of a reset brush face, bake writes the current planar look as explicit UVs, clear drops them), uv_adjust {adjust: flip_u|flip_v|rotate {degrees (90 by default)}|scale {factor}|move {texels: [u, v]}|center {texels: [u, v]}|align_horizontal|align_vertical|straighten|fit {rect: [x, y, w, h] in texels like shift, the whole texture by default}|fit_hotspot|snap (to image pixels), corners: [[mesh, face, corner], ...] (every explicit corner of faces when omitted), stitch (default true, corners sharing a vertex and UV move together)}, set_hotspots {material, rects: [[x, y, w, h]]}, settings {material (default the first face's), bake, casts, texel_scale (light map texel size multiplier, 0.125 to 16), size ([w, h] map units per repeat for every face with the material, null for the texture size), projection: face|world (world ignores each face's alignment so the texture runs on seamlessly)} sets and returns what every face with a material shares in this map, omitted keys stay, material_info {material}, get. Returns the faces' materials and UVs.",
            "inputSchema": { "type": "object", "properties": {
                "op": { "type": "string", "default": "get" },
                "faces": { "type": "array", "items": { "type": "array", "items": { "type": "integer" } } },
                "source": { "type": "array", "items": { "type": "integer" } },
                "material": { "type": "string" }, "mode": { "type": "string" }, "kind": { "type": "string" },
                "treat_as_one": { "type": "boolean" }, "reset": { "type": "boolean" }, "with_material": { "type": "boolean" },
                "texels": { "type": "array", "items": { "type": "number" } }, "factor": scalar_or_pair(), "scale": scalar_or_pair(),
                "degrees": { "type": "number" }, "units_per_texel": { "type": "number" },
                "rects": { "type": "array", "items": { "type": "array", "items": { "type": "number" } } },
                "adjust": { "type": "string" }, "corners": { "type": "array", "items": { "type": "array", "items": { "type": "integer" } } },
                "stitch": { "type": "boolean" }, "rect": { "type": "array", "items": { "type": "number" } },
                "bake": { "type": "boolean" }, "casts": { "type": "boolean" }, "texel_scale": { "type": "number" },
                "size": { "type": ["array", "null"], "items": { "type": "number" } }, "projection": { "type": "string", "enum": ["face", "world"] }
            } }
        }),
        json!({
            "name": "create_terrain",
            "description": "Creates a heightmap terrain. shape: flat, hills, mountain, island, valley, ridges. layers are [material, world units per repeat] for up to four blend layers (base, slope, peak, low, more are ignored), auto painted from slope and height, with the height bands measured from sea_level when given, else from the lowest point. A band whose layer is missing paints the last layer. Unlike other tools' origin, a terrain's origin is its minimum corner (the first vertex); pass center instead to lay it out around a point, the default being centered on the map origin. seed defaults to 1.",
            "inputSchema": { "type": "object", "properties": {
                "origin": vec3_schema("minimum corner, not the middle"), "center": vec3_schema("middle of the terrain, instead of origin"), "resolution": { "type": "integer", "description": "vertices per side, e.g. 65 (default), 129, 257" },
                "cell_size": { "type": "number", "description": "map units between vertices, default 64" }, "shape": { "type": "string" }, "height": { "type": "number" }, "seed": { "type": "integer" },
                "feature_size": { "type": "number" }, "erosion": { "type": "integer" },
                "layers": { "type": "array", "items": { "type": "array", "items": { "type": ["string", "number"] }, "description": "[material, world units per repeat]" } }, "auto_paint": { "type": "boolean" }, "sea_level": { "type": "number" },
                "parent": { "type": "integer", "description": "layer, group or brush entity id, unlocked" }
            } }
        }),
        json!({
            "name": "import_model",
            "description": "Imports a model file that must exist (.bbmodel, .glb, .gltf, .obj, .stl, .md2 or .md3), res:// and relative paths start at the project. mode mesh (default) makes an editable mesh, brushes turns Blockbench .bbmodel cubes into brushes (other formats are refused), prop places an entity that references the model by its res:// path, so the file must be inside the open Godot project.",
            "inputSchema": { "type": "object", "properties": {
                "path": { "type": "string" }, "mode": { "type": "string", "enum": ["mesh", "brushes", "prop"] }, "origin": vec3_schema("placement")
            }, "required": ["path"] }
        }),
        json!({
            "name": "create_entity",
            "description": "Creates a point entity and selects it. origin defaults to [0, 0, 0]. outputs are I/O connections {output, target, input, parameter, delay, times}.",
            "inputSchema": { "type": "object", "properties": {
                "classname": { "type": "string" },
                "origin": vec3_schema("position"),
                "angles": vec3_schema("pitch yaw roll in degrees"),
                "properties": { "type": "object" },
                "outputs": outputs_schema(),
                "parent": { "type": "integer", "description": "layer or group id, unlocked" }
            }, "required": ["classname"] }
        }),
        json!({
            "name": "update_entity",
            "description": "Changes an entity. Property values of null remove the key. outputs replaces all I/O connections.",
            "inputSchema": { "type": "object", "properties": {
                "id": { "type": "integer" },
                "classname": { "type": "string" },
                "origin": vec3_schema("position"),
                "angles": vec3_schema("pitch yaw roll"),
                "properties": { "type": "object" },
                "outputs": outputs_schema()
            }, "required": ["id"] }
        }),
        json!({
            "name": "select",
            "description": "Changes the selection. faces are [brush or mesh id, face index] pairs. Unknown ids are an error, hidden or locked nodes are left out and listed in skipped, like clicking them in a view.",
            "inputSchema": { "type": "object", "properties": {
                "ids": { "type": "array", "items": { "type": "integer" } },
                "faces": { "type": "array", "items": { "type": "array", "items": { "type": "integer" } } },
                "mode": { "type": "string", "enum": ["replace", "add", "remove", "clear"], "default": "replace" }
            } }
        }),
        json!({
            "name": "transform",
            "description": "Transforms the selection as one undo step, applied in this order: translate, rotate about an axis (y and 90 degrees by default), flip, scale by [x, y, z] factors (a negative factor mirrors, 0 is refused), scale_to new bounds, shear. shear slides one side of the selection's bounds parallel to itself by amount units along an axis while the opposite side stays fixed, like the Shear tool: brushes and meshes slant, point entities and instances move without turning, terrains and scatters stay put: {side: +y (the face to move, a sign and its axis), along: x (the axis it slides along, not the side's own), amount: 32 (negative slides the other way)}. rotate (without center), flip and scale pivot on the selection center at that step, so after a translate they turn the selection in place. The pivot snaps to the grid, half the grid for flip so the bounds stay in place, only while snapping is on, and textures stay locked to the geometry while UV lock is on; both follow the editor settings (set_editor snap, uv_lock, grid) unless snap or uv_lock is passed for this call.",
            "inputSchema": { "type": "object", "properties": {
                "translate": vec3_schema("offset"),
                "rotate": { "type": "object", "properties": { "axis": { "type": "string", "enum": ["x", "y", "z"], "default": "y" }, "degrees": { "type": "number", "default": 90 }, "center": vec3_schema("pivot") } },
                "flip": { "type": "string", "enum": ["x", "y", "z"] },
                "scale": vec3_schema("factors about the selection center"),
                "scale_to": { "type": "object", "properties": { "min": vec3_schema("min"), "max": vec3_schema("max") } },
                "shear": { "type": "object", "properties": {
                    "side": { "type": "string", "enum": ["+x", "-x", "+y", "-y", "+z", "-z"] },
                    "along": { "type": "string", "enum": ["x", "y", "z"] },
                    "amount": { "type": "number" }
                }, "required": ["side", "along", "amount"] },
                "snap": { "type": "boolean", "description": "snap the rotate and scale pivot to the grid and the flip pivot to half the grid, default the editor's snapping" },
                "uv_lock": { "type": "boolean", "description": "keep textures locked to the geometry, default the editor's UV lock" }
            } }
        }),
        json!({
            "name": "set_face",
            "description": "Edits one brush face: material and UV projection.",
            "inputSchema": { "type": "object", "properties": {
                "id": { "type": "integer" }, "face": { "type": "integer" },
                "material": { "type": "string" },
                "offset": { "type": "array", "items": { "type": "number" } },
                "scale": { "type": "array", "items": { "type": "number" } },
                "rotate_by": { "type": "number" },
                "fit": { "type": "boolean" }
            }, "required": ["id", "face"] }
        }),
        json!({
            "name": "map_file",
            "description": "new, open or save .tdm maps, import or export Quake/TrenchBroom .map files, import Hammer .vmf files (func_instance maps are inlined as groups), convert textures, or export the geometry and materials for Blender and other 3D tools. Paths starting with res://, and relative paths, start at the open project (without one at the editor's working directory). new and open keep a map with unsaved changes in its own tab, like the File menu. save creates the folder it saves into when it is missing. A map of another Godot project switches to it when that project is trusted, holds no code or none is open, else the open project stays and open and open_tab return the map's project as other_project. save without path saves to the current file. Every op returns path, the open map's file, except the exports, where path stays the written file for older callers; exports also return exported (the written file) and map_path (the open map's file). import_map and import_vmf report the materials the project lacks and how many of them the .vmt/.vtf, .wad or .wal files near the map could provide; textures: \"auto\" converts those, or a folder or file path converts them from there. convert_textures {path, only_missing, overwrite} turns a folder (or one .wad) of Valve, Quake or Half-Life textures into PNGs and .tres materials in the project texture folder, named so imported faces find them. export_glb {path} writes glTF binary with the textures inside, export_obj {path} writes OBJ plus a .mtl and a <name>_textures folder; both leave out entity logic, I/O, triggers, tool faces and scripts, take the flags selection_only, hidden, scatter, models (true by default), markers (point entities as empty nodes) and merge_brushes (unnamed brushes joined per layer, group or entity), and return the counts written.",
            "inputSchema": { "type": "object", "properties": {
                "op": { "type": "string", "enum": ["new", "open", "open_tab", "save", "import_map", "import_vmf", "convert_textures", "export_map", "export_glb", "export_obj"] },
                "path": { "type": "string" },
                "textures": { "type": "string", "description": "import_map, import_vmf: \"auto\" or a folder or file to convert the map's missing textures from" },
                "only_missing": { "type": "boolean", "description": "convert_textures: only what the open map lacks" },
                "overwrite": { "type": "boolean", "description": "convert_textures: replace files already in the project" },
                "selection_only": { "type": "boolean", "description": "export_glb, export_obj: only the selected objects" },
                "hidden": { "type": "boolean", "description": "export_glb, export_obj: hidden layers and objects too" },
                "scatter": { "type": "boolean", "description": "export_glb, export_obj: every scatter instance as its own node" },
                "models": { "type": "boolean", "description": "export_glb, export_obj: models of props and other point entities, true by default" },
                "markers": { "type": "boolean", "description": "export_glb, export_obj: point entities without a model as empty nodes" },
                "merge_brushes": { "type": "boolean", "description": "export_glb, export_obj: brushes without a name joined per layer, group or entity" }
            }, "required": ["op"] }
        }),
        json!({
            "name": "project_content",
            "description": "Ready made content for the open Godot project. Without arguments it tells which content the project has. install: \"nature\" adds the nature models (the embedded Blockbench models plus the glTF trees, bushes and their textures, downloaded from the GitHub release, about 23 MB) to res://trenchdot/nature, which the glTF scatter presets need. install: \"demo\" adds those and the demo (showcase maps, demo models and textures, overlays, demo scenes, about 107 MB more) to res://demo and res://models. install: \"gameplay\" copies the Gameplay entities pack (doors, buttons, lifts, triggers, logic, spawners, props, effects) from the project's addon into res://trenchdot/entities, or updates the files nobody edited, without a download; the core entities (worldspawn, func_detail, func_illusionary, func_geo, light, light_spot, light_probe, env_reflection_probe, env_voxel_gi, info_player_start) need nothing. Files the project already has are kept, project.godot and the addon are never touched. The call returns once the download is unpacked.",
            "inputSchema": { "type": "object", "properties": {
                "install": { "type": "string", "enum": ["nature", "demo", "gameplay"] }
            } }
        }),
        json!({
            "name": "override_entity",
            "description": "Override in project: copies the definition of a core, TrenchDot or Gameplay entity into the open Godot project as res://entities/<classname>.tres with the same classname, so the copy wins over the addon's or the pack's. Its Script Class is a new res://entities/<classname>.gd that extends the original script (a short template for a definition without one), and its Scene File stays. It also makes the project build with it: it creates or extends the project FGD res://entities/project_fgd.tres (or the project's own FGD named by its game config or default map settings), and creates res://entities/project_map_settings.tres and project_game_config.tres when the project has none, setting the project settings trenchdot/default_map_settings and trenchdot/game_config to them in project.godot while they are unset or name the addon defaults. When a Godot editor has the project open it takes the settings through the live link and project.godot is left to it, an older addon makes the call fail. Never writes inside addons/, and fails without writing anything when a file exists already or the project defines the classname itself. first_person_player: true overrides info_player_start with the first person player script (classname may then be left out), the player start is the player. Unlike the Override in project button it never trusts the project. Cannot run inside run_script. Returns {classname, definition, script, fgd, written, project_settings, godot}, godot is \"told\" when the editor has the project open and was asked to scan.",
            "inputSchema": { "type": "object", "properties": {
                "classname": { "type": "string", "description": "A core, TrenchDot or Gameplay pack entity, like func_door or light" },
                "first_person_player": { "type": "boolean", "description": "Override info_player_start with the first person player script" }
            } }
        }),
        json!({
            "name": "open_project",
            "description": "Opens a Godot project folder (containing project.godot) and loads its trenchdot_game.json. A project that holds code and that the person has not trusted opens in Restricted Mode (restricted: true in the result and in get_state game), see run_action. trust tells why one is not: stored (the person trusted it), session (--project) or no_code (it held no code when it opened, which is checked at every open and never stored).",
            "inputSchema": { "type": "object", "properties": { "path": { "type": "string" } }, "required": ["path"] }
        }),
        json!({
            "name": "set_editor",
            "description": "Editor settings: grid size, snapping, uv lock, active tool (select, clip, vertex, rotate, scale, shear, mesh, sculpt, blend, paint, scatter, entity, volume, path, measure, texture), current material, shading, mesh component mode, scatter palette items, brush radius, sculpt mode, keyboard shortcut preset (keymap), sculpt and blend symmetry (get_state reports it as editor.symmetry), vertex edit symmetry (edit_symmetry, get_state reports it as editor.edit_symmetry), editor language and interface scale, what the 3D view draws of Terrain3D (textures, background, water). mcp: false turns MCP off until a person turns it back on in Preferences.",
            "inputSchema": { "type": "object", "properties": {
                "grid": { "type": "number", "exclusiveMinimum": 0, "description": "positive, clamped to 0.125..1024" }, "snap": { "type": "boolean" }, "uv_lock": { "type": "boolean" },
                "tool": { "type": "string" }, "material": { "type": "string" },
                "textured": { "type": "boolean", "description": "older switch between textured and flat shading, shade wins when both are given" },
                "shade": { "type": "string", "enum": ["textured", "flat", "lit", "baked", "wireframe"] },
                "mesh_component": { "type": "string", "enum": ["vertex", "edge", "face"] },
                "scatter_items": { "type": "array", "items": { "type": "string" }, "description": "model paths" },
                "sprinkle_items": { "type": "array", "items": { "type": "string" }, "description": "older name of scatter_items" },
                "brush_radius": { "type": "number" },
                "sculpt_mode": { "type": "string" },
                "terrain3d_paint": {
                    "type": "object",
                    "description": "what the Sculpt tool's Paint Layer mode paints on a Terrain3D node, keys left out keep their value",
                    "properties": {
                        "channel": { "type": "string", "enum": ["texture", "color", "wetness", "navigation", "autoshader"] },
                        "color": { "type": "string", "description": "#rrggbb, for the color channel" },
                        "roughness": { "type": "number", "minimum": -100, "maximum": 100, "description": "percent, for the wetness channel, negative is wetter" }
                    }
                },
                "symmetry": symmetry_schema(),
                "edit_symmetry": edit_symmetry_schema(),
                "terrain3d_edit_regions": { "type": "boolean", "description": "Edit Regions mode of the selected Terrain3D node, a click on a square of the Top view adds or removes a region" },
                "terrain3d_textures": { "type": "boolean", "description": "View > Terrain3D > Textures, off draws each Terrain3D texture as its average color" },
                "terrain3d_background": { "type": "boolean", "description": "View > Terrain3D > World Background, off leaves only the ground the regions hold" },
                "terrain3d_water": { "type": "boolean", "description": "View > Terrain3D > Water, off leaves out the ocean of a Terrain3D node" },
                "terrain_lod": { "type": "boolean", "description": "View > Terrain Level of Detail, on draws far terrain with fewer triangles, off draws every cell (terrain_edit info says how a terrain is drawn)" },
                "theme": { "type": "string", "enum": ["dark", "light", "system"], "description": "Editor colors. system follows the OS app mode and falls back to dark." },
                "keymap": { "type": "string", "enum": ["trenchbroom", "hammer", "blender"], "description": "Keyboard shortcut preset, get_state reports it as editor.keymap. In the hammer preset Select All in the Texture tool selects the faces of the selected brushes." },
                "language": { "type": "string", "enum": ["en", "de", "fr", "es", "pt", "ru", "zh-Hans", "ja"], "description": "Language of the menus, panels and messages. Tool names, MCP replies and errors stay English." },
                "ui_scale": { "type": "number", "description": "Interface scale, 1 is 100%" },
                "follow_display_scaling": { "type": "boolean" },
                "live_mode": { "type": "boolean", "description": "Send edits to a Godot editor that has the map open before saving" },
                "draw_depth_from_selection": { "type": "boolean", "description": "Brushes drawn in a 2D view take the selection's extent along the view axis instead of the last drawn brush's, like Hammer" },
                "live_link_port": { "type": "integer", "description": "Port of the Godot live link, 7842 unless the Godot project changed trenchdot/live_link_port" },
                "mcp": { "type": "boolean", "description": "false turns MCP off like the switch in Preferences: this answer is the last, the servers close right after it and only a person can turn MCP back on" }
            } }
        }),
        json!({
            "name": "set_camera",
            "description": "Moves a viewport camera. 3d uses position and look_at, 2d views use center and zoom (pixels per unit, clamped to 0.005..64). focus frames given bounds.",
            "inputSchema": { "type": "object", "properties": {
                "view": { "type": "string", "enum": ["3d", "top", "front", "side"] },
                "position": vec3_schema("3d camera position"),
                "look_at": vec3_schema("3d look target"),
                "center": vec3_schema("2d view center"),
                "zoom": { "type": "number" },
                "focus": { "type": "object", "properties": { "min": vec3_schema("min"), "max": vec3_schema("max") } }
            }, "required": ["view"] }
        }),
        json!({
            "name": "screenshot",
            "description": "PNG of the whole window or of one viewport. Use after changes to verify them visually. width and height render a view's camera offscreen at that size (each clamped to 16..4096), larger than its docked pane; width or height alone keeps the pane's aspect ratio. overlays: false renders a beauty shot without the grid, entity boxes, trigger volumes, edges, selection outlines and tint, links and gizmos, the default for offscreen captures. A viewport capture without width and height shows the pane as it is unless overlays is false. source: godot instead asks the Godot editor connected over the live link to render the scene using this map, with its real lights, environment, fog and post processing, from the 3d view's camera or from position and look_at (map units) with fov, 1280x720 unless width or height is given (each defaults on its own and is clamped to 16..4096). position, look_at, fov and build only apply to godot captures. It needs the map saved in the open project and a scene open in Godot whose TrenchDotMap builds it. Without live mode Godot first builds the map as shown here, like build_in_godot; build: false captures what Godot has. Errors and warnings Godot logged meanwhile come back as text.",
            "inputSchema": { "type": "object", "properties": {
                "target": { "type": "string", "enum": view_enum, "default": "window" },
                "source": { "type": "string", "enum": ["editor", "godot"], "default": "editor" },
                "width": { "type": "integer" }, "height": { "type": "integer" },
                "overlays": { "type": "boolean", "description": "Draw the editor overlays. Defaults to false with width and height, true without." },
                "position": vec3_schema("godot source: camera position, default the 3d view's"),
                "look_at": vec3_schema("godot source: look target, default along the 3d view"),
                "fov": { "type": "number", "description": "godot source only, editor captures use the view's camera: horizontal field of view in degrees, default the 3d view's" },
                "build": { "type": "boolean", "description": "godot source: build the map as shown here before capturing, default true unless live mode is on" }
            } }
        }),
        json!({
            "name": "walkability",
            "description": "Where an agent can walk, for an agent sized in meters (radius, height, max_climb) and degrees (max_slope). The Godot editor connected over the live link bakes a navigation mesh of the scene that builds this map, from the collision the game has (clip brushes block, triggers, doors and platforms do not), and the 3D and 2D views show it: the biggest connected area in bluish green, every island cut off from it in vermillion. Returns the walkable area in square meters, the island count, the main area's bounds, and the area, center and bounds (map units) of each cut off island, largest first, so blocked doorways, steps higher than max_climb and gaps narrower than twice the radius can be found without a screenshot. Wall, roof and furniture tops show up as small islands too. Needs the map saved in the open project and a scene open in Godot whose TrenchDotMap builds it. Without live mode Godot first builds the map as shown here, like build_in_godot. The agent sizes are kept for the next call and for the overlay, which bakes again after edits until show: false or run_action toggle_walkable hides it. Cannot run inside scripts.",
            "inputSchema": { "type": "object", "properties": {
                "radius": { "type": "number", "description": "Agent radius in meters, default 0.3 or the last one used" },
                "height": { "type": "number", "description": "Agent height in meters, default 1.8" },
                "max_climb": { "type": "number", "description": "Highest step the agent climbs in meters, default 0.3" },
                "max_slope": { "type": "number", "description": "Steepest walkable slope in degrees, default 45" },
                "show": { "type": "boolean", "description": "Show the overlay in the views, default true" }
            } }
        }),
        json!({
            "name": "simulate_input",
            "description": "Plays real mouse and keyboard input into the UI frame by frame, like a user. Positions are points relative to target (window or a viewport), or world coordinates projected through that viewport. Event types: move, click, double_click, drag (from x,y or world to to/to_world), release, key (key name like Delete, A, Enter, F2), text, scroll (delta), motion (dx, dy, raw mouse movement with no pointer position, as mouse look reads it). modifiers: ctrl, shift, alt. A drag with release: false keeps its button and modifiers held at its end after the call returns, with held: true in the reply, so a screenshot can show the drag in progress; move events then carry it on, and a release event (at both x and y, or world, or where the pointer is) in a later call drops it. The drag, and the modifiers it forces on the keyboard, stay held until that release, a new_map or a successful close_tab action, or MCP going off. Clicks and drags are refused while a drag is held.",
            "inputSchema": { "type": "object", "properties": {
                "target": { "type": "string", "enum": view_enum, "default": "window" },
                "events": { "type": "array", "items": { "type": "object", "properties": {
                    "type": { "type": "string", "enum": ["move", "click", "double_click", "drag", "release", "key", "text", "scroll", "motion"] },
                    "x": { "type": "number" }, "y": { "type": "number" },
                    "world": vec3_schema("world position (viewport targets)"),
                    "to": { "type": "array", "items": { "type": "number" }, "description": "drag end [x, y], an {x, y} object works too" },
                    "to_world": vec3_schema("drag end in world"),
                    "button": { "type": "string", "enum": ["left", "right", "middle"] },
                    "modifiers": { "type": "array", "items": { "type": "string", "enum": ["ctrl", "shift", "alt"] } },
                    "key": { "type": "string" }, "text": { "type": "string" }, "delta": { "type": "number" },
                    "dx": { "type": "number" }, "dy": { "type": "number" },
                    "steps": { "type": "integer", "description": "frames used for a drag, default 8" },
                    "release": { "type": "boolean", "description": "drag only: false keeps the button held at the drag's end until a release event, default true" },
                    "keys": { "type": "array", "items": { "type": "string" }, "description": "drag only: keys held from before the press until after the release, like [\"Space\"] for the Hammer preset's camera. Needs a drag that releases" }
                }, "required": ["type"] } }
            }, "required": ["events"] }
        }),
        json!({
            "name": "validate_map",
            "description": "Checks the map for problems: invalid brushes, entities without definitions, entities whose class the FGD Godot builds with lacks (build_lacks_class, naming the default map settings from the game config export, until a build in the connected Godot reports what it built: godot_missing_class for each class it built as a plain node and godot_warning for each warning of that build), scenes Godot shows built from the map with other entity definitions than its map settings hold now (godot_stale_scene), broken I/O targets, output names the entity definitions do not know, inputs the target answers to neither as a declared input nor as a method or property of its Godot class or script (Node methods such as set_visible are valid inputs), brush entities without brushes (brush_entity_empty) and point entities with brushes, which Godot drops (point_class_brushes), face materials the project does not have (missing_material, one per material, after looking for material files added since the last scan, or material_outside_project for a name that is a path out of the project), faces of two brushes that lie on one plane and overlap where both still draw in the Godot build, so they z-fight (coplanar_faces, one per brush pair, naming the other brush and where they overlap; tool textures, faces the build hides and overlaps under 3 units wide are left out), model paths no file answers to (missing_model, one per path, naming the first entity and a file of the same name with another extension), and what runs GDScript from the map when the scene plays (map_script warnings: logic_script entities with a source or expression, I/O outputs and logic_call entities that can give one code through source, expression, set, call and the like or an input starting with _, and prefab instances whose prefab holds any of these). Every issue has the node id and its bounds. Checks the open map, or with path a map file without opening it (a map open in a tab is checked with its unsaved edits), or with project true every .tdm in the project, returning maps [{path, count, issues}].",
            "inputSchema": { "type": "object", "properties": {
                "path": { "type": "string", "description": "map file to check instead of the open map, res:// and relative paths start at the project" },
                "project": { "type": "boolean", "description": "check every map of the open project" }
            } }
        }),
        json!({
            "name": "random_fill",
            "description": "Covers a grid of cells with pieces from the prefab library (see prefab_library op list), each cell's piece picked by weight, like Brush > Random Fill. pieces: [{name (category/name), weight, rotate (random 90 degree turns, default true)}]. empty: weight of leaving a cell empty. min: the grid's corner [x, y, z], y being the floor. cell: cell size in map units (128). cells: [nx, nz]. seed: same seed, same layout (1 by default). cluster 0..1 gathers each piece into patches of about cluster_size cells (0.5, 4). Pieces should be one cell wide and centered on the origin. The result is one group of plain copies, each copy's entity names prefixed rf<seed>_<n>- so wiring stays apart. replace: a group id from an earlier fill to remove first (reroll). preview: true only returns the layout. Returns the group (also as id, like trim and hierarchy add_group), cells per piece and a sketch (a letter per piece in order, . empty).",
            "inputSchema": { "type": "object", "properties": {
                "pieces": { "type": "array", "items": { "type": "object", "properties": { "name": { "type": "string" }, "weight": { "type": "number" }, "rotate": { "type": "boolean" } }, "required": ["name"] } },
                "empty": { "type": "number" }, "min": vec3_schema("grid corner"), "cell": { "type": "number" },
                "cells": { "type": "array", "items": { "type": "integer" } }, "seed": { "type": "integer" }, "cluster": { "type": "number" },
                "cluster_size": { "type": "number" }, "replace": { "type": "integer" }, "preview": { "type": "boolean" }
            }, "required": ["pieces"] }
        }),
        json!({
            "name": "trim",
            "description": "Lays strips of brush along face edges, standing out from the face: baseboards on bottom edges, crown molding on top edges, borders around floor faces, frames around openings. Works on faces [[brush, face], ...], or the upright faces of brushes in ids, or the selection. edges: bottom (default), top, sides or all. height: how far the strip runs over the face (6), depth: how far it stands out (2), inset: gap from the edge (0), material (the current one). on_floor (default true) skips bottom edges with no floor under them, like the underside of a lintel. collision false (default) wraps the strips in func_detail_illusionary. Where two trimmed faces meet one strip reaches into the corner, so they never overlap.",
            "inputSchema": { "type": "object", "properties": {
                "faces": { "type": "array", "items": { "type": "array", "items": { "type": "integer" } } }, "ids": { "type": "array", "items": { "type": "integer" } },
                "edges": { "type": "string", "enum": ["bottom", "top", "sides", "all"] }, "height": { "type": "number" }, "depth": { "type": "number" },
                "inset": { "type": "number" }, "material": { "type": "string" }, "on_floor": { "type": "boolean" }, "collision": { "type": "boolean" }
            } }
        }),
        json!({
            "name": "find_entities",
            "description": "Finds entities by part of their classname, key and value, like the Find and Replace dialog. Case never matters and empty fields are ignored, but at least one is needed. A key and a value together have to match on the same property. exact true wants the whole text to match instead of a part of it. Hidden and locked entities are left out. select true selects every hit and frames it in the views, no hits leave the selection as it was. Returns total and the first limit (200) hits with id, name, classname, properties and bounds.",
            "inputSchema": { "type": "object", "properties": {
                "classname": { "type": "string" }, "key": { "type": "string" }, "value": { "type": "string" },
                "exact": { "type": "boolean" }, "select": { "type": "boolean" }, "limit": { "type": "integer", "default": 200 }
            } }
        }),
        json!({
            "name": "replace_material",
            "description": "Replaces one material with another on brush and mesh faces (their blend material too), terrain layers and the material overrides of scatter sets and their palette entries, as one undo step, like the Find and Replace dialog. Only the material name changes, so every face keeps its offset, scale and rotation. scope: map (default) or selection, which is the selected faces, else the geometry and scatter sets of the selected nodes. dry_run true only counts. Returns changed (the sum), faces, terrain_layers and scatter_materials. A material that is not used is not an error, changed is 0.",
            "inputSchema": { "type": "object", "properties": {
                "from": { "type": "string" }, "to": { "type": "string" },
                "scope": { "type": "string", "enum": ["map", "selection"] }, "dry_run": { "type": "boolean" }
            }, "required": ["from", "to"] }
        }),
        json!({
            "name": "create_polygon_brush",
            "description": "Extrudes a flat outline of corners into brushes and selects them, like the editor's Polygon tool. points are the corners [[x, y, z], ...] on one plane, in either winding. The plane is across axis (x, y or z) or normal [x, y, z], not both, and the prism runs height units from the plane along it, against it when negative (default one grid cell). Without axis or normal the one coordinate all points share is the axis. A convex outline makes one brush, a concave one is cut into convex pieces and makes one brush per piece, all as one undo step. Repeated and collinear points are dropped. An outline that crosses or touches itself, has no area or has points off the plane is refused. New faces take material (default the current one) with default alignment. With wall, a thickness in units, the points are a path instead and every segment becomes a wall brush that thick, mitred at the corners and square ended where a corner is sharper than about 30 degrees, all in a new selected group; two points are enough, closed (default false) also runs a wall from the last point back to the first, align is outside (default, keeps the floor plan a closed path draws), center or inside, height defaults to the Polygon tool's wall height (128), and with points on a floor the axis defaults to y. holes [[[x, y, z], ...], ...] are outlines on the same plane cut through the prism, each wholly inside points and apart from the others, the rest split into convex brushes; not with a path. With trim the points are a path the same way and a cross section is swept along every segment, mitred at the corners, in a new selected group: trim is skirting, kerb, cornice or ledge, sized by trim_size [depth, height] (default the Polygon tool's, 4 by 12), or a list of [x, y] profile points, x away from the path and y along the axis, a concave profile making a brush per convex piece and segment; closed works as for walls, align (default inside) puts the profile's x on that side of the path, center centres it on the path, and height is not used. With strip, a width in units, the points are a path the same way and become a raised strip that wide, centred on the path and height tall (default the Polygon tool's, 8), like a pavement or road. Where it overlaps brushes of an existing group named Strip it is cut back to meet them flush and joins that group instead of making a new one, so branches and crossings form junctions; closed works as for walls, and the reply says joined. round [radius, segments] rounds every corner of the outline, its holes or the path into an arc of 1 to 16 straight pieces touching both edges radius from its centre, shrunk where the edges are too short to take at most half of each; the ends of an open path stay sharp, and a radius of 0 changes nothing. Returns the new brush ids and their bounds, and for walls, trim and a strip the group id.",
            "inputSchema": { "type": "object", "properties": {
                "points": { "type": "array", "items": vec3_schema("corner"), "minItems": 2, "maxItems": 256 },
                "holes": { "type": "array", "items": { "type": "array", "items": vec3_schema("corner"), "minItems": 3, "maxItems": 256 }, "maxItems": 32, "description": "outlines cut through the prism" },
                "wall": { "type": "number", "description": "wall thickness, makes walls along the path" }, "strip": { "type": "number", "description": "strip width, makes a raised strip along the path" }, "closed": { "type": "boolean" }, "align": { "type": "string", "enum": ["outside", "center", "inside"] },
                "trim": { "type": ["string", "array"], "description": "skirting, kerb, cornice, ledge or [[x, y], ...] profile points, sweeps a trim along the path", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 } },
                "trim_size": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[depth, height] of a named trim" },
                "round": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[radius, segments] corner rounding" },
                "axis": { "type": "string", "enum": ["x", "y", "z"] }, "normal": vec3_schema("extrusion direction for an outline on a slanted plane"),
                "height": { "type": "number" }, "material": { "type": "string" }, "parent": { "type": "integer", "description": "group, layer or brush entity to insert into" }
            }, "required": ["points"] }
        }),
        json!({
            "name": "sweep_faces",
            "description": "Sweeps brush faces along a path into a run of convex brushes, one per segment and face, as one undo step, like TrenchBroom's sweep tool. Works on faces [[brush, face], ...] or the selected faces. All faces share one frame, so faces picked side by side (a corridor's end faces) bend around one pivot. They all travel along their summed normal, so faces at an angle to each other go out on a slant, and faces pointing opposite ways are refused. path: straight (default), arc, s_bend or curve. A curve leaves the faces along their normal and runs smoothly through points [[x, y, z], ...] in order, or through a chain of point entities linked by target (the Path tool's path_corner chains) named by chain, the targetname or id of its first point, by default the chain that starts nearest the faces; a bend tighter than the faces reach is refused, and the faces never roll around the curve on their own. length: distance along the face normal for straight and s_bend (128), radius (or length) of the arc's center line. angle: degrees an arc turns, more than 0 up to 720 (90), bend picks the side. offset: sideways shift of an s_bend (64). bend: up, down, left or right (default), seen looking at the faces, on a floor or ceiling up is -Z. segments 1 to 128 (8). rise: height gained along +Y (0), an arc with rise is a spiral. twist: degrees around the normal (0). end_scale: size at the end (1). New faces take the material and alignment of the source brush's faces that point the same way. The source brushes stay as they are, and the new brushes are selected.",
            "inputSchema": { "type": "object", "properties": {
                "faces": { "type": "array", "items": { "type": "array", "items": { "type": "integer" } } },
                "path": { "type": "string", "enum": ["straight", "arc", "s_bend", "curve"] }, "bend": { "type": "string", "enum": ["up", "down", "left", "right"] },
                "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 } },
                "chain": { "type": ["string", "integer"] },
                "length": { "type": "number" }, "radius": { "type": "number" }, "angle": { "type": "number" }, "offset": { "type": "number" },
                "segments": { "type": "integer" }, "rise": { "type": "number" }, "twist": { "type": "number" }, "end_scale": { "type": "number" }
            } }
        }),
        json!({
            "name": "place_along_path",
            "description": "Places a piece along a smooth curve through points [[x, y, z], ...] in order, or through a chain of point entities linked by target (the Path tool's path_corner chains) named by chain, the targetname or id of its first point, by default the chain that starts nearest the piece, as one undo step. The piece is ids or the selection, leaving out the points of any chain; its long axis (X or Z of its bounds) runs along the curve and its bottom sits on it. mode: repeat (default) places copies spaced about spacing apart (64), evened out so the first and last sit on the ends, and upright (default true) keeps them standing straight on slopes, like fence posts. bend lays the piece's brushes and meshes end to end, stretched to fill the curve with whole copies, and bends them into one mesh per source with the texture running on, like a road, trim or pipe. cable hangs a round tube between each pair of points, sag (32) below the straight line at the middle of each span, radius (2), sides 3 to 64 (6), in material (the current one), and needs no piece. stairs needs no piece either: straight flights of brushes in material run from point to point, each point's y being the floor there, a level span becomes a walkway, every point between the ends gets a landing width square that the flights stop at, and everything is solid down to one step under the lowest point; width (64) is the stairs' width, step_height (8) the tallest a step may be, so a flight takes ceil(rise / step_height) even steps, and clip_ramp (false) adds a ramp brush in the game's clip texture over each flight touching the step noses. winders (false) turns a corner of 30 to 120 degrees between two flights climbing the same way on wedge steps instead of a flat landing, the point's height then being the middle of the turn. Points that stand straight above each other are an error. Returns the new ids, which are selected.",
            "inputSchema": { "type": "object", "properties": {
                "mode": { "type": "string", "enum": ["repeat", "bend", "cable", "stairs"] }, "ids": { "type": "array", "items": { "type": "integer" } },
                "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 } },
                "chain": { "type": ["string", "integer"] }, "spacing": { "type": "number" }, "upright": { "type": "boolean" },
                "sag": { "type": "number" }, "radius": { "type": "number" }, "sides": { "type": "integer" }, "material": { "type": "string" },
                "width": { "type": "number" }, "step_height": { "type": "number" }, "clip_ramp": { "type": "boolean" }, "winders": { "type": "boolean" }
            } }
        }),
        json!({
            "name": "bevel_edges",
            "description": "Bevels brush edges as one undo step, like Brush > Bevel Edges. The brushes are ids or the selected ones. edges [[[x, y, z], [x, y, z]], ...] names the edges by their two corners in either order, an edge any brush lacks is skipped, and without edges every edge of the brushes is bevelled. width (8) is how far the cut reaches into both faces beside an edge. segments 1 to 16 (1): one is a flat chamfer, more round the edge off along an arc that touches both faces width from the edge. Each bevel adds a face per segment, so the brush stays convex, and the new faces continue the texture of the face they lean towards. A width that reaches across a face beside the edge is an error. Returns the changed brush ids and their face counts.",
            "inputSchema": { "type": "object", "properties": {
                "ids": { "type": "array", "items": { "type": "integer" } },
                "edges": { "type": "array", "items": { "type": "array", "items": vec3_schema("corner"), "minItems": 2, "maxItems": 2 } },
                "width": { "type": "number" }, "segments": { "type": "integer" }
            } }
        }),
        json!({
            "name": "create_roof",
            "description": "Adds a solid roof as one undo step, like Brush > Add Roof, and selects its brushes. The footprint is wings [{min: [x, z], max: [x, z], ridge: x|z}] with base, the height it rests on, or else the footprints of the brushes in ids or the selection, each brush one wing, resting on their highest top. A wing's ridge runs along its longer side unless ridge says otherwise. A ridge end that runs into another wing stretches to that wing's center line, so an L or a T meets in valleys; the other ends are gable (default) or hip as ends says. pitch (30, 5 to 75) is the slope in degrees for every wing, so a narrower wing has a lower ridge. material defaults to the current one. The brushes do not overlap. Returns their ids and the base.",
            "inputSchema": { "type": "object", "properties": {
                "wings": { "type": "array", "items": { "type": "object", "properties": {
                    "min": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
                    "max": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
                    "ridge": { "type": "string", "enum": ["x", "z"] }
                } } },
                "ids": { "type": "array", "items": { "type": "integer" } }, "base": { "type": "number" }, "pitch": { "type": "number" },
                "ends": { "type": "string", "enum": ["gable", "hip"] }, "material": { "type": "string" }
            } }
        }),
        json!({
            "name": "auto_materials",
            "description": "Paints the brushes in ids or the selection by face class as one undo step, like Texture > Auto Materials. Faces within about 45 degrees of level are floor (facing up) or ceiling (facing down). A wall is an inside_wall when rays from it straight ahead and 45 degrees to either side all hit a brush, else an outside_wall. A class left out or empty keeps its materials. Returns how many faces each class painted.",
            "inputSchema": { "type": "object", "properties": {
                "ids": { "type": "array", "items": { "type": "integer" } }, "floor": { "type": "string" }, "ceiling": { "type": "string" },
                "inside_wall": { "type": "string" }, "outside_wall": { "type": "string" }
            } }
        }),
        json!({
            "name": "prefab_library",
            "description": "The prefab library of the Prefabs panel: ready made pieces (stairs, doorways, pillars, rooms, details) that come with the editor on dev materials, and the project's own .tdm files in res://prefab_library, one folder per category. ops: list {query} (name is category/name, size in map units, source builtin or project), paste {name, origin (centers it there), offset, parent} (plain copies, no link back), copy {name} (the clipboard text), add {name, category, ids (default the selection), keep_position} (saves them as a new project entry, moved so their bottom center sits on the origin, or where they are with keep_position, for kit pieces built around the origin). run_action paste also takes TrenchBroom clipboard text.",
            "inputSchema": { "type": "object", "properties": {
                "op": { "type": "string", "enum": ["list", "paste", "copy", "add"] }, "name": { "type": "string" }, "query": { "type": "string" },
                "category": { "type": "string" }, "origin": vec3_schema("paste: center here"), "offset": vec3_schema("paste: move by"),
                "parent": { "type": "integer" }, "ids": { "type": "array", "items": { "type": "integer" } }, "keep_position": { "type": "boolean" }
            } }
        }),
        json!({
            "name": "scatter",
            "description": "Scatter trees, rocks and foliage into scatter sets that live on their own layers and only cover their target surfaces. A set is its own palette: its items are the models it scatters, each switched on or off for painting. ops: palette {items: [model path or {source, weight, scale: [min, max], spacing, align, tilt, sink, enabled}], preset: {presets}, kind: props|foliage} (the listed models become the active set's painted models, the others are switched off and keep their instances, or with replace: true they go together with their instances; a model path must name a file in the open project; without an active set this starts one), install_models (writes the 18 embedded Blockbench nature models to res://trenchdot/nature, keeping files already there; the glTF trees and bushes are a download, see project_content), new_set {name, preset or items, targets, collision, cast_shadows, visibility_range, chunk_size, material}, activate {id}, paint {center [x, y, z] or [x, z] dropped onto what is below, scattered props included, normal, radius, density, slope, height, falloff, avoid_other_sets, only_targets, exposed_only, clearance, seed (a new random one each call unless given), erase} (erase true removes instead; a set without targets takes the surface under the first dab as its target, which can be another set's instances), stroke {points, ...}, erase {center, radius, amount}, fill {id, targets, min: [x, z], max: [x, z], density, slope, height, exposed_only, clearance, seed} (whole target area, or the part between min and max in map units, on brush terrains and Terrain3D alike; an area too large for the density is an error; exposed_only skips points with geometry above them within clearance units, default 512, so nothing grows under slabs), toggle_target {target} (a scatter set works too, so foliage grows on scattered rocks), material {material, item} (retextures the whole set, or one item when item is given, empty clears it), clear, delete {id} (removes the set with its instances, and its layer once that is empty), get {id}, to_entities {id}. Items or a preset passed to paint, stroke or fill become the active set's painted models; other settings apply to that call only. Painting a set whose models are all switched off is an error.".replace("{presets}", &presets),
            "inputSchema": { "type": "object", "properties": {
                "op": { "type": "string" }, "id": { "type": "integer" }, "name": { "type": "string" },
                "items": { "type": "array", "items": { "type": ["string", "object"] } }, "preset": { "type": "string", "enum": td_doc::scatter::PRESETS },
                "replace": { "type": "boolean", "description": "the listed models become the set's only models" },
                "min": numbers(), "max": numbers(),
                "kind": { "type": "string", "enum": ["props", "foliage"] },
                "center": numbers(), "points": points_schema(), "normal": vec3_schema("surface normal for paint, default up"),
                "erase": { "type": "boolean" }, "avoid_other_sets": { "type": "boolean" },
                "targets": { "type": "array", "items": { "type": "integer" } }, "target": { "type": "integer" },
                "radius": { "type": "number" }, "density": { "type": "number" }, "slope": numbers(), "height": numbers(),
                "falloff": { "type": "number" }, "amount": { "type": "number" }, "seed": { "type": "integer" }, "only_targets": { "type": "boolean" },
                "exposed_only": { "type": "boolean" }, "clearance": { "type": "number" },
                "collision": { "type": "string", "enum": ["none", "box", "convex", "decomposition", "trimesh"] }, "cast_shadows": { "type": "boolean" }, "visibility_range": { "type": "number" },
                "output": { "type": "string", "enum": ["set", "entities"], "description": "paint into a scatter set (default) or place one point entity per instance" },
                "overwrite": { "type": "boolean", "description": "install_models replaces files already there" },
                "chunk_size": { "type": "number" }, "material": { "type": "string" }, "item": { "type": "integer" }
            }, "required": ["op"] }
        }),
        json!({
            "name": "blend",
            "description": "Material blending. Terrains blend their four layers, displacements and brush or mesh faces blend towards a blend material stored per face. ops: set_material {faces or ids, material}, clear_material, dab {center, mode: paint|erase|smooth|sharpen|noise|slope|height, falloff: smooth|linear|constant|spray, radius, strength 0..1, layer, slope [min, max], height [min, max], noise_scale, seed, symmetry (mirrors dab and stroke across planes, off, x, z, xz or an object, the bar's setting when not given)}, stroke {points, ...}, weights {center, id} (terrain weights at a point). Settings not given (mode, falloff, radius, strength, layer, noise_scale, seed, symmetry) are the Blend tool's current ones, which a person can change between calls, so pass what a script depends on. Targets are the selection (ids selects first) or everything blendable.",
            "inputSchema": { "type": "object", "properties": {
                "op": { "type": "string", "default": "dab" }, "ids": { "type": "array", "items": { "type": "integer" } },
                "faces": { "type": "array", "items": { "type": "array", "items": { "type": "integer" } } }, "material": { "type": "string" },
                "center": numbers(), "points": points_schema(), "mode": { "type": "string" }, "falloff": { "type": "string" },
                "radius": { "type": "number" }, "strength": { "type": "number" }, "layer": { "type": "integer" }, "slope": numbers(), "height": numbers(),
                "noise_scale": { "type": "number" }, "seed": { "type": "integer" }, "id": { "type": "integer" },
                "symmetry": symmetry_schema()
            } }
        }),
        json!({
            "name": "gameplay",
            "description": "Gameplay setups with the Godot addon's entity library. ops: make_door {ids, kind: hinged (alias rotating)|sliding, side: left|right, angle, direction: up|down|left|right, lip, trigger, properties} (hinge and travel computed from the brushes), make_platform {ids, travel [x, y, z] (default [0, 128, 0]), mode: toggle (default)|ping_pong|once or 0|1|2, properties}, make_button {ids, target, input, properties}, brush_entity {ids, classname, properties, outputs}, volume {classname: trigger_once|trigger_multiple|trigger_call|trigger_spawn_area|trigger_hurt|trigger_teleport|trigger_push, min, max, properties, outputs}, link {from, to, output, input, parameter, delay} (names the target when needed, output and input default to the only one the definitions offer), place {classname (one the entity definitions know, an unknown one is an error naming similar ones), origin ([x, z] or snap_to_ground drops it onto the ground), angles, properties, outputs}, gizmos {ids} (viewport handle positions). outputs on make_door, make_platform and make_button are added to the new entity next to the ones the wizard wires. In a project without the Gameplay entities pack, make_door, make_platform, make_button, volume and place install it first and say so in gameplay_pack, or fail when the project's addon has no pack. Outputs can target /root/Node paths, @groups, targetnames with * wildcards or !activator, calling GDScript or C# methods.",
            "inputSchema": { "type": "object", "properties": {
                "op": { "type": "string" }, "ids": { "type": "array", "items": { "type": "integer" } }, "kind": { "type": "string" }, "side": { "type": "string" },
                "angle": { "type": "number" }, "direction": { "type": "string" }, "lip": { "type": "number" }, "trigger": { "type": "boolean" },
                "travel": vec3_schema("offset in map units"), "mode": { "type": ["integer", "string"], "description": "make_platform: toggle, ping_pong or once, or 0, 1, 2" }, "target": { "type": "string" }, "input": { "type": "string" }, "output": { "type": "string" },
                "classname": { "type": "string" }, "min": vec3_schema("volume min"), "max": vec3_schema("volume max"), "properties": { "type": "object" }, "outputs": outputs_schema(),
                "from": { "type": "integer" }, "to": { "type": "integer" }, "parameter": { "type": "string" }, "delay": { "type": "number" },
                "origin": numbers(), "angles": vec3_schema("pitch yaw roll"), "snap_to_ground": { "type": "boolean" }
            }, "required": ["op"] }
        }),
        json!({
            "name": "code_reference",
            "description": "How to use an entity from game code: its definition, gizmos, and generated GDScript and C# classes, usage snippets (calling inputs, connecting outputs, TrenchDotIO events) and the TrenchDot .tres resource. Without classname lists every entity and tool.",
            "inputSchema": { "type": "object", "properties": {
                "classname": { "type": "string" }, "kind": { "type": "string", "enum": ["all", "gdscript", "csharp", "gdscript_usage", "csharp_usage", "fgd"] }
            } }
        }),
        json!({
            "name": "hierarchy",
            "description": "Layers and groups. New objects go into the innermost open group, else the current layer. ops: add_layer {name, default Layer N} (becomes current), add_group {name, parent, open (default true)}, open_group {id} (a group), close_group {all}, set_current_layer {id}, reparent {ids, parent} (into a layer or group, brushes and meshes also into a brush entity; returns the count as moved and the ids), rename {id, name} (layers, groups and scatter sets take it as their name and need one, a scatter set's own layer is renamed with it, other objects get a name shown in place of brush12 and the like and an empty name brings the default back, entities keep their targetname), set_flags {ids, hidden, locked, omit_from_export}. Locked layers and groups accept no new objects.",
            "inputSchema": { "type": "object", "properties": {
                "op": { "type": "string" }, "name": { "type": "string" }, "id": { "type": "integer" }, "parent": { "type": "integer" },
                "ids": { "type": "array", "items": { "type": "integer" } }, "open": { "type": "boolean" }, "all": { "type": "boolean" },
                "hidden": { "type": "boolean" }, "locked": { "type": "boolean" }, "omit_from_export": { "type": "boolean" }
            }, "required": ["op"] }
        }),
        json!({
            "name": "set_map_properties",
            "description": "Sets worldspawn keys, e.g. message, sun_angles, sun_color, sun_energy, ambient_color, sky_top_color, sky_horizon_color, sky_ground_color, fog_color, fog_density, ambient_energy, sky_energy, glow_intensity (Godot glow for emissive materials and lamps), ssr (1 turns on Godot's screen space reflections for wet streets and glossy floors). null removes a key.",
            "inputSchema": { "type": "object", "properties": { "properties": { "type": "object" } }, "required": ["properties"] }
        }),
        json!({
            "name": "bake_lighting",
            "description": "Bakes the light, sun shadow and ambient occlusion maps of the static geometry into the map, like Godot > Bake Lighting, and switches the view to baked shading. The Godot addon builds the stored bake into a LightmapGI. Moving brush entities, triggers and tool textures are left out. A light's bake_mode key (auto, baked, bounce, realtime) picks how it is baked, auto bakes it unless a targetname or start_on 0 lets I/O switch it. quality: preview, medium, high or final. texel_size: map units per light map texel, 2 to 128, 16 by default. softness 0..1 spreads lights without a light_size so shadows get soft edges. backend: cpu, gpu (falls back to the CPU without a usable GPU) or hybrid (GPU and all cores share the work). Options not given keep what the map was last baked with. view: lit (textures with the bake), light, shadow or occlusion shows that map. bake: false only changes the view. remove: true drops the bake. The bake also fills the open space with light probes for moving objects, light_probe entities add more. Returns the atlas size, the counts, the probe count, the GPU that took part (gpu, or gpu_error when it could not), whether the map has a bake (has_bake) and whether it changed since (out_of_date).",
            "inputSchema": { "type": "object", "properties": {
                "quality": { "type": "string", "enum": ["preview", "medium", "high", "final"] },
                "texel_size": { "type": "number" }, "softness": { "type": "number" },
                "backend": { "type": "string", "enum": ["cpu", "gpu", "hybrid"] },
                "view": { "type": "string", "enum": ["lit", "light", "shadow", "occlusion"] },
                "bake": { "type": "boolean" }, "remove": { "type": "boolean" }
            } }
        }),
        json!({
            "name": "terrain_edit",
            "description": "Shapes a terrain (id, else the selected or first one). Unlike run_action sculpt, which takes the Sculpt tool's settings, the defaults here are fixed so a script replays the same: radius 256, strength 16, height 0, step 32, layer 1. ops: sculpt {center, mode: raise|lower|smooth|flatten|noise|terrace|paint_alpha|erase_alpha|paint_layer|hole|unhole|add_tile|remove_tile, radius, strength, height, step, layer, seed (noise pattern, default 7, a path adds one per dab)} (add_tile makes the square tile of chunk_cells cells under center solid, growing the grid with flat ground and holes around the tile when it lies outside; remove_tile cuts it out and crops border tiles left empty, the last tile stays), sculpt_path {points, spacing (default radius / 2), ...}, paint_path {points, layer, radius, strength (default 1)}, flatten_rect {min [x, z], max [x, z], height, margin} (building pads), ramp {from [x, y, z], to [x, y, z], width, margin} (roads and slopes), erode {iterations, talus}, auto_paint {rock_slope, top_height, low_height} (world heights) or auto_paint {sea_level} (the default bands measured from sea_level, from the lowest point without it), set_layers {layers: [[material, tile, detile, sharpen]]} (detile 0..1 breaks up the repeat for paths, sharpen 0..1 keeps it crisp), holes {center, radius, hole} or holes {min [x, z], max [x, z], hole} for a rectangle, clear_layer {layer} (layer is required; removes that layer's paint everywhere, so a script that repaints an area gives the same result no matter how many times it runs). resize {north, south, west, east (whole cells to add when positive or remove when negative on that side), or cells [x, z] (the target counts, resized around the center with an odd cell going east or south, not with the sides or cell_size), cell_size (the new spacing, resampled over the same area, applied after the sides), fill: edge|zero (what new ground gets, default edge repeats the edge height and paint), scatter: drop|keep (drop, the default, removes scatter on this terrain over ground that goes), dry_run} (grows, crops or resamples the terrain and keeps heights, paint and holes at the same world position; a terrain has 1 to 2048 cells along each axis and a cell size from 0.001 to 100000; replies {changed, resolution, cells, cell_size, origin, bounds, scatter_removed, scatter_moved, detail_lost}, a dry_run only the plan, and a resize that changes nothing is changed false with no undo step). symmetry (off by default, so scripts replay the same; off, x, z, xz or {axes, center: terrain|world|custom, x, z}) mirrors sculpt, sculpt_path, paint_path and holes by center across planes through the terrain's center, the world origin or a custom position, and is an error on any other op. probe [x, z] returns the height there, after the op, or alone without op to only read it. info {id} reads the terrain and how the views draw it: {id, resolution, cells, cell_size, origin, drawn: clipmap|chunks|hidden, fallback (why a terrain is drawn with chunks while set_editor terrain_lod is on, else null), clipmap (null unless drawn is clipmap): {gpu_bytes, uploads: {whole, partial, partial_cells} (texture writes since the clipmap was made, an edit writes only the vertices it changed), triangles (in the last view that drew it)}}. A Terrain3D node id (see the terrain3d tool) takes sculpt, sculpt_path, flatten_rect, ramp, holes {center, radius, hole} and probe, and adds paint_texture {center, or points and spacing, texture (the Terrain3D texture id, 0 to 31, required), mode: base|spray, radius, strength (0 to 1, default 1)}, paint_color {center or points, color #rrggbb (required unless erase), strength (0 to 1, default 1), erase (back to white)}, paint_wetness {center or points, roughness (Terrain3D's modifier, -100 to 100 percent, negative is wetter, default -50), strength, erase (back to 0)} and paint_navigation or paint_autoshader {center or points, on (default true)} (Terrain3D's color map, roughness and navigable area and autoshader bits; color and wetness blend toward the target by falloff times strength like Terrain3D's brushes, the bits change on every vertex inside the radius; points are spaced radius * 0.4 apart unless spacing is given); the layer ops are refused with a hint. On Terrain3D probe returns the surface height (null over a hole or without a region) and probe {region, base, overlay, blend, hole, navigation, auto, color (#rrggbb, white without a color map), roughness (percent, 0 without a color map)} of the nearest vertex. The reply lists the regions changed, the edit stays here until the Terrain3D is sent to Godot.",
            "inputSchema": terrain_edit_schema()
        }),
        json!({
            "name": "terrain3d",
            "description": format!(
                "The Terrain3D node, Terrain3D data of the open Godot project that Godot alone reads and writes. Ops: {}. link {{data_directory: res://folder, create: {{region_size (256), vertex_spacing (1), columns (2), rows (2)}}}} adds the map's one Terrain3D node for a folder Godot made, or with create makes a new folder (its blank regions are edits that send adds to Godot); info {{id}} reports settings, regions, textures, changed regions, conflicts (Godot changed a region you edited too), unsaved_in_godot (Godot refuses these regions until the scene is saved there, then send again), pending files, refusals, the Godot state (connected, busy while Godot applies the regions a save sent or does another long task, not_running, no_godot, not_installed or restricted), versions, resources (res paths of the material, assets and ocean material, empty for one built into the scene, null for a cache from an older addon), ocean (enabled, sea_level in meters, water_color, null when Godot has none) and background (mode none, flat or noise, and noise, whether the cache holds the noise values to draw it); regions {{id, add: [[x, y]], remove: [[x, y]]}} (locations -16 to 15, blank new ground, one undo step); grow {{id, north, south, west, east, dry_run}} adds regions on a side for a positive number and removes for a negative one, dry_run only returns the plan (min, max, add, remove, columns, rows, width_m, depth_m); settings {{id, region_size, vertex_spacing, material, assets, ocean_enabled}} changes the grid, the Terrain3DMaterial and Terrain3DAssets (res:// paths of saved .tres or .res files, \"\" clears one saved as its own file) and the ocean in the open Godot editor as one undo step there (Godot rewrites the region files for a new grid and exports the look again). With no Godot editor running, the live link on and the Godot executable set, a headless Godot changes the grid alone, after a backup to the data folder's .trenchdot/backups, and refuses while the node has unsent edits or a region holds instances; the next time Godot opens the scene it takes the new spacing. The reply holds what the node has after it, the route (live_link or headless), the backup folder and problems on the headless route, and a note or error when the Godot addon is too old to pick the look; send {{id, wait (true)}} writes the edited regions as pending files and has Godot apply them, the reply names the route (live_link, headless or waiting when nobody could be reached, the files stay pending) and the accepted and refused regions with the reason, unsaved_in_godot lists the ones refused as dirty; resolve {{id, region: [x, y], take: godot|mine, discard}} settles a conflict, godot drops your edit, mine sends it over Godot's, and an edit that is no conflict only drops with take godot and discard: true; probe {{id, points: [[x, z]]}} reads height (map units, null over a hole or no region) and base, overlay, blend, hole, navigation, auto, color and roughness per point; export {{id}} has Godot write the folder's cache again (the open editor with the scene, else a headless Godot) when the regions TrenchDot shows are out of date, and replies with the regions it wrote. Sculpt, paint and flatten the node with terrain_edit and its id, and put scatter on it with the scatter tool. Replies are English.",
                super::terrain3d_tool::OPS.join(", ")
            ),
            "inputSchema": { "type": "object", "properties": {
                "op": { "type": "string", "enum": super::terrain3d_tool::OPS }, "id": { "type": "integer", "description": "the Terrain3D node, every op but link" },
                "data_directory": { "type": "string", "description": "link: a res:// folder inside the Godot project" },
                "create": { "type": "object", "description": "link: make the folder with these settings", "properties": {
                    "region_size": { "type": "integer", "enum": [64, 128, 256, 512, 1024, 2048] }, "vertex_spacing": { "type": "number", "description": "meters, 0.25 to 100" },
                    "columns": { "type": "integer" }, "rows": { "type": "integer" }
                } },
                "add": { "type": "array", "items": { "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 } },
                "remove": { "type": "array", "items": { "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 } },
                "north": { "type": "integer" }, "south": { "type": "integer" }, "west": { "type": "integer" }, "east": { "type": "integer" },
                "fill": { "type": "string", "enum": ["zero"], "description": "new regions are blank" }, "dry_run": { "type": "boolean" },
                "region_size": { "type": "integer", "enum": [64, 128, 256, 512, 1024, 2048] }, "vertex_spacing": { "type": "number" },
                "material": { "type": "string", "description": "settings: res:// path of a saved Terrain3DMaterial, \"\" clears it" },
                "assets": { "type": "string", "description": "settings: res:// path of a saved Terrain3DAssets, \"\" clears it" },
                "ocean_enabled": { "type": "boolean", "description": "settings: the Terrain3D ocean" },
                "wait": { "type": "boolean", "default": true }, "region": { "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 },
                "take": { "type": "string", "enum": ["godot", "mine"] }, "discard": { "type": "boolean" }, "points": points_schema()
            } }
        }),
        json!({
            "name": "duplicate",
            "description": "Array duplicate like Hammer's paste special, the Array Copies dialog: count (1 to 512) copies of ids (or the selection), each offset further (one grid step along X by default), turned by rotate [x, y, z] degrees per copy (Godot's rotation_degrees order, rotate_y is the older form for Y only) and scaled by scale (a number or [x, y, z], 1 keeps the size) about pivot, or about the selection's center carried along by the offsets when there is none, never snapped. Each copy is made from the previous one, so turning and scaling accumulate, and the whole run is one undo step. linked makes linked groups that stay in sync. Offsets are used as given, and textures stay locked to the copies while UV lock is on, the editor setting unless uv_lock is passed, like transform.",
            "inputSchema": { "type": "object", "properties": {
                "ids": { "type": "array", "items": { "type": "integer" } }, "offset": vec3_schema("offset per copy"), "count": { "type": "integer", "description": "copies, 1 to 512" },
                "linked": { "type": "boolean" }, "rotate": vec3_schema("degrees per copy about X, Y and Z"), "rotate_y": { "type": "number", "description": "older form of rotate [0, degrees, 0]" },
                "scale": { "type": ["number", "array"], "items": { "type": "number" }, "description": "factor per copy, a number or [x, y, z]" }, "pivot": vec3_schema("rotation and scale pivot"),
                "uv_lock": { "type": "boolean", "description": "keep textures locked to the copies, default the editor's UV lock" }
            } }
        }),
        json!({
            "name": "run_script",
            "description": "Runs a TrenchDot MCP script: {\"format\": \"trenchdot-mcp-script\", \"steps\": [{\"tool\", \"args\", \"save\"}]}. A step's result is saved under its save name; \"$name.path\" in later args is replaced by that value, \"${name.path}\" inside strings by its text, and $$ is a literal $ (a $ that starts no reference, like $5, stays as it is, an unknown $name is an error). \"$a.ids + $b.ids\" joins saved values into one array, and id lists also accept nested arrays such as [\"$a.ids\", \"$b.ids\"]. When a step replaces brushes (CSG, clip_apply) the ids in earlier saved results follow, under id, ids, selection, selected, nodes, letters, copies, entity, group, parent, insert_parent, current_layer, open_groups, targets and keys ending in _id or _ids: in a list a replaced id becomes all of its replacements, a single id its one replacement (a list for several, null when removed). $script_dir (the script's folder, for inline steps the project or working directory) and $project (only while a project is open) are predefined. Pass path to a .json script (res:// and relative paths start at the project), or steps inline. Scripts are shared like maps, so steps only edit and save the map: open_project, screenshot, simulate_input, walkability, run_script, project_content installs other than gameplay, run_action actions that start Godot, build in it or reload the project, run_action copy and cut (they write the system clipboard) and close_tab with discard or close_others, and set_editor live_mode and live_link_port are refused, and run_action undo and redo only reach what the script did in each map. Files a step reads or writes have to be inside the open project, the script's folder or folders passed in vars (drive roots excepted), also once links are followed: the paths of map_file open, open_tab, save, the imports, convert_textures and the exports and the files written next to them, import_model and the files a model names, validate_map, changes_since file, insert_prefab, the prefabs that maps and pasted text name, prefab_library add, and the texture folders that conversions and imports write into. Prefabs, model files, textures and VMF instances that a map or model names elsewhere are left out, network paths are refused before they are touched, map_file open and open_tab also refuse maps of another project, and a save without a path only writes back to the map open when the script started. The run is one undo step in each map it changed, named \"MCP: <label>, N steps\" (label defaults to the file name), and the open map's is returned as undo.",
            "inputSchema": { "type": "object", "properties": {
                "path": { "type": "string" }, "vars": { "type": "object" }, "continue_on_error": { "type": "boolean" },
                "label": { "type": "string", "description": "what the script does, for the undo step, such as \"Dress the kitchen\"" },
                "steps": { "type": "array", "items": { "type": "object", "description": "a tool call {tool, args, save}, or a comment {note} with no tool, which is skipped", "properties": {
                    "tool": { "type": "string" }, "args": { "type": "object" }, "save": { "type": "string" },
                    "note": { "type": "string", "description": "comment text, only on entries without tool" }
                } } }
            } }
        }),
        json!({
            "name": "get_game_config",
            "description": "Entity definitions and texture settings of the loaded game config. Pass classname for one definition.",
            "inputSchema": { "type": "object", "properties": { "classname": { "type": "string" } } }
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;
    impl ToolExecutor for Echo {
        fn call(&self, name: &str, args: Value) -> ToolResult {
            ToolResult::Json(json!({ "tool": name, "args": args }))
        }
    }

    #[test]
    fn initialize_and_list() {
        let init = handle(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}), &Echo).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert!(handle(json!({"jsonrpc":"2.0","method":"notifications/initialized"}), &Echo).is_none());
        let list = handle(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}), &Echo).unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert!(tools.len() >= 15);
        for t in tools {
            assert!(t["name"].is_string() && t["inputSchema"]["type"] == "object");
        }
    }

    #[test]
    fn refusals_answer_every_request_and_no_notification() {
        let init = refuse(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}), "off").unwrap();
        assert_eq!((&init["id"], &init["error"]["message"], init.get("result")), (&json!(1), &json!("off"), None));
        assert!(refuse(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}), "off").is_none());
        assert!(refuse(&json!({"jsonrpc":"2.0","id":2,"result":{}}), "off").is_none(), "a response from the client");
        let batch = refuse(&json!([{"jsonrpc":"2.0","id":3,"method":"tools/list"}, {"jsonrpc":"2.0","method":"notifications/x"}]), "off").unwrap();
        assert_eq!(batch.as_array().map(Vec::len), Some(1));
        assert!(refuse(&json!([{"jsonrpc":"2.0","method":"notifications/x"}]), "off").is_none());
    }

    #[test]
    fn unknown_arguments_are_named_in_the_reply() {
        let call =
            |args: Value| handle(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"create_brush","arguments":args}}), &Echo).unwrap();
        let r = call(json!({"shape": "arch", "min": [0, 0, 0], "max": [64, 64, 64], "segments": 1}));
        assert_eq!(r["result"]["structuredContent"]["unknown_arguments"], json!(["segments"]));
        let r = call(json!({"shape": "arch", "min": [0, 0, 0], "max": [64, 64, 64], "sides": 1}));
        assert!(r["result"]["structuredContent"].get("unknown_arguments").is_none());
        let error = with_unknown_args(ToolResult::Error("no".into()), "create_brush", &["segments".into()]);
        assert!(matches!(error, ToolResult::Error(e) if e == "no
create_brush does not take segments, so it ignored them"));
        assert!(unknown_args("get_state", &json!({"x": 1})) == ["x"] && unknown_args("not_a_tool", &json!({"x": 1})).is_empty());
    }

    #[test]
    fn the_example_scripts_pass_only_known_arguments() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/mcp");
        let mut unknown = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let doc: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            for step in super::super::script::parse(&doc).unwrap() {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                unknown.extend(unknown_args(&step.tool, &step.args).into_iter().map(|a| format!("{name} {} {a}", step.tool)));
            }
        }

        assert!(unknown.is_empty(), "{unknown:#?}");
    }

    #[test]
    fn call_routes_to_executor() {
        let r = handle(json!({"jsonrpc":"2.0","id":"a","method":"tools/call","params":{"name":"get_state","arguments":{"x":1}}}), &Echo).unwrap();
        assert_eq!(r["id"], "a");
        assert_eq!(r["result"]["structuredContent"]["tool"], "get_state");
        let bad = handle(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"nope"}}), &Echo).unwrap();
        assert_eq!(bad["error"]["code"], -32602);
        let missing = handle(json!({"jsonrpc":"2.0","id":4,"method":"bogus"}), &Echo).unwrap();
        assert_eq!(missing["error"]["code"], -32601);
    }

    fn check_schema(path: &str, v: &Value) {
        let Some(o) = v.as_object() else { return };
        assert!(!o.is_empty(), "{path} has an empty schema");
        let is_array = o.get("type").is_some_and(|t| t == "array" || t.as_array().is_some_and(|a| a.iter().any(|x| x == "array")));
        assert!(!is_array || o.contains_key("items"), "{path} is an array without items");
        if let Some(props) = o.get("properties").and_then(|p| p.as_object()) {
            for (k, p) in props {
                check_schema(&format!("{path}.{k}"), p);
            }
        }

        if let Some(items) = o.get("items") {
            check_schema(&format!("{path}[]"), items);
        }
    }

    #[test]
    fn schemas_are_complete_and_lists_match_the_editor() {
        let tools = tool_definitions();
        for t in &tools {
            check_schema(t["name"].as_str().unwrap(), &t["inputSchema"]);
        }

        let text = |name: &str| tools.iter().find(|t| t["name"] == name).unwrap()["description"].as_str().unwrap().to_string();
        for op in crate::mcp::tools::mesh_op_names() {
            assert!(text("run_action").contains(&op), "{op}");
        }

        for preset in td_doc::scatter::PRESETS {
            assert!(text("scatter").contains(preset), "{preset}");
        }

        let terrain3d = tools.iter().find(|t| t["name"] == "terrain3d").unwrap();
        for op in crate::mcp::terrain3d_tool::OPS {
            assert!(text("terrain3d").contains(&format!("{op} {{")), "the terrain3d description explains {op}");
            assert!(terrain3d["inputSchema"]["properties"]["op"]["enum"].as_array().unwrap().iter().any(|e| e == op), "{op}");
        }
    }

    #[test]
    fn image_results_are_base64() {
        let v = tool_result_json(ToolResult::Image { png: vec![1, 2, 3], note: "n".into() });
        assert_eq!(v["content"][0]["data"], "AQID");
        assert_eq!(v["content"][0]["mimeType"], "image/png");
    }
}
