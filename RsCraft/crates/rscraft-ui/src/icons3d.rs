//! Isometric block icons baked from the cached 1.8.9 block models.
//!
//! A block model supplies its cuboids, face textures and `display.gui`
//! rotation/scale. We project the cuboids with that transform, shade the three
//! visible faces (top brightest) and rasterise them once into a 32x32 texture.
//! Nothing here touches a GPU or the renderer crate.

use crate::texture::TextureSet;
use rscraft_assets::Image;
use rscraft_items::icons::{FaceTint, IconLayer, Tint};
use serde_json::Value;
use std::collections::HashMap;

const ICON: u32 = 32;
const TARGET: f32 = 24.0;

#[derive(Clone, Debug)]
struct Face {
    corners: [[f32; 3]; 4],
    uv: [f32; 4],
    texture: String,
    tint: Option<[u8; 3]>,
    shade: f32,
}

#[derive(Clone, Debug, Default)]
struct Raw {
    elements: Vec<Value>,
    textures: HashMap<String, String>,
    gui_rotation: [f32; 3],
    gui_scale: [f32; 3],
}

/// Bake `model` (a name under `models/block/`) into an icon.
#[cfg(test)]
pub(crate) fn bake_block_icon(set: &TextureSet, model: &str) -> Option<Image> {
    bake_model_at(set, &format!("models/block/{model}.json"))
}

/// A BlockModel icon referenced by its `minecraft:item/...` or
/// `minecraft:block/...` name.
pub(crate) fn bake_model_icon(set: &TextureSet, model: &str) -> Option<Image> {
    let path = model.strip_prefix("minecraft:").unwrap_or(model);
    let path = if path.starts_with("models/") {
        format!("{path}.json")
    } else {
        format!("models/{path}.json")
    };
    bake_model_at(set, &path)
}

fn bake_model_at(set: &TextureSet, path: &str) -> Option<Image> {
    let mut textures = HashMap::new();
    let raw = load_model(set, path, &mut textures, 0)?;
    let mut faces = Vec::new();
    for element in &raw.elements {
        let from = vector(element.get("from")?, 0.0)?;
        let to = vector(element.get("to")?, 0.0)?;
        let Some(face_map) = element.get("faces").and_then(Value::as_object) else {
            continue;
        };
        for (direction, face) in face_map {
            let Some(texture) = face.get("texture").and_then(Value::as_str) else {
                continue;
            };
            let Some(path) = resolve_texture(&raw.textures, texture) else {
                continue;
            };
            let uv = face
                .get("uv")
                .and_then(Value::as_array)
                .filter(|uv| uv.len() == 4)
                .map(|uv| {
                    [
                        uv[0].as_f64().unwrap_or(0.0) as f32 / 16.0,
                        uv[1].as_f64().unwrap_or(0.0) as f32 / 16.0,
                        uv[2].as_f64().unwrap_or(16.0) as f32 / 16.0,
                        uv[3].as_f64().unwrap_or(16.0) as f32 / 16.0,
                    ]
                })
                .unwrap_or([0.0, 0.0, 1.0, 1.0]);
            let tint = if face.get("tintindex").is_some() {
                Some([0x91, 0xBD, 0x59])
            } else {
                None
            };
            let Some(corners) = face_corners(direction, from, to) else {
                continue;
            };
            let shade = match direction.as_str() {
                "up" => 1.0,
                "down" => 0.5,
                "east" | "west" => 0.62,
                _ => 0.8,
            };
            faces.push(Face {
                corners,
                uv,
                texture: path,
                tint,
                shade,
            });
        }
    }
    if faces.is_empty() {
        return None;
    }

    // Display rotations are authored for a camera looking down -z; our
    // orthographic projection looks along +z, so the pitch is negated.
    let rotation = [
        -raw.gui_rotation[0],
        raw.gui_rotation[1],
        raw.gui_rotation[2],
    ];
    let scale = raw.gui_scale[0].abs().max(0.01);
    render_faces(set, faces, rotation, scale)
}

