//! 口の OpenAPI の docs を標準出力に書く（`ci/gen-openapi.sh` が流す）。
//!
//! `cargo run --locked -p heptascope --features openapi --example openapi`
fn main() {
    print!("{}", heptascope::openapi::json());
}
