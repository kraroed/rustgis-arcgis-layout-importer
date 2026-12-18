use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use serde_json::{json, Value};
use std::{collections::HashMap, fs, io::Read, path::Path};

const MM_PER_INCH: f64 = 25.4;
// Bound direct PAGX JSON inspection and embedded image decoding.
const PROJECT_INSPECTION_LIMIT: usize = 64 * 1024 * 1024;

fn obj<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&Value::Null)
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| n.is_finite())
}
fn string(v: &Value) -> Option<&str> {
    v.as_str()
}
fn cim_color(v: &Value) -> [u8; 4] {
    let values = obj(v, "values").as_array();
    let Some(values) = values else { return [0, 0, 0, 0] };
    let channel = |i: usize, alpha: bool| -> u8 {
        let n = values.get(i).and_then(number).unwrap_or(0.0);
        let n = if alpha { n * 2.55 } else { n };
        n.round().clamp(0.0, 255.0) as u8
    };
    [channel(0, false), channel(1, false), channel(2, false), channel(3, true)]
}
fn symbol_layers<'a>(symbol: &'a Value) -> &'a [Value] {
    let inner = obj(symbol, "symbol");
    obj(inner, "symbolLayers").as_array()
        .or_else(|| obj(obj(inner, "symbol"), "symbolLayers").as_array())
        .map(Vec::as_slice).unwrap_or(&[])
}
fn fill_color(symbol: &Value, fallback: [u8; 4]) -> [u8; 4] {
    symbol_layers(symbol).iter().find(|l| string(obj(l, "type")) == Some("CIMSolidFill"))
        .map(|l| cim_color(obj(l, "color"))).unwrap_or(fallback)
}
fn stroke(symbol: &Value) -> ([u8; 4], f64) {
    for layer in symbol_layers(symbol) {
        if string(obj(layer, "type")) == Some("CIMSolidStroke") {
            return (cim_color(obj(layer, "color")), number(obj(layer, "width")).unwrap_or(0.0));
        }
    }
    ([0, 0, 0, 0], 0.0)
}
fn rectangular_ring_bounds(v: &Value) -> Option<(f64, f64, f64, f64)> {
    // A native RustGIS Rectangle is only a faithful replacement for one simple,
    // axis-aligned four-corner ring. Do not silently turn arbitrary polygons or
    // polygons with holes into bounding boxes.
    let rings = obj(v, "rings").as_array()?;
    if rings.len() != 1 {
        return None;
    }
    let points = rings.first()?.as_array()?;
    let mut corners: Vec<(f64, f64)> = Vec::new();
    for point in points {
        let pair = point.as_array()?;
        let (x, y) = (pair.first().and_then(number)?, pair.get(1).and_then(number)?);
        if !corners.iter().any(|(px, py)| (px - x).abs() < 1e-9 && (py - y).abs() < 1e-9) {
            corners.push((x, y));
        }
    }
    if corners.len() != 4 {
        return None;
    }
    let min_x = corners.iter().map(|p| p.0).reduce(f64::min)?;
    let max_x = corners.iter().map(|p| p.0).reduce(f64::max)?;
    let min_y = corners.iter().map(|p| p.1).reduce(f64::min)?;
    let max_y = corners.iter().map(|p| p.1).reduce(f64::max)?;
    if max_x <= min_x || max_y <= min_y {
        return None;
    }
    let has = |x: f64, y: f64| corners.iter().any(|(px, py)| (px - x).abs() < 1e-9 && (py - y).abs() < 1e-9);
    (has(min_x, min_y) && has(min_x, max_y) && has(max_x, min_y) && has(max_x, max_y))
        .then_some((min_x, min_y, max_x, max_y))
}

fn embedded_picture(graphic: &Value) -> Option<String> {
    let raw = string(obj(graphic, "pictureURL"))?.trim();
    let encoded = if let Some((header, data)) = raw.split_once(',') {
        if !header.to_ascii_lowercase().starts_with("data:image/png;base64")
            && !header.to_ascii_lowercase().starts_with("data:image/jpeg;base64")
            && !header.to_ascii_lowercase().starts_with("data:image/jpg;base64")
        {
            return None;
        }
        data
    } else {
        raw
    };
    let compact: String = encoded.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD.decode(&compact).ok()?;
    let is_png = bytes.starts_with(b"\x89PNG\r\n\x1a\n");
    let is_jpeg = bytes.starts_with(&[0xff, 0xd8, 0xff]);
    (is_png || is_jpeg).then_some(compact)
}

