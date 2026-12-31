//! Prints the OpenAPI document of what the page of `web/` reads, which its build writes to `web/openapi.json`, as
//! docs/web.md says.

fn main() {
    println!("{}", flow_api::Page::openapi().to_json_pretty());
}
