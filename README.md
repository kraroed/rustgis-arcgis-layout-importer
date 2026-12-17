# ArcGIS Layout Converter & Importer for RustGIS

A native RustGIS process plugin for converting ArcGIS Pro and ArcMap layouts into editable RustGIS `.rgislayout` documents.

## Goals

- Import ArcGIS Pro layout files (`.pagx`).
- Import layouts from ArcGIS Pro projects (`.aprx`), including projects with multiple layouts.
- Migrate legacy ArcMap documents (`.mxd`) through Esri's supported ArcGIS Pro document-migration API.
- Rebuild layout elements as native RustGIS objects wherever the target model supports them.
- Preserve page dimensions, element placement, text styling, map-frame extents/scales, pictures, legends and map surrounds where possible.
- Produce a conversion report listing preserved, approximated, unsupported and omitted content. Never silently discard content.

## Native output

RustGIS stores editable layouts as JSON `.rgislayout` files. The plugin targets that native format so imported layouts can be opened with RustGIS' existing layout import workflow. Map data itself is not embedded in an ArcGIS layout file; map frames must be matched to maps/layers available in the RustGIS project. A frame whose map is not present in the project will need reassignment when the layout is opened.

## Source formats and adapters

| Source | Strategy |
|---|---|
| `.pagx` | Read the ArcGIS Cartographic Information Model (CIM) JSON directly. |
| `.aprx` | Enumerate layouts through Esri ArcPy `arcpy.mp`; export each selected layout to `.pagx` for the common CIM converter. |
| `.mxd` | Use ArcGIS Pro's `ArcGISProject.importDocument()` migration API, then export the imported layout to `.pagx`. |

The `.aprx` and `.mxd` migration path requires ArcGIS Pro and its licensed Python environment. Direct `.pagx` conversion is designed to run without ArcGIS installed. The importer itself does not require QGIS.

## Current implementation status

- **PAGX first pass implemented:** page dimensions, map frames, camera centre/scale for Web Mercator and geographic coordinate systems, simple axis-aligned rectangular graphics, text/paragraph text, legends and scale lines are written as native RustGIS elements. Non-rectangular polygons and polygons with holes are explicitly omitted instead of being distorted into rectangles.
- **Conversion review items:** unsupported CIM element types are reported; ArcGIS dynamic text is retained as editable literal text and flagged for review; unsupported spatial references are reported and use a neutral frame centre rather than silently misprojecting it.
- **Partially implemented:** embedded PNG/JPEG picture graphics are preserved as native editable picture elements. External image paths, ArcGIS binary-reference images, other image formats, arbitrary paths/polygons, advanced symbol effects, complete legend styling, APRX layout selection, and direct ArcPy bridge orchestration remain unsupported.
- **Validation pending:** automated tests cover the end-to-end CIM-to-native-layout conversion path. The supplied real PAGX has been inspected, but visual placement and fidelity still require import/render testing in RustGIS on Windows. The converter is not yet release-ready. The MXD fixture requires ArcGIS Pro to migrate to PAGX before it can be tested end-to-end.

## Install

Download a platform-specific `.rgplugin` from [GitHub Releases](https://github.com/kraroed/rustgis-arcgis-layout-importer/releases) and install it in RustGIS using **Plugin Manager → Install From File**.

## Build

```sh
cargo test --all-targets
cargo build --release
```

Requires RustGIS 0.11.0 or newer. MIT license.
