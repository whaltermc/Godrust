struct VertexOutput {
    @builtin(position) gl_Position: vec4<f32>,
}

var<private> position_1: vec4<f32>;
var<private> gl_Position: vec4<f32>;

fn main_1() {
    let _e2 = position_1;
    gl_Position = _e2;
    return;
}

@vertex 
fn main(@location(0) position: vec4<f32>) -> VertexOutput {
    position_1 = position;
    main_1();
    let _e5 = gl_Position;
    return VertexOutput(_e5);
}