/// Render one full cube from the three textures in an `IconSpec::BlockCube`.
pub(crate) fn bake_cube_icon(
    set: &TextureSet,
    top: &str,
    side: &str,
    front: &str,
    tints: FaceTint,
) -> Option<Image> {
    let mut faces = Vec::new();
    for (direction, texture, tint) in [
        ("up", top, tints.top),
        ("down", top, tints.top),
        ("north", front, tints.front),
        ("south", front, tints.front),
        ("east", side, tints.side),
        ("west", side, tints.side),
    ] {
        let corners = face_corners(direction, [0.0; 3], [16.0; 3])?;
        let shade = match direction {
            "up" => 1.0,
            "down" => 0.5,
            "east" | "west" => 0.62,
            _ => 0.8,
        };
        faces.push(Face {
            corners,
            uv: [0.0, 0.0, 1.0, 1.0],
            texture: texture.to_owned(),
            tint: Some(tint_rgb(tint)),
            shade,
        });
    }
    render_faces(set, faces, [-30.0, 225.0, 0.0], 0.625)
}

/// Compose the `Flat` layers of an icon, then optionally add the glint.
pub(crate) fn bake_flat_icon(set: &TextureSet, layers: &[IconLayer], glint: bool) -> Option<Image> {
    let mut pixels = vec![0u8; (ICON * ICON * 4) as usize];
    let mut drew = false;
    for layer in layers {
        let Some(texture) = load_texture(set, layer.texture) else {
            continue;
        };
        drew = true;
        let tint = tint_rgb(layer.tint);
        for y in 0..ICON {
            for x in 0..ICON {
                let tx = (x * texture.width / ICON).min(texture.width - 1);
                let ty = (y * texture.height / ICON).min(texture.height - 1);
                let source = ((ty * texture.width + tx) * 4) as usize;
                let alpha = texture.rgba[source + 3] as f32 / 255.0;
                if alpha <= 0.0 {
                    continue;
                }
                let out = ((y * ICON + x) * 4) as usize;
                for channel in 0..3 {
                    let color =
                        texture.rgba[source + channel] as f32 * tint[channel] as f32 / 255.0;
                    pixels[out + channel] = (pixels[out + channel] as f32 * (1.0 - alpha)
                        + color * alpha)
                        .min(255.0) as u8;
                }
                pixels[out + 3] = (pixels[out + 3] as f32 * (1.0 - alpha) + 255.0 * alpha) as u8;
            }
        }
    }
    if !drew {
        return None;
    }
    if glint {
        apply_glint(set, &mut pixels);
    }
    Some(Image {
        width: ICON,
        height: ICON,
        rgba: pixels,
    })
}

pub(crate) fn bake_flat_region(
    set: &TextureSet,
    texture: &str,
    region: [u32; 4],
    tint: Tint,
) -> Option<Image> {
    let image = load_texture(set, texture)?;
    let [rx, ry, rw, rh] = region;
    if rw == 0 || rh == 0 || rx + rw > image.width || ry + rh > image.height {
        return None;
    }
    let tint = tint_rgb(tint);
    let mut pixels = vec![0u8; (ICON * ICON * 4) as usize];
    for y in 0..ICON {
        for x in 0..ICON {
            let sx = rx + x * rw / ICON;
            let sy = ry + y * rh / ICON;
            let source = ((sy * image.width + sx) * 4) as usize;
            let alpha = image.rgba[source + 3] as f32 / 255.0;
            if alpha <= 0.0 {
                continue;
            }
            let out = ((y * ICON + x) * 4) as usize;
            for channel in 0..3 {
                pixels[out + channel] =
                    (image.rgba[source + channel] as f32 * tint[channel] as f32 / 255.0) as u8;
            }
            pixels[out + 3] = (255.0 * alpha) as u8;
        }
    }
    Some(Image {
        width: ICON,
        height: ICON,
        rgba: pixels,
    })
}

