#!/usr/bin/env python
"""Export ArcGIS Pro project or ArcMap document layouts to PAGX for RustGIS."""
from __future__ import print_function
import argparse
import json
import os
import re
import sys


def safe_name(value):
    value = re.sub(r'[<>:"/\\|?*\x00-\x1f]+', "_", value).strip(" .")
    return value or "Layout"


def export_layouts(layouts, output_dir):
    if not layouts:
        raise RuntimeError("No layouts were found in the ArcGIS project.")
    if not os.path.isdir(output_dir):
        os.makedirs(output_dir)
    outputs = []
    for layout in layouts:
        base = safe_name(layout.name)
        path = os.path.join(output_dir, base + ".pagx")
        suffix = 2
        while os.path.exists(path):
            path = os.path.join(output_dir, "{}-{}.pagx".format(base, suffix))
            suffix += 1
        layout.exportToPAGX(path)
        outputs.append({
            "name": layout.name,
            "path": os.path.abspath(path),
            "page_width": getattr(layout, "pageWidth", None),
            "page_height": getattr(layout, "pageHeight", None),
            "element_count": len(layout.listElements()),
        })
    return outputs


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", help="Input APRX or MXD file")
    parser.add_argument("output_dir", help="Folder for exported PAGX files")
    parser.add_argument("--target-project", help="Existing APRX to receive an MXD import; omit to use the current ArcGIS Pro project")
    parser.add_argument("--layout", help="Export only this exact layout name (APRX inputs)")
    args = parser.parse_args()
    source = os.path.abspath(args.source)
    extension = os.path.splitext(source)[1].lower()
    if extension not in (".aprx", ".mxd"):
        raise RuntimeError("Source must be an APRX or MXD file.")
    if not os.path.isfile(source):
        raise RuntimeError("Source file does not exist: {}".format(source))
    try:
        import arcpy
    except Exception as exc:
        raise RuntimeError("ArcPy is unavailable; run this helper with ArcGIS Pro Python: {}".format(exc))

    if extension == ".aprx":
        project = arcpy.mp.ArcGISProject(source)
        layouts = project.listLayouts()
        if args.layout:
            layouts = [item for item in layouts if item.name == args.layout]
            if not layouts:
                raise RuntimeError("No layout named {!r} exists in the project.".format(args.layout))
    else:
        if args.target_project:
            project = arcpy.mp.ArcGISProject(os.path.abspath(args.target_project))
        else:
            try:
                project = arcpy.mp.ArcGISProject("CURRENT")
            except Exception:
                raise RuntimeError("MXD import requires ArcGIS Pro. Run in its Python window or supply --target-project with an APRX.")
        before = set(item.name for item in project.listLayouts())
        project.importDocument(source, include_layout=True, reuse_existing_maps=True)
        layouts = [item for item in project.listLayouts() if item.name not in before]
        if not layouts:
            raise RuntimeError("ArcGIS Pro exposed no newly imported layout. Check its ImportLog.")

    result = export_layouts(layouts, os.path.abspath(args.output_dir))
    print(json.dumps({"source": source, "layouts": result}, indent=2))


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        print("ArcGIS Layout Export: {}".format(error), file=sys.stderr)
        sys.exit(1)
