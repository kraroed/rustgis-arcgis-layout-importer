use anyhow::{bail, Result};
use serde_json::Value;

use crate::protocol::Request;

pub fn dispatch(request: &Request) -> Result<Value> {
    if request.kind != "tool" {
        bail!("unsupported request kind '{}'", request.kind);
    }
    if request.id != "import-arcgis-layout" {
        bail!("unknown tool '{}'", request.id);
    }

    let source = request.text("path")?;
    let output = request.text("out_path")?;

    bail!(
        "the repository scaffold is in place, but conversion is not enabled yet.          The next implementation step is to map ArcGIS CIM layout elements to RustGIS'          native .rgislayout schema and validate the result against real .pagx/.aprx/.mxd fixtures.          Source: {source}; requested output: {output}"
    )
}
