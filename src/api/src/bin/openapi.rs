//! Prints the OpenAPI document of what the page reads, which `cargo quoll gen` writes to `web/openapi.json`.

fn main() {
    println!("{}", flow_api::Page::openapi().to_json_pretty());
}
