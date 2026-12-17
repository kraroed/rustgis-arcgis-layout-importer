# Format support and conversion policy

## Source formats

- ArcGIS Pro PAGX: primary direct-import format. It contains page and layout-element definitions and references to maps; it does not embed map data.
- ArcGIS Pro APRX: layouts are enumerated with ArcPy and exported individually with Layout.exportToPAGX.
- ArcMap MXD: imported through ArcGIS Pro's ArcGISProject.importDocument migration API, then exported as PAGX.

The optional ArcGIS Pro bridge is required for APRX and MXD sources. Direct PAGX conversion is intended to work without ArcGIS installed.

## Target format

The target is RustGIS' editable RGISLAYOUT JSON document, not a PDF or flattened screenshot. The converter must construct native RustGIS element variants and retain editability.

## Data-loss policy

Every unsupported or approximated element must appear in the conversion report. Examples include unavailable fonts, ArcGIS-only dynamic text, advanced symbol effects, unsupported map surrounds, and data sources that cannot be reconnected. A preview image may be retained as a reference, but must never be presented as an editable conversion.

## Current status

The repository scaffold and ArcGIS Pro source bridge are in place. The native CIM-to-RustGIS element converter and real-file fixture suite are still under development. No source format is declared fully supported until its converter and tests are complete.
