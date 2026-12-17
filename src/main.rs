mod arcgis;
mod protocol;
mod tools;

use anyhow::anyhow;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn main() {
    let result = match protocol::read_request() {
        Err(error) => Err(error),
        Ok(request) if request.abi != 1 => Err(anyhow!(
            "this plugin speaks ABI 1, RustGIS sent {}",
            request.abi
        )),
        Ok(request) => catch_unwind(AssertUnwindSafe(|| tools::dispatch(&request)))
            .unwrap_or_else(|_| Err(anyhow!("the ArcGIS layout importer hit an internal error"))),
    };
    protocol::finish(result);
}
