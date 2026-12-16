//! Print the inputs and outputs of an ONNX model: `cargo run --example inspect -- model.onnx`.
use tract_onnx::prelude::*;

fn main() -> TractResult<()> {
    let path = std::env::args().nth(1).expect("usage: inspect <model.onnx>");
    let model = tract_onnx::onnx().model_for_path(&path)?;
    for (i, o) in model.input_outlets()?.iter().enumerate() {
        println!("input  {i}: {} {:?}", model.node(o.node).name, model.outlet_fact(*o)?);
    }
    for (i, o) in model.output_outlets()?.iter().enumerate() {
        println!("output {i}: {} {:?}", model.node(o.node).name, model.outlet_fact(*o)?);
    }
    Ok(())
}
