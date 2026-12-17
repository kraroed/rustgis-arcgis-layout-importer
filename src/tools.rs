use anyhow::{bail, Result};
use serde_json::Value;
use std::path::Path;

use crate::{arcgis, protocol::Request};

pub fn dispatch(request: &Request) -> Result<Value> {
    if request.kind != "tool" {
        bail!("unsupported request kind '{}'", request.kind);
    }
    if request.id != "import-arcgis-layout" {
        bail!("unknown tool '{}'", request.id);
    }

    let source = request.text("path")?;
    let output = request.text("out_path")?;
    let extension = Path::new(&source).extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();

    match extension.as_str() {
        "pagx" => arcgis::convert_pagx(Path::new(&source), Path::new(&output)),
        "aprx" | "mxd" => bail!(
            "Direct {} conversion is not available in this build. Use the included ArcGIS Pro bridge to export the layout to .pagx, then import that .pagx here. ArcMap .mxd migration must be performed by ArcGIS Pro's importDocument workflow; the source document is not modified.",
            extension.to_ascii_uppercase()
        ),
        _ => bail!("unsupported input extension '.{extension}'; choose .pagx, .aprx, or .mxd"),
    }
}
