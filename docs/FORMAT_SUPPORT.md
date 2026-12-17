# Format support and conversion policy

## Source formats

- ArcGIS Pro PAGX: primary direct-import format. It contains page and layout-element definitions and references to maps; it does not embed map data.
- ArcGIS Pro APRX: layouts are enumerated with ArcPy and exported individually with Layout.exportToPAGX.
- ArcMap MXD: imported through ArcGIS Pro's ArcGISProject.importDocument migration API, then exported as PAGX.

The optional ArcGIS Pro bridge is required for APRX and MXD sources. Direct PAGX conversion is intended to work without ArcGIS installed.

## Target format

The target is RustGIS' editable RGISLAYOUT JSON document, not a PDF or flattened screenshot. The converter constructs native RustGIS element variants so supported content remains editable.

## First PAGX implementation

The current first pass converts:

- Page dimensions and orientation into millimetres.
- Map frames, map names, camera scale and camera centre (Web Mercator and geographic coordinates).
- Simple axis-aligned four-corner polygon graphics into native rectangles. Rotated/non-rectangular polygons and polygons with holes are omitted with an explicit warning rather than silently distorted into bounding boxes.
- Embedded PNG/JPEG picture graphics into native editable RustGIS picture elements, when their picture data is carried in the CIM `pictureURL`. External file paths, unresolved binary references, other image formats and non-rectangular picture geometry are reported and omitted.
- Point and paragraph text into editable text elements, including font family, size, colour, weight, alignment and wrapping.
- Legends and scale lines into native RustGIS legend and scale-bar elements.

This is a first pass, not complete fidelity. It does not yet extract pictures, reconstruct arbitrary paths/polygons, preserve all CIM symbol effects, or reproduce every ArcGIS legend setting. ArcGIS dynamic text is retained as literal editable text and explicitly flagged for review. A map frame's map data and layers are not embedded in PAGX; RustGIS must have a matching map or the user must reassign the frame after import.

## Data-loss policy

Every unsupported or approximated element must appear in the conversion report. Examples include unavailable fonts, ArcGIS-only dynamic text, advanced symbol effects, unsupported map surrounds, and data sources that cannot be reconnected. A preview image may be retained as a reference, but must never be presented as an editable conversion.

## Fixture notes

The first supplied PAGX fixture is an 11 × 8.5 inch landscape layout containing one map frame, one polygon graphic, two text graphics, a legend, and a scale line. It exercises the current map-frame, rectangle, text, legend and scale-bar paths. Its service-credit text contains an ArcGIS dynamic text expression and is therefore reported for manual review.

The supplied MXD is an ArcMap 10.8 compound document. It cannot be read by the PAGX JSON parser; migrate it with ArcGIS Pro's supported `importDocument()` workflow and export the resulting layout to PAGX before conversion. This preserves the source document and avoids reverse-engineering the proprietary MXD container.

## Current status

The PAGX converter's first pass is implemented. Automated tests now exercise the end-to-end CIM-to-RustGIS conversion path and reject lossy polygon substitutions. The supplied 11 × 8.5 inch PAGX has been inspected, but it still needs a real RustGIS Windows import/render check for visual fidelity. APRX and MXD bridge orchestration, picture extraction, advanced graphics, and broader format coverage remain under development. No source format is declared fully supported until its converter and tests are complete.