/// Real textures for `builtin/entity` item models that have no cuboids.
pub(crate) fn entity_fallback(model: &str) -> Option<(&'static str, [u32; 4])> {
    if model.ends_with("banner") {
        return Some(("items/banner_base", [0, 0, 16, 16]));
    }
    let skin = if model.ends_with("skull_skeleton") {
        "entity/skeleton/skeleton"
    } else if model.ends_with("skull_wither") {
        "entity/wither/wither"
    } else if model.ends_with("skull_zombie") {
        "entity/zombie/zombie"
    } else if model.ends_with("skull_char") {
        "entity/steve"
    } else if model.ends_with("skull_creeper") {
        "entity/creeper/creeper"
    } else {
        return None;
    };
    // The 8x8 face at (8,8) in every 1.8 entity skin.
    Some((skin, [8, 8, 8, 8]))
}

fn tint_rgb(tint: Tint) -> [u8; 3] {
    match tint {
        Tint::None => [255, 255, 255],
        Tint::Grass => [0x91, 0xBD, 0x59],
        Tint::Foliage => [0x79, 0xC0, 0x5A],
        Tint::Leather(color) => rgb(color).map(|c| c.max(24)),
        Tint::SpawnEgg(color) | Tint::Potion(color) | Tint::Fixed(color) => rgb(color),
    }
}

fn rgb(color: u32) -> [u8; 3] {
    [
        ((color >> 16) & 0xFF) as u8,
        ((color >> 8) & 0xFF) as u8,
        (color & 0xFF) as u8,
    ]
}

fn render_faces(
    set: &TextureSet,
    faces: Vec<Face>,
    rotation: [f32; 3],
    scale: f32,
) -> Option<Image> {
    if faces.is_empty() {
        return None;
    }
    let projected: Vec<[[f32; 3]; 4]> = faces
        .iter()
        .map(|face| face.corners.map(|p| rotate(p, rotation)))
        .collect();

    // Fit a unit cube, not the model, so a slab stays half-height.
    let cube = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
        [1.0, 1.0, 1.0],
        [0.0, 1.0, 1.0],
    ];
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for point in cube {
        let p = rotate(point, rotation);
        min_x = min_x.min(p[0]);
        max_x = max_x.max(p[0]);
        min_y = min_y.min(p[1]);
        max_y = max_y.max(p[1]);
    }
    let extent = (max_x - min_x).max(max_y - min_y).max(0.01);
    let fit = TARGET * (scale / 0.625) / extent;
    let center = ((min_x + max_x) * 0.5, (min_y + max_y) * 0.5);

    let mut pixels = vec![0u8; (ICON * ICON * 4) as usize];
    let mut image_cache: HashMap<String, Option<Image>> = HashMap::new();
    let mut order: Vec<usize> = (0..faces.len()).collect();
    order.sort_by(|a, b| {
        let za = projected[*a].iter().map(|p| p[2]).sum::<f32>();
        let zb = projected[*b].iter().map(|p| p[2]).sum::<f32>();
        za.partial_cmp(&zb).unwrap_or(std::cmp::Ordering::Equal)
    });
    for index in order {
        let face = &faces[index];
        let texture = image_cache
            .entry(face.texture.clone())
            .or_insert_with(|| load_texture(set, &face.texture));
        let Some(texture) = texture else {
            continue;
        };
        let screen: [(f32, f32); 4] = projected[index].map(|p| {
            (
                (p[0] - center.0) * fit + ICON as f32 * 0.5,
                -(p[1] - center.1) * fit + ICON as f32 * 0.5,
            )
        });
        draw_face(&mut pixels, screen, face, texture, face.shade);
    }
    Some(Image {
        width: ICON,
        height: ICON,
        rgba: pixels,
    })
}

pub(crate) fn add_glint(set: &TextureSet, image: &mut Image) {
    apply_glint(set, &mut image.rgba);
}