fn rings_bounds(v: &Value) -> Option<(f64, f64, f64, f64)> {
    let rings = obj(v, "rings").as_array()?;
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for ring in rings {
        if let Some(points) = ring.as_array() {
            for point in points {
                if let Some(pair) = point.as_array() {
                    if let (Some(x), Some(y)) = (pair.first().and_then(number), pair.get(1).and_then(number)) {
                        xs.push(x); ys.push(y);
                    }
                }
            }
        }
    }
    let min_x = xs.iter().copied().reduce(f64::min)?;
    let max_x = xs.iter().copied().reduce(f64::max)?;
    let min_y = ys.iter().copied().reduce(f64::min)?;
    let max_y = ys.iter().copied().reduce(f64::max)?;
    (max_x > min_x && max_y > min_y).then_some((min_x, min_y, max_x, max_y))
}
fn page_box(bounds: (f64, f64, f64, f64), page_height: f64, factor: f64) -> (f64, f64, f64, f64) {
    let (left, bottom, right, top) = bounds;
    (left * factor, (page_height - top) * factor, (right - left) * factor, (top - bottom) * factor)
}
fn element(id: u32, name: &str, visible: bool, bbox: (f64, f64, f64, f64), kind: Value) -> Value {
    json!({
        "id": id, "name": name, "x": bbox.0, "y": bbox.1, "w": bbox.2, "h": bbox.3,
        "visible": visible, "kind": kind
    })
}
fn mercator_to_lonlat(x: f64, y: f64) -> (f64, f64) {
    let radius = 6_378_137.0;
    ((x / radius).to_degrees(), (2.0 * (y / radius).exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees())
}
fn camera_center(frame: &Value, maps: &HashMap<String, Value>, warnings: &mut Vec<String>) -> (String, f64, f64, f64) {
    let uri = string(obj(frame, "uRI")).unwrap_or("");
    let map = maps.get(uri);
    let map_name = map.and_then(|m| string(obj(m, "name"))).unwrap_or("Imported map").to_string();
    let camera = obj(obj(frame, "view"), "camera");
    let x = number(obj(camera, "x")).unwrap_or(0.0);
    let y = number(obj(camera, "y")).unwrap_or(0.0);
    let sr = map.map(|m| obj(m, "spatialReference")).unwrap_or(&Value::Null);
    let wkid = obj(sr, "latestWkid").as_i64().or_else(|| obj(sr, "wkid").as_i64()).unwrap_or(0);
    let (lon, lat) = match wkid {
        3857 | 102100 => mercator_to_lonlat(x, y),
        4326 | 4269 => (x, y),
        _ => {
            warnings.push(format!("Map frame '{}': spatial reference WKID {} is not yet transformed; its centre was set to 0, 0.", string(obj(frame, "name")).unwrap_or("Map Frame"), wkid));
            (0.0, 0.0)
        }
    };
    let scale = number(obj(camera, "scale")).unwrap_or(100_000.0).clamp(0.5, 1.0e10);
    (map_name, lon.clamp(-540.0, 540.0), lat.clamp(-90.0, 90.0), scale)
}
fn text_style(graphic: &Value) -> (f64, [u8; 4], String, bool, bool, String) {
    let symbol = obj(obj(graphic, "symbol"), "symbol");
    let size = number(obj(symbol, "height")).unwrap_or(10.0).clamp(1.0, 500.0);
    let color = fill_color(obj(graphic, "symbol"), [0, 0, 0, 255]);
    let font = string(obj(symbol, "fontFamilyName")).unwrap_or("").to_string();
    let style = string(obj(symbol, "fontStyleName")).unwrap_or("").to_ascii_lowercase();
    let bold = style.contains("bold") || style.contains("demi") || style.contains("heavy");
    let italic = style.contains("italic") || style.contains("oblique");
    let align = string(obj(symbol, "horizontalAlignment")).unwrap_or("Left").to_string();
    (size, color, font, bold, italic, align)
}
fn text_bbox(graphic: &Value, page_width: f64, page_height: f64, factor: f64, size_pt: f64) -> Option<(f64, f64, f64, f64)> {
    let shape = obj(graphic, "shape");
    if let Some(b) = rings_bounds(shape) { return Some(page_box(b, page_height, factor)); }
    let x = number(obj(shape, "x"))?;
    let y = number(obj(shape, "y"))?;
    // ArcGIS point text is anchored at its insertion point. Give it a page-width text box
    // and a font-relative height so it remains editable rather than rasterizing it.
    let h = (size_pt / 72.0).max(0.22);
    Some((x * factor, (page_height - y - h / 2.0) * factor, (page_width - x - 0.15).max(0.2) * factor, h * factor))
}

pub fn convert_pagx(source: &Path, output: &Path) -> Result<Value> {
    // PAGX is JSON and may contain embedded base64 images. Bound the source read
    // before allocating/decoding it so a malformed or unexpectedly large file
    // cannot consume unbounded memory in the plugin helper.
    let file = fs::File::open(source).with_context(|| format!("opening {}", source.display()))?;
    let size = file.metadata().with_context(|| format!("reading metadata for {}", source.display()))?.len();
    if size > PROJECT_INSPECTION_LIMIT as u64 {
        bail!("PAGX file exceeds the 64 MiB inspection limit; no output was written");
    }
    let mut bytes = Vec::new();
    file.take(PROJECT_INSPECTION_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("reading {}", source.display()))?;
    if bytes.len() > PROJECT_INSPECTION_LIMIT {
        bail!("PAGX file exceeds the 64 MiB inspection limit; no output was written");
    }
    let document: Value = serde_json::from_slice(&bytes)
        .with_context(|| "the .pagx file is not a readable ArcGIS Pro CIM JSON document")?;
    if string(obj(&document, "type")) != Some("CIMLayoutDocument") {
        bail!("the selected .pagx is not a CIMLayoutDocument");
    }
    let layout = obj(&document, "layoutDefinition");
    let page = obj(layout, "page");
    let page_width = number(obj(page, "width")).ok_or_else(|| anyhow!("PAGX page width is missing"))?;
    let page_height = number(obj(page, "height")).ok_or_else(|| anyhow!("PAGX page height is missing"))?;
    let wkid = obj(obj(page, "units"), "uwkid").as_i64().unwrap_or(109008);
    let factor = match wkid {
        109008 => MM_PER_INCH,
        109007 => 1.0,
        109006 => 10.0,
        109005 => MM_PER_INCH / 72.0,
        9001 => 1000.0,
        _ => bail!("PAGX page units WKID {wkid} are not yet supported; no output was written"),
    };
    let page_w_mm = page_width * factor;
    let page_h_mm = page_height * factor;
    let map_defs = obj(&document, "mapDefinitions").as_array().cloned().unwrap_or_default();
    let maps: HashMap<String, Value> = map_defs.into_iter().filter_map(|m| {
        let uri = string(obj(&m, "uRI"))?.to_string();
        Some((uri, m))
    }).collect();
    let source_elements = obj(layout, "elements").as_array().ok_or_else(|| anyhow!("PAGX layout has no elements array"))?;
    let mut warnings = Vec::new();
    let mut elements = Vec::new();
    let mut frame_ids: HashMap<String, u32> = HashMap::new();
    let mut next_id = 1u32;

    // Map frames first, so surrounds can refer to their native RustGIS frame IDs.
    for item in source_elements.iter().filter(|e| string(obj(e, "type")) == Some("CIMMapFrame")) {
        let name = string(obj(item, "name")).unwrap_or("Map Frame");
        let Some(bounds) = rings_bounds(obj(item, "frame")) else {
            warnings.push(format!("Map frame '{name}' has no rectangular frame geometry and was omitted."));
            continue;
        };
        let bbox = page_box(bounds, page_height, factor);
        let (map, lon, lat, scale) = camera_center(item, &maps, &mut warnings);
        let (border, border_width) = stroke(obj(obj(item, "graphicFrame"), "borderSymbol"));
        let id = next_id; next_id += 1;
        frame_ids.insert(name.to_ascii_lowercase(), id);
        elements.push(element(id, name, obj(item, "visible").as_bool().unwrap_or(true), bbox, json!({
            "MapFrame": {
                "map": map, "center": {"x": lon, "y": lat}, "scale": scale,
                "border_color": border, "border_width": border_width
            }
        })));
    }

    for item in source_elements {
        let kind = string(obj(item, "type")).unwrap_or("");
        if kind == "CIMMapFrame" { continue; }
        let name = string(obj(item, "name")).unwrap_or("Imported element");
        let visible = obj(item, "visible").as_bool().unwrap_or(true);
        let frame_name = string(obj(item, "mapFrame")).unwrap_or("");
        let frame_id = frame_ids.get(&frame_name.to_ascii_lowercase()).copied()
            .or_else(|| frame_ids.values().next().copied());
        if kind == "CIMLegend" {
            let Some(frame_id) = frame_id else {
                warnings.push(format!("Legend '{name}' was omitted because its map frame was not imported."));
                continue;
            };
            let Some(bounds) = rings_bounds(obj(item, "frame")) else {
                warnings.push(format!("Legend '{name}' has no usable frame geometry and was omitted."));
                continue;
            };
            let bbox = page_box(bounds, page_height, factor);
            let title = if obj(item, "showTitle").as_bool().unwrap_or(false) {
                string(obj(item, "title")).unwrap_or("").to_string()
            } else { String::new() };
            let id = next_id; next_id += 1;
            elements.push(element(id, name, visible, bbox, json!({"Legend":{
                "frame":frame_id, "title":title, "columns":obj(item,"columns").as_u64().unwrap_or(1).clamp(1,6)
            }})));
            continue;
        }
        if kind == "CIMScaleLine" {
            let Some(frame_id) = frame_id else {
                warnings.push(format!("Scale bar '{name}' was omitted because its map frame was not imported."));
                continue;
            };
            let Some(bounds) = rings_bounds(obj(item, "frame")) else {
                warnings.push(format!("Scale bar '{name}' has no usable frame geometry and was omitted."));
                continue;
            };
            let bbox = page_box(bounds, page_height, factor);
            let unit = string(obj(item, "unitLabel")).unwrap_or("Automatic");
            let units = match unit.to_ascii_lowercase().as_str() {
                "miles" | "mile" => "Miles",
                "feet" | "foot" => "Feet",
                "kilometers" | "kilometres" | "km" => "Kilometers",
                "meters" | "metres" | "m" => "Meters",
                _ => "Auto",
            };
            let (color, _) = stroke(obj(item, "lineSymbol"));
            let text_size = number(obj(obj(obj(item,"labelSymbol"),"symbol"),"height")).unwrap_or(10.0);
            let id = next_id; next_id += 1;
            elements.push(element(id, name, visible, bbox, json!({"ScaleBar":{
                "frame":frame_id, "units":units,
                "divisions":obj(item,"divisions").as_u64().unwrap_or(4).clamp(1,10),
                "subdivisions":obj(item,"subdivisions").as_u64().unwrap_or(0).min(10),
                "divisions_before_zero":obj(item,"divisionsBeforeZero").as_u64().unwrap_or(0).min(2),
                "color":if color[3] == 0 {[0,0,0,255]} else {color},
                "text_size":text_size, "unit_label":string(obj(item,"unitLabel")).unwrap_or("").to_string()
            } })));
            continue;
        }
        if kind == "CIMGraphicElement" {
            let graphic = obj(item, "graphic");
            let graphic_type = string(obj(graphic, "type")).unwrap_or("");
            if graphic_type == "CIMPictureGraphic" {
                let Some(image) = embedded_picture(graphic) else {
                    let source = string(obj(graphic, "sourceURL")).or_else(|| string(obj(graphic, "referenceURI"))).unwrap_or("no embedded image data");
                    warnings.push(format!("Picture '{name}' could not be embedded from '{source}'. Only embedded PNG/JPEG picture data is supported in this build; the picture was omitted."));
                    continue;
                };
                let Some(bounds) = rectangular_ring_bounds(obj(graphic, "shape")) else {
                    warnings.push(format!("Picture '{name}' has no simple axis-aligned rectangular frame geometry and was omitted."));
                    continue;
                };
                let bbox = page_box(bounds, page_height, factor);
                let id = next_id; next_id += 1;
                elements.push(element(id, name, visible, bbox, json!({"Picture":{"image":image}})));
                continue;
            }
            if graphic_type == "CIMPolygonGraphic" {
                let geometry = obj(graphic, "polygon");
                if let Some(bounds) = rectangular_ring_bounds(geometry) {
                    let bbox = page_box(bounds, page_height, factor);
                    let symbol = obj(graphic, "symbol");
                    let fill = fill_color(symbol, [0,0,0,0]);
                    let (outline, width) = stroke(symbol);
                    let unsupported: Vec<&str> = symbol_layers(symbol).iter()
                        .filter_map(|layer| string(obj(layer, "type")))
                        .filter(|kind| !matches!(*kind, "CIMSolidFill" | "CIMSolidStroke"))
                        .collect();
                    let id = next_id; next_id += 1;
                    elements.push(element(id, name, visible, bbox, json!({"Rectangle":{
                        "fill":fill, "outline":outline, "width":width
                    }})));
                    if !unsupported.is_empty() {
                        warnings.push(format!("Graphic '{name}' uses ArcGIS symbol layer(s) {}. The supported solid fill/stroke portions were imported; other symbol effects need manual reconstruction.", unsupported.join(", ")));
                    }
                } else {
                    warnings.push(format!("Graphic '{name}' is not a simple axis-aligned rectangle (or has holes); it was omitted rather than replaced with an inaccurate bounding box."));
                }
                continue;
            }
            if graphic_type == "CIMTextGraphic" || graphic_type == "CIMParagraphTextGraphic" {
                let (size, color, font, bold, italic, align) = text_style(graphic);
                let Some(bbox) = text_bbox(graphic, page_width, page_height, factor, size) else {
                    warnings.push(format!("Text '{name}' has no usable text geometry and was omitted."));
                    continue;
                };
                let text = string(obj(graphic, "text")).unwrap_or("").to_string();
                let mut text_kind = json!({"text":text,"size":size,"color":color,"bold":bold,"italic":italic,
                    "wrap":graphic_type == "CIMParagraphTextGraphic"});
                if !font.is_empty() { text_kind["font_name"] = json!(font); }
                if align.eq_ignore_ascii_case("center") { text_kind["align"] = json!("Center"); }
                else if align.eq_ignore_ascii_case("right") { text_kind["align"] = json!("Right"); }
                let id = next_id; next_id += 1;
                elements.push(element(id, name, visible, bbox, json!({"Text":text_kind})));
                if text.contains("<dyn ") {
                    warnings.push(format!("Text '{name}' contains an ArcGIS dynamic text expression; the expression was retained as editable literal text and needs manual review."));
                }
                continue;
            }
            warnings.push(format!("Graphic '{name}' ({graphic_type}) is not yet supported and was omitted."));
            continue;
        }
        warnings.push(format!("Element '{name}' ({kind}) is not yet supported and was omitted."));
    }

    if elements.is_empty() {
        bail!("no editable layout elements could be converted from this PAGX");
    }
    let layout_name = string(obj(layout, "name")).unwrap_or("Imported ArcGIS Layout");
    let counts = elements.iter().fold(HashMap::<String, usize>::new(), |mut counts, e| {
        if let Some(kind) = obj(e, "kind").as_object().and_then(|o| o.keys().next()) {
            *counts.entry(kind.clone()).or_default() += 1;
        }
        counts
    });
    let converted_count = elements.len();
    let native = json!({
        "name": layout_name, "width": page_w_mm, "height": page_h_mm, "elements": elements
    });
    let serialized = serde_json::to_string_pretty(&native)?;
    fs::write(output, serialized).with_context(|| format!("writing {}", output.display()))?;
    Ok(json!({
        "output": output.display().to_string(),
        "layout": layout_name,
        "page_mm": {"width":page_w_mm,"height":page_h_mm},
        "elements_converted": converted_count,
        "element_types": counts,
        "warnings": warnings,
        "status": if warnings.is_empty() {"converted_with_no_reported_losses"} else {"converted_with_review_items"}
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pagx_pipeline_writes_native_editable_elements() {
        let source = std::env::temp_dir().join(format!("rustgis-layout-fixture-{}.pagx", std::process::id()));
        let output = std::env::temp_dir().join(format!("rustgis-layout-fixture-{}.rgislayout", std::process::id()));
        let document = json!({
            "type": "CIMLayoutDocument",
            "layoutDefinition": {
                "name": "Fixture",
                "page": {"width": 11.0, "height": 8.5, "units": {"uwkid": 109008}},
                "elements": [
                    {
                        "type": "CIMMapFrame", "name": "Map Frame", "visible": true,
                        "uRI": "CIMPATH=map1/map1.xml",
                        "frame": {"rings": [[[0,0],[11,0],[11,8.5],[0,8.5],[0,0]]]},
                        "view": {"camera": {"x": -9236501.06078562, "y": 4864553.063338841, "scale": 200327.78071219524}}
                    },
                    {
                        "type": "CIMGraphicElement", "name": "Border", "visible": true,
                        "graphic": {
                            "type": "CIMPolygonGraphic",
                            "polygon": {"rings": [[[0,0],[11,0],[11,0.5],[0,0.5],[0,0]]]},
                            "symbol": {"symbol": {"symbolLayers": [
                                {"type": "CIMSolidFill", "color": {"values": [178,178,178,100]}},
                                {"type": "CIMSolidStroke", "width": 0.5, "color": {"values": [0,0,0,100]}}
                            ]}}
                        }
                    },
                    {
                        "type": "CIMGraphicElement", "name": "Title", "visible": true,
                        "graphic": {
                            "type": "CIMTextGraphic", "text": "Map Title",
                            "shape": {"x": 0.25, "y": 0.25},
                            "symbol": {"symbol": {
                                "type": "CIMTextSymbol", "height": 18.0, "fontFamilyName": "Arial",
                                "fontStyleName": "Bold", "horizontalAlignment": "Left",
                                "symbol": {"symbolLayers": [{"type": "CIMSolidFill", "color": {"values": [0,0,0,100]}}]}
                            }}
                        }
                    },
                    {
                        "type": "CIMGraphicElement", "name": "Service Layer Credits", "visible": true,
                        "graphic": {
                            "type": "CIMParagraphTextGraphic",
                            "text": "<dyn type=\"layout\" name=\"Letter Landscape Border\" property=\"serviceLayerCredits\"/>",
                            "shape": {"rings": [[[6.95,0.05],[10.925,0.05],[10.925,0.69],[6.95,0.69],[6.95,0.05]]]},
                            "symbol": {"symbol": {
                                "type": "CIMTextSymbol", "height": 8.0, "fontFamilyName": "AvenirNext LT Pro Regular",
                                "fontStyleName": "Regular", "horizontalAlignment": "Right",
                                "symbol": {"symbolLayers": [{"type": "CIMSolidFill", "color": {"values": [255,255,255,100]}}]}
                            }}
                        }
                    },
                    {
                        "type": "CIMGraphicElement", "name": "Embedded Logo", "visible": true,
                        "graphic": {
                            "type": "CIMPictureGraphic",
                            "pictureURL": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jVxQAAAAASUVORK5CYII=",
                            "shape": {"rings": [[[4,1],[4,2],[5,2],[5,1],[4,1]]]}
                        }
                    },
                    {
                        "type": "CIMLegend", "name": "Legend", "visible": true,
                        "frame": {"rings": [[[8,1],[8,3],[10,3],[10,1],[8,1]]]},
                        "mapFrame": "Map Frame", "showTitle": true, "title": "Legend", "columns": 1
                    },
                    {
                        "type": "CIMScaleLine", "name": "Scale Bar", "visible": true,
                        "frame": {"rings": [[[0.5,1],[0.5,1.3],[3,1.3],[3,1],[0.5,1]]]},
                        "mapFrame": "Map Frame", "unitLabel": "Miles", "divisions": 2,
                        "subdivisions": 0, "divisionsBeforeZero": 0
                    }
                ]
            },
            "mapDefinitions": [{
                "name": "Fixture Map", "uRI": "CIMPATH=map1/map1.xml",
                "spatialReference": {"wkid": 102100, "latestWkid": 3857}
            }]
        });
        fs::write(&source, serde_json::to_vec(&document).unwrap()).unwrap();
        let result = convert_pagx(&source, &output).unwrap();
        let native: Value = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
        assert_eq!(native["name"], "Fixture");
        assert_eq!(native["elements"].as_array().unwrap().len(), 7);
        let kinds: Vec<String> = native["elements"].as_array().unwrap().iter()
            .flat_map(|e| e["kind"].as_object().unwrap().keys().cloned())
            .collect();
        for expected in ["MapFrame", "Rectangle", "Text", "Picture", "Legend", "ScaleBar"] {
            assert!(kinds.iter().any(|kind| kind == expected), "missing {expected}: {kinds:?}");
        }
        assert_eq!(result["status"], "converted_with_review_items");
        assert!(result["warnings"].as_array().unwrap().iter().any(|w|
            w.as_str().unwrap_or("").contains("dynamic text expression")
        ));
        let map_frame = native["elements"].as_array().unwrap().iter()
            .find(|e| e["kind"].get("MapFrame").is_some()).unwrap();
        let center = &map_frame["kind"]["MapFrame"]["center"];
        assert!((center["x"].as_f64().unwrap() - -82.94).abs() < 0.1);
        assert!((center["y"].as_f64().unwrap() - 40.0).abs() < 0.2);
        let _ = fs::remove_file(source);
        let _ = fs::remove_file(output);
    }

    #[test]
    fn oversized_pagx_is_rejected_before_output_is_written() {
        let source = std::env::temp_dir().join(format!("rustgis-layout-oversized-{}.pagx", std::process::id()));
        let output = std::env::temp_dir().join(format!("rustgis-layout-oversized-{}.rgislayout", std::process::id()));
        let file = fs::File::create(&source).unwrap();
        file.set_len(PROJECT_INSPECTION_LIMIT as u64 + 1).unwrap();

        let error = convert_pagx(&source, &output).unwrap_err();
        assert!(error.to_string().contains("64 MiB inspection limit"));
        assert!(!output.exists(), "oversized source must not produce a partial output");

        let _ = fs::remove_file(source);
        let _ = fs::remove_file(output);
    }

    #[test]
    fn web_mercator_camera_converts_to_lon_lat() {
        let (lon, lat) = mercator_to_lonlat(-9_236_501.06078562, 4_864_553.063338841);
        assert!((lon - -82.94).abs() < 0.1);
        assert!((lat - 40.0).abs() < 0.2);
    }
    #[test]
    fn only_simple_axis_aligned_polygon_rings_become_rectangles() {
        let rectangle = json!({"rings":[[[0,0],[4,0],[4,2],[0,2],[0,0]]]});
        assert_eq!(rectangular_ring_bounds(&rectangle), Some((0.0, 0.0, 4.0, 2.0)));

        let rotated = json!({"rings":[[[0,1],[2,0],[4,1],[2,2],[0,1]]]});
        assert_eq!(rectangular_ring_bounds(&rotated), None);

        let with_hole = json!({"rings":[
            [[0,0],[4,0],[4,2],[0,2],[0,0]],
            [[1,0.5],[3,0.5],[3,1.5],[1,1.5],[1,0.5]]
        ]});
        assert_eq!(rectangular_ring_bounds(&with_hole), None);
    }

    #[test]
    fn arcgis_alpha_is_scaled_to_rgba() {
        let color = cim_color(&json!({"values":[178,178,178,100]}));
        assert_eq!(color, [178,178,178,255]);
    }

    #[test]
    fn malformed_pagx_json_is_rejected_without_output() {
        let source = std::env::temp_dir().join(format!("rustgis-layout-malformed-{}.pagx", std::process::id()));
        let output = std::env::temp_dir().join(format!("rustgis-layout-malformed-{}.rgislayout", std::process::id()));
        fs::write(&source, b"{not valid json").unwrap();

        assert!(convert_pagx(&source, &output).is_err());
        assert!(!output.exists());

        let _ = fs::remove_file(source);
        let _ = fs::remove_file(output);
    }

    #[test]
    fn unsupported_page_units_are_rejected_without_output() {
        let source = std::env::temp_dir().join(format!("rustgis-layout-units-{}.pagx", std::process::id()));
        let output = std::env::temp_dir().join(format!("rustgis-layout-units-{}.rgislayout", std::process::id()));
        let document = json!({
            "type": "CIMLayoutDocument",
            "layoutDefinition": {
                "name": "Unsupported Units",
                "page": {"width": 11.0, "height": 8.5, "units": {"uwkid": 123456}},
                "elements": [{
                    "type": "CIMGraphicElement", "name": "Rectangle",
                    "graphic": {"type": "CIMPolygonGraphic",
                        "polygon": {"rings": [[[0,0],[1,0],[1,1],[0,1],[0,0]]]}}
                }]
            }
        });
        fs::write(&source, serde_json::to_vec(&document).unwrap()).unwrap();

        let error = convert_pagx(&source, &output).unwrap_err();
        assert!(error.to_string().contains("page units WKID 123456"));
        assert!(!output.exists());

        let _ = fs::remove_file(source);
        let _ = fs::remove_file(output);
    }

    #[test]
    fn unsupported_and_external_elements_produce_specific_review_warnings() {
        let source = std::env::temp_dir().join(format!("rustgis-layout-warnings-{}.pagx", std::process::id()));
        let output = std::env::temp_dir().join(format!("rustgis-layout-warnings-{}.rgislayout", std::process::id()));
        let document = json!({
            "type": "CIMLayoutDocument",
            "layoutDefinition": {
                "name": "Warning Fixture",
                "page": {"width": 11.0, "height": 8.5, "units": {"uwkid": 109008}},
                "elements": [
                    {
                        "type": "CIMGraphicElement", "name": "Supported Rectangle", "visible": true,
                        "graphic": {
                            "type": "CIMPolygonGraphic",
                            "polygon": {"rings": [[[0,0],[2,0],[2,1],[0,1],[0,0]]]},
                            "symbol": {"symbol":{"symbolLayers":[
                                {"type":"CIMSolidFill","color":{"values":[20,40,60,100]}}
                            ]}}
                        }
                    },
                    {
                        "type": "CIMGraphicElement", "name": "External Logo", "visible": true,
                        "graphic": {
                            "type": "CIMPictureGraphic",
                            "sourceURL": "https://example.invalid/logo.png",
                            "shape": {"rings": [[[1,1],[1,2],[2,2],[2,1],[1,1]]]}
                        }
                    },
                    {
                        "type": "CIMGraphicElement", "name": "Unsupported Graphic", "visible": true,
                        "graphic": {"type": "CIMUnknownGraphic"}
                    },
                    {
                        "type": "CIMMapFrame", "name": "Nonrectangular Frame", "visible": true,
                        "frame": {"rings": [[[0,0],[2,1],[3,3],[0,0]]]}
                    }
                ]
            }
        });
        fs::write(&source, serde_json::to_vec(&document).unwrap()).unwrap();

        let report = convert_pagx(&source, &output).unwrap();
        let warnings: Vec<&str> = report["warnings"].as_array().unwrap()
            .iter().filter_map(Value::as_str).collect();
        assert_eq!(report["elements_converted"], 1);
        assert_eq!(report["status"], "converted_with_review_items");
        assert!(warnings.iter().any(|w| w.contains("External Logo") && w.contains("embedded PNG/JPEG")));
        assert!(warnings.iter().any(|w| w.contains("Unsupported Graphic") && w.contains("CIMUnknownGraphic")));
        assert!(warnings.iter().any(|w| w.contains("Nonrectangular Frame") && w.contains("omitted")));

        let native: Value = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
        assert_eq!(native["elements"].as_array().unwrap().len(), 1);

        let _ = fs::remove_file(source);
        let _ = fs::remove_file(output);
    }

}