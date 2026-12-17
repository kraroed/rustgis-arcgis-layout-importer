# ArcGIS source-format bridge

The optional bridge uses Esri's ArcPy mapping API to export APRX layouts and migrate legacy MXD documents through ArcGIS Pro. It does not modify the source document.

Run with the ArcGIS Pro Python environment:

    propy.bat bridge/export_layouts.py C:\\GIS\\Project.aprx C:\\GIS\\RustGIS-Layouts

For a legacy MXD, import it into an existing ArcGIS Pro project:

    propy.bat bridge/export_layouts.py C:\\GIS\\Legacy-Map.mxd C:\\GIS\\RustGIS-Layouts --target-project C:\\GIS\\Migration-Workspace.aprx

Alternatively, run the helper in the ArcGIS Pro Python window and omit --target-project to use the current project.

Each selected layout is exported as a separate PAGX file. Map data is not embedded in PAGX; referenced data paths must be resolved in RustGIS. The resulting PAGX files are passed to the RustGIS importer. ArcGIS Pro is required for APRX and MXD migration, but not intended to be required for direct PAGX conversion.
