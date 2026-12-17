# ArcGIS Layout Converter & Importer for RustGIS

A native RustGIS process plugin for converting ArcGIS Pro and ArcMap layouts into editable RustGIS `.rgislayout` documents.

## Goals

- Import ArcGIS Pro layout files (`.pagx`).
- Import layouts from ArcGIS Pro projects (`.aprx`), including projects with multiple layouts.
- Import legacy ArcMap documents (`.mxd`) through Esri's supported ArcGIS Pro document-migration API.
- Rebuild layout elements as native RustGIS objects wherever the target model supports them.
- Preserve page dimensions, element placement, text styling, map-frame extents/scales, pictures, legends and map surrounds where possible.
- Produce a conversion report listing preserved, approximated, unsupported and omitted content. Never silently discard content.

## Native output

RustGIS stores editable layouts as JSON `.rgislayout` files. The plugin targets that native format so imported layouts can be opened with RustGIS' existing layout import workflow. Map data itself is not embedded in an ArcGIS layout file; map frames must be matched to maps/layers available in the RustGIS project. Unmatched frames will be reported and require reassignment or use of the active map.

## Source formats and adapters

| Source | Strategy |
|---|---|
| `.pagx` | Read the ArcGIS Cartographic Information Model (CIM) JSON directly. |
| `.aprx` | Enumerate layouts through Esri ArcPy `arcpy.mp`; export each selected layout to `.pagx` for the common CIM converter. |
| `.mxd` | Use ArcGIS Pro's `ArcGISProject.importDocument()` migration API, then export the imported layout to `.pagx`. |

The `.aprx` and `.mxd` adapters require an ArcGIS Pro installation and its licensed Python environment. Direct `.pagx` conversion is designed to run without ArcGIS installed. The importer itself does not require QGIS.

## Development status

This repository is in its initial implementation phase. The first milestone is a safe source inspector and native layout writer, followed by element-by-element conversion and fixture-based validation against real ArcGIS files. Support is not claimed until a format has fixtures and passing tests.

## Install

Download a platform-specific `.rgplugin` from [GitHub Releases](https://github.com/kraroed/rustgis-arcgis-layout-importer/releases) and install it in RustGIS using **Plugin Manager → Install From File**.

## Build

```sh
cargo test --all-targets
cargo build --release
```

Requires RustGIS 0.11.0 or newer. MIT license.