fn apply_glint(set: &TextureSet, pixels: &mut [u8]) {
    let Some(glint) = load_texture(set, "misc/enchanted_item_glint") else {
        return;
    };
    let purple = [0x80u8, 0x40, 0xCC];
    for y in 0..ICON {
        for x in 0..ICON {
            let out = ((y * ICON + x) * 4) as usize;
            if pixels[out + 3] == 0 {
                continue;
            }
            let gx = (x + 7) % glint.width;
            let gy = (y + 11) % glint.height;
            let src = ((gy * glint.width + gx) * 4) as usize;
            let shine = glint.rgba[src] as f32 / 255.0 * glint.rgba[src + 3] as f32 / 255.0;
            if shine <= 0.0 {
                continue;
            }
            for channel in 0..3 {
                pixels[out + channel] = (pixels[out + channel] as f32
                    + purple[channel] as f32 * shine * 0.55)
                    .min(255.0) as u8;
            }
        }
    }
}

fn vector(value: &Value, pad: f32) -> Option<[f32; 3]> {
    let array = value.as_array()?;
    if array.len() < 3 {
        return None;
    }
    let mut out = [pad; 3];
    for (index, item) in array.iter().take(3).enumerate() {
        out[index] = item.as_f64()? as f32;
    }
    Some(out)
}

fn load_model(
    set: &TextureSet,
    path: &str,
    inherited: &mut HashMap<String, String>,
    depth: usize,
) -> Option<Raw> {
    if depth > 8 {
        return None;
    }
    let bytes = set.read_jar_bytes(&format!("assets/minecraft/{path}"))?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let mut textures = inherited.clone();
    let mut own = HashMap::new();
    if let Some(map) = value.get("textures").and_then(Value::as_object) {
        for (key, value) in map {
            if let Some(text) = value.as_str() {
                textures.insert(key.clone(), text.to_owned());
                own.insert(key.clone(), text.to_owned());
            }
        }
    }
    let mut raw = if let Some(parent) = value.get("parent").and_then(Value::as_str) {
        let parent_path = if parent.starts_with("models/") {
            format!("{parent}.json")
        } else {
            format!("models/{parent}.json")
        };
        load_model(set, &parent_path, &mut textures, depth + 1).unwrap_or_default()
    } else {
        Raw::default()
    };
    if raw.textures.is_empty() {
        raw.textures = textures;
    }
    raw.textures.extend(own);
    if let Some(elements) = value.get("elements").and_then(Value::as_array) {
        raw.elements = elements.clone();
    }
    if let Some(gui) = value.get("display").and_then(|display| display.get("gui")) {
        if let Some(rotation) = gui.get("rotation").and_then(|r| vector(r, 0.0)) {
            raw.gui_rotation = rotation;
        }
        if let Some(scale) = gui.get("scale").and_then(|s| vector(s, 0.625)) {
            raw.gui_scale = scale;
        }
    } else {
        raw.gui_rotation = [30.0, 225.0, 0.0];
        raw.gui_scale = [0.625; 3];
    }
    Some(raw)
}

fn resolve_texture(textures: &HashMap<String, String>, value: &str) -> Option<String> {
    let mut value = value.to_owned();
    for _ in 0..4 {
        if let Some(alias) = value.strip_prefix('#') {
            value = textures.get(alias)?.clone();
        } else {
            return Some(value);
        }
    }
    None
}

fn load_texture(set: &TextureSet, path: &str) -> Option<Image> {
    let file = if path.ends_with(".png") {
        path.to_owned()
    } else {
        format!("{path}.png")
    };
    let bytes = set.read_jar_bytes(&format!("assets/minecraft/textures/{file}"))?;
    Some(rscraft_assets::decode_png(&bytes).ok()?.first_frame())
}

fn face_corners(direction: &str, from: [f32; 3], to: [f32; 3]) -> Option<[[f32; 3]; 4]> {
    let [x0, y0, z0] = from.map(|v| v / 16.0);
    let [x1, y1, z1] = to.map(|v| v / 16.0);
    Some(match direction {
        "down" => [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]],
        "up" => [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
        "north" => [[x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z0]],
        "south" => [[x0, y0, z1], [x0, y1, z1], [x1, y1, z1], [x1, y0, z1]],
        "west" => [[x0, y0, z0], [x0, y1, z0], [x0, y1, z1], [x0, y0, z1]],
        "east" => [[x1, y0, z1], [x1, y1, z1], [x1, y1, z0], [x1, y0, z0]],
        _ => return None,
    })
}

fn rotate(p: [f32; 3], degrees: [f32; 3]) -> [f32; 3] {
    let p = rotate_axis(p, degrees[0], 0);
    let p = rotate_axis(p, degrees[1], 1);
    rotate_axis(p, degrees[2], 2)
}

fn rotate_axis(p: [f32; 3], degrees: f32, axis: usize) -> [f32; 3] {
    let radians = degrees.to_radians();
    let (sin, cos) = radians.sin_cos();
    match axis {
        0 => [p[0], p[1] * cos - p[2] * sin, p[1] * sin + p[2] * cos],
        1 => [p[0] * cos + p[2] * sin, p[1], -p[0] * sin + p[2] * cos],
        _ => [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos, p[2]],
    }
}

fn draw_face(pixels: &mut [u8], screen: [(f32, f32); 4], face: &Face, texture: &Image, shade: f32) {
    // Two triangles. Barycentric UV interpolation is enough at 32 px.
    for triangle in [[0usize, 1, 2], [0, 2, 3]] {
        let p0 = screen[triangle[0]];
        let p1 = screen[triangle[1]];
        let p2 = screen[triangle[2]];
        let area = (p1.0 - p0.0) * (p2.1 - p0.1) - (p1.1 - p0.1) * (p2.0 - p0.0);
        if area.abs() < 1e-6 {
            continue;
        }
        let min_x = p0.0.min(p1.0).min(p2.0).floor().max(0.0) as u32;
        let max_x = p0.0.max(p1.0).max(p2.0).ceil().min(ICON as f32) as u32;
        let min_y = p0.1.min(p1.1).min(p2.1).floor().max(0.0) as u32;
        let max_y = p0.1.max(p1.1).max(p2.1).ceil().min(ICON as f32) as u32;
        let uv = [
            [face.uv[0], face.uv[1]],
            [face.uv[0], face.uv[3]],
            [face.uv[2], face.uv[3]],
            [face.uv[2], face.uv[1]],
        ];
        for y in min_y..max_y {
            for x in min_x..max_x {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let w0 = ((p1.0 - px) * (p2.1 - py) - (p1.1 - py) * (p2.0 - px)) / area;
                let w1 = ((p2.0 - px) * (p0.1 - py) - (p2.1 - py) * (p0.0 - px)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -0.001 || w1 < -0.001 || w2 < -0.001 {
                    continue;
                }
                let u = w0 * uv[triangle[0]][0] + w1 * uv[triangle[1]][0] + w2 * uv[triangle[2]][0];
                let v = w0 * uv[triangle[0]][1] + w1 * uv[triangle[1]][1] + w2 * uv[triangle[2]][1];
                let tx = (u.fract() * texture.width as f32) as u32 % texture.width;
                let ty = (v.fract() * texture.height as f32) as u32 % texture.height;
                let source = ((ty * texture.width + tx) * 4) as usize;
                if source + 3 >= texture.rgba.len() {
                    continue;
                }
                let alpha = texture.rgba[source + 3] as f32 / 255.0;
                if alpha <= 0.0 {
                    continue;
                }
                let tint = face.tint.unwrap_or([255, 255, 255]);
                let color = [
                    (texture.rgba[source] as f32 / 255.0 * tint[0] as f32 / 255.0 * shade * 255.0)
                        .min(255.0) as u8,
                    (texture.rgba[source + 1] as f32 / 255.0 * tint[1] as f32 / 255.0
                        * shade
                        * 255.0)
                        .min(255.0) as u8,
                    (texture.rgba[source + 2] as f32 / 255.0 * tint[2] as f32 / 255.0
                        * shade
                        * 255.0)
                        .min(255.0) as u8,
                ];
                let out = ((y * ICON + x) * 4) as usize;
                for channel in 0..3 {
                    pixels[out + channel] = (pixels[out + channel] as f32 * (1.0 - alpha)
                        + color[channel] as f32 * alpha)
                        as u8;
                }
                pixels[out + 3] = (pixels[out + 3] as f32 * (1.0 - alpha) + 255.0 * alpha) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_creative_entry_bakes_an_icon() {
        let Some(path) = TextureSet::cached_jar_path() else {
            return;
        };
        let set = TextureSet::from_jar(&path).expect("jar");
        let mut cubes = 0;
        let mut flats = 0;
        let mut models = 0;
        for index in 0..crate::content::TABS.len() {
            for entry in crate::content::tab_items(index) {
                let icon = entry.icon().expect("icon row");
                match icon.spec {
                    rscraft_items::icons::IconSpec::BlockCube {
                        top,
                        side,
                        front,
                        tints,
                    } => {
                        let image = bake_cube_icon(&set, top, side, front, tints)
                            .unwrap_or_else(|| panic!("{entry:?} cube did not bake"));
                        assert!(image.rgba.chunks(4).any(|px| px[3] > 0));
                        cubes += 1;
                    }
                    rscraft_items::icons::IconSpec::Flat { layers } => {
                        let image = bake_flat_icon(&set, layers, false)
                            .unwrap_or_else(|| panic!("{entry:?} flat did not bake"));
                        assert!(image.rgba.chunks(4).any(|px| px[3] > 0));
                        flats += 1;
                    }
                    rscraft_items::icons::IconSpec::BlockModel { model, tint, .. } => {
                        // Chest is a builtin/entity model; the UI supplies its
                        // entity texture fallback.
                        if !model.ends_with("chest") {
                            let image = bake_model_icon(&set, model).or_else(|| {
                                let (texture, region) = entity_fallback(model)?;
                                bake_flat_region(&set, texture, region, tint)
                            });
                            let image = image.unwrap_or_else(|| panic!("{entry:?} {model}"));
                            assert!(image.rgba.chunks(4).any(|px| px[3] > 0));
                        }
                        models += 1;
                    }
                }
            }
        }
        assert!(cubes > 20 && flats > 20 && models > 2);
    }

    #[test]
    fn slab_and_stairs_are_shorter_than_a_full_cube() {
        let Some(path) = TextureSet::cached_jar_path() else {
            return;
        };
        let set = TextureSet::from_jar(&path).expect("jar");
        let cube = bake_block_icon(&set, "stone").expect("stone");
        let slab = bake_block_icon(&set, "half_slab_stone").expect("slab");
        let height = |image: &Image| {
            image
                .rgba
                .chunks(4)
                .enumerate()
                .filter(|(_, px)| px[3] > 0)
                .map(|(i, _)| i as u32 / ICON)
                .max()
                .unwrap_or(0)
                - image
                    .rgba
                    .chunks(4)
                    .enumerate()
                    .filter(|(_, px)| px[3] > 0)
                    .map(|(i, _)| i as u32 / ICON)
                    .min()
                    .unwrap_or(0)
        };
        assert!(height(&slab) < height(&cube));
    }

    #[test]
    fn glint_changes_the_icon() {
        let Some(path) = TextureSet::cached_jar_path() else {
            return;
        };
        let set = TextureSet::from_jar(&path).expect("jar");
        let layers = &[rscraft_items::icons::IconLayer {
            texture: "items/diamond_sword",
            tint: rscraft_items::icons::Tint::None,
        }];
        let plain = bake_flat_icon(&set, layers, false).expect("plain");
        let shiny = bake_flat_icon(&set, layers, true).expect("glint");
        assert_ne!(plain.rgba, shiny.rgba);
    }
}
